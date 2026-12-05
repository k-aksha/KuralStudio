"""Generates the website's voice samples with the real Kural Studio engine.

Drives sidecar/tts_worker.py over the same NDJSON protocol the app uses, with
the app's default settings (speed 1.0, cfg 2.0), one line per language. With
--whisper-dir it makes several takes, transcribes each offline with Whisper and
keeps the take whose words come closest to the script.

    sidecar/.venv/bin/python marketing/samples/generate_samples.py \
        --voice-wav <voice.wav> --voice-text-file <transcript.txt> \
        --model-dir <app data>/models/indicf5 --out marketing/samples/raw \
        --whisper-dir <app data>/models/whisper --takes 3
"""

import argparse
import difflib
import re
import shutil
import json
import subprocess
import sys
import time
from pathlib import Path

LINES = {
    "ta": "வணக்கம்! இது குரல் ஸ்டுடியோ. என் சொந்தக் குரலில், என் சொந்தக் கணினியிலேயே பேசுகிறேன்.",
    "hi": "नमस्ते! यह कुरल स्टूडियो है। मेरी अपनी आवाज़ में, मेरे अपने कंप्यूटर पर।",
    "kn": "ನಮಸ್ಕಾರ! ಇದು ಕುರಲ್ ಸ್ಟುಡಿಯೋ. ನನ್ನದೇ ಧ್ವನಿಯಲ್ಲಿ, ನನ್ನದೇ ಕಂಪ್ಯೂಟರ್‌ನಲ್ಲಿ.",
    "ml": "നമസ്കാരം! ഇത് കുറൽ സ്റ്റുഡിയോ. എന്റെ സ്വന്തം ശബ്ദത്തിൽ, എന്റെ സ്വന്തം കമ്പ്യൂട്ടറിൽ.",
    "te": "నమస్కారం! ఇది కురల్ స్టూడియో. నా సొంత గొంతులో, నా సొంత కంప్యూటర్‌లోనే.",
}

ROOT = Path(__file__).resolve().parents[2]


def fold_script(text: str) -> str:
    """Map every Indic script onto the Devanagari block. The Unicode blocks share
    one layout, so this lets a take be scored even when Whisper answers in the
    wrong script (it often writes Malayalam in Devanagari)."""
    out = []
    for char in text:
        code = ord(char)
        if 0x0900 <= code <= 0x0DFF:
            char = chr(0x0900 + (code - 0x0900) % 0x80)
        out.append(char)
    return "".join(out)


def similarity(script: str, heard: str) -> float:
    clean = lambda s: re.sub(r"[^\w]", "", fold_script(s))  # drop punctuation and spaces
    return difflib.SequenceMatcher(None, clean(script), clean(heard)).ratio()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--voice-wav", required=True)
    parser.add_argument("--voice-text-file", required=True)
    parser.add_argument("--model-dir", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--whisper-dir", default="")
    parser.add_argument("--takes", type=int, default=1)
    parser.add_argument("--only", default="", help="comma-separated language codes")
    args = parser.parse_args()

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    ref_text = Path(args.voice_text_file).read_text(encoding="utf-8").strip()

    worker = subprocess.Popen(
        [sys.executable, str(ROOT / "sidecar" / "tts_worker.py")],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )

    def call(message: dict) -> dict:
        worker.stdin.write(json.dumps(message, ensure_ascii=False) + "\n")
        worker.stdin.flush()
        while True:
            line = worker.stdout.readline()
            if not line:
                raise RuntimeError("The worker exited.")
            try:
                reply = json.loads(line)
            except json.JSONDecodeError:
                continue
            if reply.get("id") == message["id"]:
                if not reply.get("ok", False):
                    raise RuntimeError(reply)
                return reply

    try:
        started = time.time()
        loaded = call({"id": "load", "cmd": "load", "model_dir": args.model_dir, "device": "auto"})
        print(f"model loaded on {loaded.get('device_used')} in {time.time() - started:.0f}s", flush=True)
        only = [code for code in args.only.split(",") if code]
        takes_dir = out / "takes"
        takes_dir.mkdir(exist_ok=True)
        for code, text in LINES.items():
            if only and code not in only:
                continue
            best = (-1.0, None, "")
            for take in range(args.takes):
                path = takes_dir / f"{code}-{take + 1}.wav"
                reply = call(
                    {
                        "id": f"{code}-{take}",
                        "cmd": "synthesize",
                        "text": text,
                        "ref_audio_path": args.voice_wav,
                        "ref_text": ref_text,
                        "output_path": str(path),
                        "speed": 1.0,
                        "cfg_strength": 2.0,
                        "post_gain": 1.0,
                    }
                )
                score, heard = 0.0, ""
                if args.whisper_dir:
                    heard = call(
                        {
                            "id": f"asr-{code}-{take}",
                            "cmd": "transcribe",
                            "model_dir": args.whisper_dir,
                            "audio_path": str(path.resolve()),
                            "language": code,
                        }
                    ).get("text", "")
                    score = similarity(text, heard)
                print(f"{code} take {take + 1}: {reply.get('duration_sec', 0):.1f}s, match {score:.2f}  {heard}", flush=True)
                if score > best[0]:
                    best = (score, path, heard)
            shutil.copyfile(best[1], out / f"{code}.wav")
            print(f"{code}: kept {best[1].name} (match {best[0]:.2f})", flush=True)
    finally:
        worker.stdin.close()
        worker.wait(timeout=30)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
