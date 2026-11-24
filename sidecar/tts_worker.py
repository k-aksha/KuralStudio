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
    for line in sys.stdin:
        INBOX.put(line)
    INBOX.put(None)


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


def install_soundfile_audio() -> None:
    """TorchAudio 2.9+ needs TorchCodec. Route load/save through soundfile instead."""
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


def disable_torch_compile() -> None:
    """IndicF5 wraps the model in torch.compile; skip that for a faster first load."""
    import torch

    def identity(module, *args, **kwargs):
        return module

    torch.compile = identity


def load_local_weights(model, model_dir: str) -> None:
    path = os.path.join(model_dir, "model.safetensors")
    if not os.path.isfile(path) or not hasattr(model, "ema_model"):
        return
    from safetensors.torch import load_file

    state = load_file(path, device="cpu")
    groups = {"ema_model": {}, "vocoder": {}}
    for key, value in state.items():
        for name in groups:
            prefix = name + "."
            if key.startswith(prefix):
                groups[name][key[len(prefix) :]] = value
                break
    if groups["ema_model"]:
        apply_state(model.ema_model, groups["ema_model"], "voice model")
    if groups["vocoder"] and hasattr(model, "vocoder"):
        apply_state(model.vocoder, groups["vocoder"], "vocoder")


def apply_state(module, state: dict, label: str) -> None:
    current = module.state_dict()
    sample = list(state)[:8]
    if current and sample and not any(key in current for key in sample):
        stripped = {
            key[len("_orig_mod.") :] if key.startswith("_orig_mod.") else key: value
            for key, value in state.items()
        }
        if any(key in current for key in list(stripped)[:8]):
            state = stripped
    missing, _unexpected = module.load_state_dict(state, strict=False)
    log(f"loaded {label}: {len(state)} tensors, {len(missing)} missing")
    if current and len(missing) >= len(current):
        raise RuntimeError(f"The {label} weights on this Mac do not match the voice engine.")


def load_model(model_dir: str, requested: str) -> str:
    global MODEL, MODEL_DIR, DEVICE, REQUESTED
    try:
        import torch
        from transformers import AutoModel
    except ModuleNotFoundError as exc:
        missing = exc.name or "a required package"
        raise RuntimeError(
            f"The voice engine is missing {missing}. Install the sidecar requirements, then generate again."
        ) from exc

    REQUESTED = requested or "auto"
    MODEL_DIR = model_dir
    device = choose_device(REQUESTED)
    install_offline_hub(model_dir)
    install_soundfile_audio()
    disable_torch_compile()
    model = AutoModel.from_pretrained(
        model_dir,
        trust_remote_code=True,
        local_files_only=True,
    )
    load_local_weights(model, model_dir)
    if device != "cpu":
        try:
            model = model.to(device)
        except Exception as exc:
            log(f"warning: could not move the model to {device}: {exc}")
            device = "cpu"
    MODEL = model
    DEVICE = device
    return device


def release_model() -> None:
    global MODEL, DEVICE
    MODEL = None
    DEVICE = "cpu"
    gc.collect()
    try:
        import torch

        if torch.backends.mps.is_available():
            torch.mps.empty_cache()
        if torch.cuda.is_available():
            torch.cuda.empty_cache()
    except Exception as exc:
        log(f"warning: could not empty the device cache: {exc}")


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


def run_inference(text: str, ref_audio_path: str, ref_text: str):
    if MODEL is None:
        raise RuntimeError("The Tamil voice model is not loaded.")
    try:
        return MODEL(text, ref_audio_path=ref_audio_path, ref_text=ref_text)
    except TypeError:
        return MODEL.generate(text, ref_audio_path=ref_audio_path, ref_text=ref_text)


def synthesize(message: dict) -> dict:
    global DEVICE
    import soundfile as sf

    CANCEL.clear()
    install_soundfile_audio()
    text = message.get("text", "")
    ref_audio = message.get("ref_audio_path", "")
    ref_text = message.get("ref_text", "")
    output_path = message.get("output_path", "")
    if not text or not ref_audio or not output_path:
        raise RuntimeError("The speech request was missing text or a reference clip.")
    try:
        audio = as_audio(run_inference(text, ref_audio, ref_text))
    except Exception as exc:
        mps_failed = DEVICE == "mps" and REQUESTED == "auto"
        if not mps_failed:
            log(f"inference failed: {exc}")
            raise
        log("warning: MPS inference failed, retrying on CPU")
        load_model(MODEL_DIR, "cpu")
        DEVICE = "cpu"
        audio = as_audio(run_inference(text, ref_audio, ref_text))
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


def handle(message: dict) -> dict | None:
    command = message.get("cmd")
    request_id = message.get("id", "")
    if command == "cancel":
        CANCEL.set()
        return None
    if command == "load":
        device = load_model(message.get("model_dir", ""), message.get("device", "auto"))
        return {"id": request_id, "ok": True, "device_used": device}
    if command == "unload":
        release_model()
        return {"id": request_id, "ok": True}
    if command == "synthesize":
        return synthesize(message)
    raise RuntimeError("The voice engine received an unknown request.")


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
            if len(message) > 240:
                message = "The voice engine could not finish this line."
            fail(request_id, "INFERENCE_FAILED", message)


if __name__ == "__main__":
    main()
