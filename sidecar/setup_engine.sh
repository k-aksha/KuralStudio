#!/usr/bin/env bash
# Create/refresh the local Python 3.12 voice-engine venv for KuralStudio.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
PYTHON="${PYTHON:-/opt/homebrew/bin/python3.12}"
if [[ ! -x "$PYTHON" ]]; then
  PYTHON="$(command -v python3.12 || true)"
fi
if [[ -z "$PYTHON" ]]; then
  echo "Python 3.12 is required. Install it with: brew install python@3.12" >&2
  exit 1
fi

"$PYTHON" -m venv "$ROOT/.venv"
# shellcheck disable=SC1091
source "$ROOT/.venv/bin/activate"
python -m pip install -U pip
python -m pip install -r "$ROOT/requirements.txt"
# IndicF5 still declares numpy<=1.26.4; keep NumPy 2 for pyarrow.
python -m pip install 'numpy>=2.0,<3'
python - <<'PY'
import numpy, pyarrow, torch, torchaudio, transformers, soundfile, f5_tts, vocos
print("engine ready")
print("numpy", numpy.__version__)
print("torch", torch.__version__)
PY
echo "Next (optional self-contained binary): npm run build:engine"
