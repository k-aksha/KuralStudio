"""NDJSON worker for IndicF5. Logs go to stderr. stdout is one JSON object per line."""

from __future__ import annotations

import gc
import json
import os
import queue
import sys
import threading
import traceback

os.environ.setdefault("HF_HUB_DISABLE_PROGRESS_BARS", "1")
os.environ.setdefault("TQDM_DISABLE", "1")
os.environ.setdefault("TRANSFORMERS_VERBOSITY", "error")
os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")


def _force_utf8(stream, errors: str) -> None:
    """Pipes default to the locale codec on Windows (cp1252); the protocol is UTF-8."""
    try:
        stream.reconfigure(encoding="utf-8", errors=errors)
    except (AttributeError, ValueError):
        pass


_force_utf8(sys.stdin, "replace")
_force_utf8(sys.stdout, "strict")
_force_utf8(sys.stderr, "backslashreplace")


def _use_persistent_cache() -> None:
    """Keep library caches between launches.

    PyInstaller's matplotlib runtime hook points MPLCONFIGDIR at a fresh temp
    folder on every start, so the font cache was rebuilt on each launch (slow,
    and much slower on a cold disk). The app passes KURAL_CACHE_DIR.
    """
    root = os.environ.get("KURAL_CACHE_DIR", "").strip()
    os.environ.setdefault("MPLBACKEND", "Agg")
    if not root:
        return
    mpl = os.path.join(root, "matplotlib")
    try:
        os.makedirs(mpl, exist_ok=True)
        os.environ["MPLCONFIGDIR"] = mpl
    except OSError:
        pass


_use_persistent_cache()

PROTOCOL_STDOUT = sys.stdout
sys.stdout = sys.stderr

CANCEL = threading.Event()
INBOX: queue.Queue[str | None] = queue.Queue()
MODEL = None
MODEL_DIR = ""
DEVICE = "cpu"
REQUESTED = "auto"


def log(message: str) -> None:
    print(message, file=sys.stderr, flush=True)


def read_stdin() -> None:
    # The app owns our stdin. When it closes (the app quit, was force-quit or
    # crashed) nobody is waiting for an answer, so leave at once instead of
    # finishing a load or a line for no one. os._exit also ends a long
    # inference that the main thread is blocked in.
    try:
        for line in sys.stdin:
            INBOX.put(line)
    except Exception as exc:
        log(f"stdin reader stopped: {exc}")
    finally:
        os._exit(0)


def reply(payload: dict) -> None:
    PROTOCOL_STDOUT.write(json.dumps(payload, ensure_ascii=False) + "\n")
    PROTOCOL_STDOUT.flush()


def fail(request_id: str, code: str, message: str) -> None:
    reply(
        {
            "id": request_id,
            "ok": False,
            "error_code": code,
            "error_message": message,
        }
    )


def choose_device(requested: str) -> str:
    import torch

    if requested == "cpu":
        return "cpu"
    if requested == "mps":
        return "mps" if torch.backends.mps.is_available() else "cpu"
    if requested == "cuda":
        return "cuda" if torch.cuda.is_available() else "cpu"
    if torch.backends.mps.is_available():
        return "mps"
    if torch.cuda.is_available():
        return "cuda"
    return "cpu"


def install_offline_hub(model_dir: str) -> str:
    """IndicF5 asks the Hub for vocab and the Vocos vocoder. Serve both from disk."""
    import huggingface_hub

    vocos_dir = os.path.join(os.path.dirname(os.path.abspath(model_dir)), "vocos")

    def offline_download(*args, **kwargs):
        repo_id = kwargs.get("repo_id", args[0] if args else "")
        filename = kwargs.get("filename", args[1] if len(args) > 1 else "")
        if not filename:
            raise RuntimeError("The voice engine asked for a file that is not on this Mac.")
        if os.path.isdir(str(repo_id)):
            local = os.path.join(str(repo_id), filename)
            if os.path.isfile(local):
                return local
        if repo_id == "charactr/vocos-mel-24khz":
            local = os.path.join(vocos_dir, os.path.basename(filename))
            if os.path.isfile(local):
                return local
        raise RuntimeError(
            "The Vocos vocoder is not on this Mac. Download the voice model again while online."
        )

    huggingface_hub.hf_hub_download = offline_download
    return vocos_dir


_AUDIO_PATCHED = False
_TORCH_PATCHED = False


def install_soundfile_audio() -> None:
    """TorchAudio 2.9+ needs TorchCodec. Route load/save through soundfile instead."""
    global _AUDIO_PATCHED
    import numpy as np
    import soundfile as sf
    import torch
    import torchaudio

    def load(
        uri,
        frame_offset=0,
        num_frames=-1,
        normalize=True,
        channels_first=True,
        format=None,
        buffer_size=4096,
        backend=None,
    ):
        data, sample_rate = sf.read(uri, dtype="float32", always_2d=True)
        if frame_offset:
            data = data[int(frame_offset) :]
        if num_frames is not None and int(num_frames) >= 0:
            data = data[: int(num_frames)]
        tensor = torch.from_numpy(np.ascontiguousarray(data.T if channels_first else data))
        return tensor, int(sample_rate)

    def save(
        uri,
        src,
        sample_rate,
        channels_first=True,
        format=None,
        encoding=None,
        bits_per_sample=None,
        buffer_size=4096,
        backend=None,
        compression=None,
    ):
        array = src.detach().cpu().numpy()
        if channels_first:
            if array.ndim == 1:
                array = array[None, :]
            array = array.T
        subtype = None
        if bits_per_sample == 16 or encoding in {"PCM_S", "PCM_16"}:
            subtype = "PCM_16"
        sf.write(uri, array, int(sample_rate), subtype=subtype)

    torchaudio.load = load
    torchaudio.save = save
    torchaudio.load_with_torchcodec = load
    torchaudio.save_with_torchcodec = save
    try:
        import torchaudio._torchcodec as torchcodec_api

        torchcodec_api.load_with_torchcodec = load
        torchcodec_api.save_with_torchcodec = save
    except Exception as exc:
        log(f"warning: could not patch torchaudio._torchcodec: {exc}")
    _AUDIO_PATCHED = True


def disable_torch_compile() -> None:
    """Skip torch.compile and torch.jit.script — both break in the frozen Mac engine."""
    global _TORCH_PATCHED
    import torch

    def identity(module=None, *args, **kwargs):
        if module is None:
            return lambda fn: fn
        return module

    torch.compile = identity
    # x_transformers decorates softclamp with @torch.jit.script at import time.
    # PyInstaller has no .py sources, so scripting crashes the packaged sidecar.
    try:
        torch.jit.script = identity
        torch.jit.script_method = identity
    except Exception as exc:
        log(f"warning: could not patch torch.jit.script: {exc}")
    _TORCH_PATCHED = True


def stub_f5_training() -> None:
    """f5_tts.model imports its Trainer (wandb, accelerate, datasets) on load.

    We only run inference, and the first-run runtime leaves those heavy
    training packages out, so register empty stand-ins before IndicF5's model
    code imports f5_tts. Harmless where the real packages are installed.
    """
    import types

    if "f5_tts.model.trainer" in sys.modules:
        return
    try:
        import wandb  # noqa: F401  (full dev install: nothing to stub)
        import datasets  # noqa: F401
        import accelerate  # noqa: F401

        return
    except Exception:
        pass
    trainer = types.ModuleType("f5_tts.model.trainer")
    trainer.Trainer = None
    dataset = types.ModuleType("f5_tts.model.dataset")
    dataset.DynamicBatchSampler = None
    dataset.collate_fn = None
    sys.modules["f5_tts.model.trainer"] = trainer
    sys.modules["f5_tts.model.dataset"] = dataset


def prepare_runtime() -> None:
    """Apply audio + torch patches before any model import."""
    if not _TORCH_PATCHED:
        disable_torch_compile()
    if not _AUDIO_PATCHED:
        install_soundfile_audio()
    stub_f5_training()


def load_local_weights(model, model_dir: str) -> None:
    """Copy model.safetensors into the model one tensor at a time. Reading the
    whole file first, then copying, kept a second 1.4 GB copy alive."""
    path = os.path.join(model_dir, "model.safetensors")
    if not os.path.isfile(path) or not hasattr(model, "ema_model"):
        return
    import torch
    from safetensors import safe_open

    parts = {"ema_model": ("voice model", model.ema_model)}
    if hasattr(model, "vocoder"):
        parts["vocoder"] = ("vocoder", model.vocoder)
    slots = {name: module.state_dict(keep_vars=True) for name, (_, module) in parts.items()}
    present = {name: 0 for name in parts}
    copied = {name: 0 for name in parts}
    with torch.no_grad(), safe_open(path, framework="pt", device="cpu") as weights:
        for key in weights.keys():
            for name in parts:
                prefix = name + "."
                if not key.startswith(prefix):
                    continue
                present[name] += 1
                inner = key[len(prefix) :]
                slot = slots[name].get(inner)
                if slot is None and inner.startswith("_orig_mod."):
                    slot = slots[name].get(inner[len("_orig_mod.") :])
                if slot is not None:
                    slot.copy_(weights.get_tensor(key))
                    copied[name] += 1
                break
    for name, (label, _) in parts.items():
        if not present[name]:
            continue
        missing = len(slots[name]) - copied[name]
        log(f"loaded {label}: {copied[name]} tensors, {missing} missing")
        if slots[name] and not copied[name]:
            raise RuntimeError(f"The {label} weights on this Mac do not match the voice engine.")


def load_model(model_dir: str, requested: str) -> str:
    global MODEL, MODEL_DIR, DEVICE, REQUESTED
    try:
        prepare_runtime()
        from transformers import AutoModel
    except ModuleNotFoundError as exc:
        missing = exc.name or "a required package"
        raise RuntimeError(
            f"The voice engine is missing {missing}. Install the sidecar requirements, then generate again."
        ) from exc

    requested = requested or "auto"
    # The app sends "load" before every job; only the first one should pay for it.
    if MODEL is not None and MODEL_DIR == model_dir and REQUESTED == requested:
        return DEVICE
    if MODEL is not None:
        release_model()
    if ASR is not None and keep_one_model():
        release_asr()
    REQUESTED = requested
    MODEL_DIR = model_dir
    device = choose_device(REQUESTED)
    install_offline_hub(model_dir)
    model = AutoModel.from_pretrained(
        model_dir,
        trust_remote_code=True,
        local_files_only=True,
    )
    if device != "cpu":
        try:
            model = model.to(device)
        except Exception as exc:
            log(f"warning: could not move the model to {device}: {exc}")
            device = "cpu"
    load_local_weights(model, model_dir)
    MODEL = model
    DEVICE = device
    trim_memory()
    return device


def total_memory_gb() -> float:
    try:
        if sys.platform == "win32":
            import ctypes

            class MemoryStatus(ctypes.Structure):
                _fields_ = [
                    ("dwLength", ctypes.c_ulong),
                    ("dwMemoryLoad", ctypes.c_ulong),
                    ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong),
                    ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong),
                    ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong),
                    ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
                ]

            status = MemoryStatus()
            status.dwLength = ctypes.sizeof(status)
            ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status))
            return status.ullTotalPhys / 2**30
        return os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE") / 2**30
    except Exception:
        return 16.0


def keep_one_model() -> bool:
    """The voice model (~3 GB) and the dictation model (~1 GB) rarely run at
    the same moment. On a computer with 12 GB of memory or less, keep only the
    one in use; reloading the other takes a few seconds. KURAL_ONE_MODEL=1/0
    forces the choice."""
    forced = os.environ.get("KURAL_ONE_MODEL", "")
    if forced in ("0", "1"):
        return forced == "1"
    return total_memory_gb() <= 12


def trim_memory() -> None:
    """Hand freed memory back to the system, not just to Python's pools."""
    gc.collect()
    try:
        import torch

        if torch.backends.mps.is_available():
            torch.mps.empty_cache()
        if torch.cuda.is_available():
            torch.cuda.empty_cache()
    except Exception as exc:
        log(f"warning: could not empty the device cache: {exc}")
    if sys.platform == "darwin":
        try:
            import ctypes

            ctypes.CDLL("/usr/lib/libSystem.dylib").malloc_zone_pressure_relief(None, 0)
        except Exception:
            pass


def release_model() -> None:
    global MODEL, DEVICE
    MODEL = None
    DEVICE = "cpu"
    trim_memory()


def as_audio(result):
    import numpy as np

    if isinstance(result, tuple):
        result = result[0]
    if isinstance(result, dict):
        result = result.get("audio", result.get("waveform", next(iter(result.values()))))
    if hasattr(result, "detach"):
        result = result.detach().cpu().float().numpy()
    audio = np.asarray(result)
    if audio.ndim > 1:
        audio = np.reshape(audio, (-1,))
    if audio.dtype == np.int16:
        audio = audio.astype(np.float32) / 32768.0
    else:
        audio = audio.astype(np.float32)
    return audio


def strip_reference_bleed(generated, ref_audio_path: str, sample_rate: int = 24000):
    """F5 keeps the sample in the mel stream; a bad cut leaves it at the start of the output."""
    import numpy as np
    import soundfile as sf

    audio = np.asarray(generated, dtype=np.float32).reshape(-1)
    if audio.size < sample_rate // 2:
        return audio

    try:
        ref, ref_sr = sf.read(ref_audio_path, dtype="float32", always_2d=False)
    except Exception as exc:
        log(f"warning: could not read reference clip for bleed trim: {exc}")
        return audio
    ref = np.asarray(ref, dtype=np.float32).reshape(-1)
    if ref_sr != sample_rate and ref.size > 1:
        # Voices are saved at 24 kHz; if not, fall back to a fixed head trim.
        trim = min(audio.size // 10, int(0.12 * sample_rate))
        return fade_in(audio[trim:], sample_rate)

    hop = 256
    # Always drop a couple of mel frames; hop alignment often leaves a whisper of the sample.
    floor_trim = min(audio.size // 8, hop * 3)
    max_trim = min(audio.size // 3, int(1.25 * sample_rate))

    template_len = min(ref.size, int(0.35 * sample_rate))
    if template_len < hop * 4:
        return fade_in(audio[floor_trim:], sample_rate)

    template = ref[-template_len:].astype(np.float32)
    template = template - float(template.mean())
    template_norm = float(np.linalg.norm(template)) + 1e-8

    best_score = 0.0
    best_at = floor_trim
    # Search where the end of the sample best matches the start of the generation.
    last = max(floor_trim, max_trim - template_len)
    step = hop
    for start in range(0, last + 1, step):
        window = audio[start : start + template_len]
        if window.size < template_len:
            break
        centered = window - float(window.mean())
        score = float(np.dot(centered, template) / ((np.linalg.norm(centered) + 1e-8) * template_norm))
        if score > best_score:
            best_score = score
            best_at = start + template_len

    trim = floor_trim
    if best_score >= 0.35:
        trim = min(audio.size - hop * 4, max(floor_trim, best_at))
        log(f"trimmed reference bleed: {trim / sample_rate:.2f}s score={best_score:.2f}")
    else:
        trim = floor_trim

    return fade_in(audio[trim:], sample_rate)


def fade_in(audio, sample_rate: int, fade_ms: int = 12):
    import numpy as np

    out = np.asarray(audio, dtype=np.float32).reshape(-1)
    fade = min(out.size, int(sample_rate * fade_ms / 1000))
    if fade > 1:
        out = out.copy()
        out[:fade] *= np.linspace(0.0, 1.0, fade, dtype=np.float32)
    return out


def _indicf5_hooks():
    """IndicF5's forward(text, ref_audio_path, ref_text) takes no speed or cfg.
    It reads speed from self.config.speed and calls f5_tts' infer_process,
    which accepts cfg_strength. Return (config, module globals) when the
    loaded model has that shape, else None."""
    config = getattr(MODEL, "config", None)
    forward = getattr(type(MODEL), "forward", None)
    module_globals = getattr(forward, "__globals__", None)
    if config is None or not hasattr(config, "speed") or not module_globals:
        return None
    if not callable(module_globals.get("infer_process")):
        return None
    return config, module_globals


def run_inference(*args, **kwargs):
    import torch

    with torch.inference_mode():
        return _run_inference(*args, **kwargs)


def _run_inference(
    text: str,
    ref_audio_path: str,
    ref_text: str,
    speed: float = 1.0,
    cfg_strength: float = 2.0,
):
    """Returns (audio, speed_applied_by_model).

    Speed must be applied by the model: F5 then spaces the speech out or
    tightens it in the same voice. Resampling afterwards would also shift the
    pitch (about 2 semitones at 0.88x / 1.14x) and sound like another speaker.
    """
    if MODEL is None:
        raise RuntimeError("The Tamil voice model is not loaded.")
    hooks = _indicf5_hooks()
    if hooks is not None:
        config, module_globals = hooks
        original_speed = config.speed
        original_infer = module_globals["infer_process"]

        def infer_with_cfg(*args, **kwargs):
            kwargs["cfg_strength"] = float(cfg_strength)
            return original_infer(*args, **kwargs)

        config.speed = float(speed)
        module_globals["infer_process"] = infer_with_cfg
        try:
            return MODEL(text, ref_audio_path=ref_audio_path, ref_text=ref_text), True
        finally:
            config.speed = original_speed
            module_globals["infer_process"] = original_infer

    # Other checkpoints: try keyword arguments, then a plain call.
    base = dict(ref_audio_path=ref_audio_path, ref_text=ref_text)
    attempts = [
        (dict(base, speed=float(speed), cfg_strength=float(cfg_strength)), True),
        (dict(base, speed=float(speed)), True),
        (base, False),
    ]
    last_type_error = None
    for kwargs, speed_in_model in attempts:
        try:
            return MODEL(text, **kwargs), speed_in_model
        except TypeError as exc:
            last_type_error = exc
            try:
                return MODEL.generate(text, **kwargs), speed_in_model
            except TypeError as gen_exc:
                last_type_error = gen_exc
                continue
    raise RuntimeError(
        f"The Tamil voice model rejected the speech request: {last_type_error}"
    )


def apply_post_fx(audio, speed: float = 1.0, post_gain: float = 1.0, stretch_speed: bool = False):
    import numpy as np

    out = np.asarray(audio, dtype=np.float32).reshape(-1)
    speed = float(speed) if speed and speed > 0 else 1.0
    gain = float(post_gain) if post_gain and post_gain > 0 else 1.0
    # Only when the model could not apply speed itself. Time-stretch keeps
    # the pitch, so the voice stays the speaker's own (plain resampling
    # would shift it and sound like someone else).
    if stretch_speed and abs(speed - 1.0) > 0.02 and len(out) > 2048:
        try:
            import librosa

            out = librosa.effects.time_stretch(out, rate=speed).astype(np.float32)
        except Exception as exc:
            log(f"warning: kept original pace, time-stretch failed: {exc}")
    if abs(gain - 1.0) > 0.01:
        out = out * gain
        peak = float(np.max(np.abs(out))) if out.size else 0.0
        if peak > 0.99:
            out = out * (0.99 / peak)
    return out


def synthesize(message: dict) -> dict:
    global DEVICE, REQUESTED
    import soundfile as sf

    CANCEL.clear()
    prepare_runtime()
    text = message.get("text", "")
    ref_audio = message.get("ref_audio_path", "")
    ref_text = message.get("ref_text", "")
    output_path = message.get("output_path", "")
    speed = float(message.get("speed", 1.0) or 1.0)
    cfg_strength = float(message.get("cfg_strength", 2.0) or 2.0)
    post_gain = float(message.get("post_gain", 1.0) or 1.0)
    if not text or not ref_audio or not output_path:
        raise RuntimeError("The speech request was missing text or a reference clip.")
    if MODEL is None and MODEL_DIR:
        load_model(MODEL_DIR, REQUESTED)
    try:
        raw, speed_in_model = run_inference(text, ref_audio, ref_text, speed, cfg_strength)
        audio = as_audio(raw)
    except Exception as exc:
        mps_failed = DEVICE == "mps" and REQUESTED == "auto"
        if not mps_failed:
            log(f"inference failed: {exc}")
            raise
        log("warning: MPS inference failed, retrying on CPU")
        load_model(MODEL_DIR, "cpu")
        DEVICE = "cpu"
        # Stay on CPU for later "auto" loads instead of retrying MPS each job.
        REQUESTED = "auto"
        raw, speed_in_model = run_inference(text, ref_audio, ref_text, speed, cfg_strength)
        audio = as_audio(raw)
    audio = strip_reference_bleed(audio, ref_audio)
    audio = apply_post_fx(
        audio,
        speed=speed,
        post_gain=post_gain,
        stretch_speed=not speed_in_model,
    )
    if CANCEL.is_set():
        raise InterruptedError("Speech generation was cancelled.")
    sf.write(output_path, audio, samplerate=24000)
    duration = float(len(audio)) / 24000.0 if len(audio) else 0.0
    payload = {
        "id": message.get("id", ""),
        "ok": True,
        "output_path": output_path,
        "duration_sec": duration,
    }
    if DEVICE == "cpu" and REQUESTED == "auto":
        payload["device_used"] = "cpu"
    return payload


# --- Dictation (speech-to-text) -------------------------------------------

ASR = None  # (processor, model, device, dtype)
ASR_DIR = ""
ASR_RATE = 16000
ASR_WINDOW = 30 * ASR_RATE  # Whisper reads 30 s at a time
ASR_LANGUAGES = {"ta", "hi", "kn", "ml", "te", "en"}


def load_asr(model_dir: str):
    global ASR, ASR_DIR
    if ASR is not None and ASR_DIR == model_dir:
        return ASR
    prepare_runtime()
    import torch
    from transformers import WhisperForConditionalGeneration, WhisperProcessor

    if MODEL is not None and keep_one_model():
        release_model()
    device = choose_device(REQUESTED if REQUESTED else "auto")
    dtype = torch.float16 if device in {"cuda", "mps"} else torch.float32
    processor = WhisperProcessor.from_pretrained(model_dir, local_files_only=True)
    model = WhisperForConditionalGeneration.from_pretrained(
        model_dir, torch_dtype=dtype, local_files_only=True
    )
    try:
        model = model.to(device)
    except Exception as exc:
        log(f"warning: dictation model stays on CPU: {exc}")
        device, dtype = "cpu", torch.float32
        model = model.to(device=device, dtype=dtype)
    model.eval()
    ASR = (processor, model, device, dtype)
    ASR_DIR = model_dir
    trim_memory()
    log(f"dictation model ready on {device}")
    return ASR


def release_asr() -> None:
    global ASR, ASR_DIR
    had = ASR is not None
    ASR = None
    ASR_DIR = ""
    if had:
        trim_memory()


def read_mono_16k(path: str):
    import numpy as np
    import soundfile as sf
    from math import gcd
    from scipy.signal import resample_poly

    data, rate = sf.read(path, dtype="float32", always_2d=True)
    audio = data.mean(axis=1)
    if rate != ASR_RATE and audio.size:
        g = gcd(int(rate), ASR_RATE)
        audio = resample_poly(audio, ASR_RATE // g, int(rate) // g).astype(np.float32)
    return audio


def split_windows(audio):
    """Cut into <=30 s windows, at the quietest point near each boundary so
    words are not chopped in half."""
    import numpy as np

    windows = []
    start = 0
    hop = ASR_RATE // 50  # 20 ms frames
    while len(audio) - start > ASR_WINDOW:
        search_from = start + ASR_WINDOW - 3 * ASR_RATE
        seg = audio[search_from : start + ASR_WINDOW]
        frames = seg[: len(seg) // hop * hop].reshape(-1, hop)
        quiet = int(np.argmin((frames**2).mean(axis=1))) * hop
        cut = search_from + quiet
        windows.append(audio[start:cut])
        start = cut
    windows.append(audio[start:])
    return windows


def transcribe(message: dict) -> dict:
    import numpy as np
    import torch

    audio_path = message.get("audio_path", "")
    model_dir = message.get("model_dir", "")
    language = str(message.get("language", "ta") or "ta").lower()
    if language not in ASR_LANGUAGES:
        language = "ta"
    if not audio_path or not model_dir:
        raise RuntimeError("The dictation request was missing audio or the model.")
    audio = read_mono_16k(audio_path)
    # Whisper invents words ("Thank you") on silence; skip near-silent takes.
    rms = float(np.sqrt(np.mean(audio**2))) if audio.size else 0.0
    if audio.size < ASR_RATE // 2 or rms < 0.004:
        return {"id": message.get("id", ""), "ok": True, "text": ""}
    processor, model, device, dtype = load_asr(model_dir)
    pieces = []
    for window in split_windows(audio):
        if window.size < ASR_RATE // 4:
            continue
        if CANCEL.is_set():
            raise InterruptedError("Dictation was cancelled.")
        features = processor(
            window, sampling_rate=ASR_RATE, return_tensors="pt"
        ).input_features.to(device=device, dtype=dtype)
        with torch.inference_mode():
            ids = model.generate(
                features, language=language, task="transcribe", max_new_tokens=440
            )
        text = processor.batch_decode(ids, skip_special_tokens=True)[0].strip()
        if text:
            pieces.append(text)
    return {"id": message.get("id", ""), "ok": True, "text": " ".join(pieces)}


def handle(message: dict) -> dict | None:
    command = message.get("cmd")
    request_id = message.get("id", "")
    if command == "cancel":
        CANCEL.set()
        return None
    if command == "load":
        device = load_model(message.get("model_dir", ""), message.get("device", "auto"))
        return {"id": request_id, "ok": True, "device_used": device}
    if command == "transcribe":
        CANCEL.clear()
        return transcribe(message)
    if command == "unload":
        release_asr()
        release_model()
        return {"id": request_id, "ok": True}
    if command == "synthesize":
        return synthesize(message)
    raise RuntimeError("The voice engine received an unknown request.")


def self_check() -> int:
    """`tts_worker.py --self-check`: import everything inference needs and
    print one JSON line. The app runs this after installing the runtime."""
    try:
        prepare_runtime()
        import torch  # noqa: F401
        import librosa  # noqa: F401
        import scipy.signal  # noqa: F401
        import soundfile  # noqa: F401
        import vocos  # noqa: F401
        import f5_tts.infer.utils_infer  # noqa: F401
        from f5_tts.model import DiT  # noqa: F401
        from transformers import AutoModel, WhisperForConditionalGeneration  # noqa: F401

        reply({"ok": True, "torch": torch.__version__, "device": choose_device("auto")})
        return 0
    except Exception as exc:
        log(traceback.format_exc())
        reply({"ok": False, "error": f"{type(exc).__name__}: {exc}"[:400]})
        return 1


def main() -> None:
    threading.Thread(target=read_stdin, daemon=True).start()
    while True:
        line = INBOX.get()
        if line is None:
            break
        line = line.strip()
        if not line:
            continue
        request_id = ""
        try:
            message = json.loads(line)
            request_id = str(message.get("id", ""))
            payload = handle(message)
            if payload is not None:
                reply(payload)
        except InterruptedError:
            fail(request_id, "GENERATION_CANCELLED", "Speech generation was cancelled.")
        except Exception as exc:
            log(traceback.format_exc())
            message = str(exc).strip() or "The voice engine could not finish this line."
            lowered = message.lower()
            if "torchcodec" in lowered:
                message = (
                    "The local voice engine could not read audio "
                    "(TorchCodec is unavailable). Restart Kural Studio and try again."
                )
            elif "torchscript" in lowered or "can't get source" in lowered:
                message = (
                    "The packaged voice engine hit a TorchScript loading error. "
                    "Update Kural Studio or switch to OpenAI/Gemini in Settings."
                )
            elif len(message) > 240:
                message = "The voice engine could not finish this line."
            fail(request_id, "INFERENCE_FAILED", message)


if __name__ == "__main__":
    if "--self-check" in sys.argv:
        sys.exit(self_check())
    # Patch before the request loop so frozen imports never hit TorchCodec / JIT.
    try:
        prepare_runtime()
    except Exception as exc:
        log(f"warning: runtime prepare failed at startup: {exc}")
    main()
