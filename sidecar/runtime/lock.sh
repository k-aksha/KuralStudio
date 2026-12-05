#!/usr/bin/env bash
# Regenerate the hashed runtime locks from requirements.in. Indirect packages
# stay at the versions in the working dev venv (sidecar/.venv), which is what
# we test with; bump them there first if you want newer ones.
set -euo pipefail
cd "$(dirname "$0")"
constraints="$(mktemp)"
uv pip freeze --python ../.venv/bin/python | grep -E '^[A-Za-z0-9_.-]+==' > "$constraints"
MACOSX_DEPLOYMENT_TARGET=14.0 uv pip compile requirements.in -c "$constraints" --generate-hashes \
  --python-version 3.12 --python-platform aarch64-apple-darwin --no-header --quiet -o lock-macos-arm64.txt
uv pip compile requirements.in -c "$constraints" --generate-hashes \
  --python-version 3.12 --python-platform x86_64-pc-windows-msvc --no-header --quiet -o lock-windows-x64.txt
rm -f "$constraints"
echo "Locks updated. The app installs a fresh runtime when they change."
