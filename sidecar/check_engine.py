#!/usr/bin/env python3
"""Offline readiness check for the KuralStudio voice engine."""

from __future__ import annotations

import os
import sys
import tempfile
import traceback

os.environ.setdefault("HF_HUB_OFFLINE", "1")
os.environ.setdefault("TRANSFORMERS_OFFLINE", "1")
os.environ.setdefault("HF_HUB_DISABLE_PROGRESS_BARS", "1")
os.environ.setdefault("TQDM_DISABLE", "1")
os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")
os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")

REQUIRED_MODULES = [
    "torch",
    "torchaudio",
    "numpy",
    "pyarrow",
    "transformers",
    "safetensors",
    "soundfile",
    "f5_tts",
    "vocos",
    "huggingface_hub",
    "pydub",
    "einops",
    "ema_pytorch",
    "librosa",
    "omegaconf",
    "scipy",
]


def app_support() -> str:
    return os.path.expanduser("~/Library/Application Support/com.kuralstudio.app")


def fail(message: str) -> int:
    print(f"FAIL  {message}")
    return 1


def ok(message: str) -> None:
    print(f"OK    {message}")


def check_modules() -> int:
    missing = []
    for name in REQUIRED_MODULES:
        try:
            __import__(name)
            ok(f"import {name}")
        except Exception as exc:
            missing.append(f"{name}: {exc}")
            print(f"FAIL  import {name}: {exc}")
    return 1 if missing else 0


def check_files() -> int:
    root = app_support()
    model = os.path.join(root, "models/indicf5")
    vocos = os.path.join(root, "models/vocos")
    required = [
        os.path.join(model, "config.json"),
        os.path.join(model, "model.py"),
        os.path.join(model, "model.safetensors"),
        os.path.join(model, "checkpoints/vocab.txt"),
        os.path.join(vocos, "config.yaml"),
        os.path.join(vocos, "pytorch_model.bin"),
    ]
    code = 0
    for path in required:
        if os.path.isfile(path):
            ok(f"file {path}")
        else:
            print(f"FAIL  missing {path}")
            code = 1
    voices = os.path.join(root, "voices")
    wavs = [
        os.path.join(voices, name)
        for name in os.listdir(voices)
        if name.endswith(".wav")
    ] if os.path.isdir(voices) else []
    if wavs:
        ok(f"voice clip {wavs[0]}")
    else:
        print("WARN  no voice clip in Application Support/voices")
    return code


def check_load_and_synth() -> int:
    root = app_support()
    model_dir = os.path.join(root, "models/indicf5")
    voices = os.path.join(root, "voices")
    wavs = [
        os.path.join(voices, name)
        for name in sorted(os.listdir(voices))
        if name.endswith(".wav")
    ] if os.path.isdir(voices) else []
    if not wavs:
        print("SKIP  synthesize (no voice clip)")
        return 0

    import tts_worker

    try:
        device = tts_worker.load_model(model_dir, "cpu")
        ok(f"load model on {device}")
    except Exception as exc:
        print(f"FAIL  load model: {exc}")
        traceback.print_exc()
        return 1

    out = tempfile.NamedTemporaryFile(suffix=".wav", delete=False)
    out.close()
    try:
        payload = tts_worker.synthesize(
            {
                "id": "check",
                "text": "வணக்கம்",
                "ref_audio_path": wavs[0],
                "ref_text": "reference",
                "output_path": out.name,
            }
        )
        size = os.path.getsize(out.name)
        if not payload.get("ok") or size < 1000:
            return fail(f"synthesize produced {size} bytes")
        ok(f"synthesize {size} bytes, {payload.get('duration_sec', 0):.2f}s")
        return 0
    except Exception as exc:
        print(f"FAIL  synthesize: {exc}")
        traceback.print_exc()
        return 1
    finally:
        try:
            os.remove(out.name)
        except OSError:
            pass
        tts_worker.release_model()


def main() -> int:
    print("KuralStudio voice engine check")
    code = 0
    code |= check_modules()
    code |= check_files()
    if code:
        return code
    return check_load_and_synth()


if __name__ == "__main__":
    sys.exit(main())
