#!/usr/bin/env bash
# Renders the soundtrack and sets its loudness to -16 LUFS with one static gain,
# so the quiet intro and the drop keep their shape.
set -euo pipefail
cd "$(dirname "$0")/.."
PY="${PYTHON:-../../sidecar/.venv/bin/python}"
"$PY" -I sound/make_sound.py
I=$(ffmpeg -hide_banner -i sound/soundtrack-raw.wav -af ebur128 -f null - 2>&1 | awk '/^ +I:/ {v=$2} END {print v}')
GAIN=$(python3 -c "print(round(-16 - ($I), 2))")
ffmpeg -loglevel error -y -i sound/soundtrack-raw.wav -af "volume=${GAIN}dB,alimiter=limit=0.84:level=false" assets/soundtrack.wav
echo "raw ${I} LUFS, applied ${GAIN} dB -> assets/soundtrack.wav"
