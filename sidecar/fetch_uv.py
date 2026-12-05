#!/usr/bin/env python3
"""Put the pinned `uv` binary in src-tauri/binaries/uv/ for the app bundle.

The app uses uv on first launch to install the voice engine runtime (see
src-tauri/src/runtime.rs). Run this before `tauri build`:

    python3 sidecar/fetch_uv.py              # for this computer
    python3 sidecar/fetch_uv.py --target x86_64-pc-windows-msvc

The download is checked against the sha256 pinned below. On macOS the binary
is signed with $APPLE_SIGNING_IDENTITY (hardened runtime) when set, else
ad-hoc, so notarization accepts the bundle.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import platform
import subprocess
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

UV_VERSION = "0.11.7"
SHA256 = {
    "aarch64-apple-darwin": "66e37d91f839e12481d7b932a1eccbfe732560f42c1cfb89faddfa2454534ba8",
    "x86_64-pc-windows-msvc": "fe0c7815acf4fc45f8a5eff58ed3cf7ae2e15c3cf1dceadbd10c816ec1690cc1",
}
ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src-tauri" / "binaries" / "uv"


def host_target() -> str:
    machine = platform.machine().lower()
    if sys.platform == "darwin" and machine in {"arm64", "aarch64"}:
        return "aarch64-apple-darwin"
    if sys.platform == "win32" and machine in {"amd64", "x86_64"}:
        return "x86_64-pc-windows-msvc"
    sys.exit(f"No pinned uv for {sys.platform}/{machine}; pass --target.")


def download(url: str) -> bytes:
    # curl ships with macOS and Windows 10+ and uses the system certificates,
    # which python.org builds often lack.
    try:
        return subprocess.run(
            ["curl", "-fsSL", "--retry", "3", url], check=True, capture_output=True, timeout=300
        ).stdout
    except (OSError, subprocess.SubprocessError):
        with urllib.request.urlopen(url, timeout=120) as response:
            return response.read()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", default=None, choices=sorted(SHA256))
    target = parser.parse_args().target or host_target()
    archive = f"uv-{target}.{'zip' if 'windows' in target else 'tar.gz'}"
    url = f"https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/{archive}"
    print(f"Downloading {url}")
    data = download(url)
    digest = hashlib.sha256(data).hexdigest()
    if digest != SHA256[target]:
        sys.exit(f"Checksum mismatch for {archive}: got {digest}")

    exe = "uv.exe" if "windows" in target else "uv"
    if archive.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as bundle:
            member = next(name for name in bundle.namelist() if name.rsplit("/", 1)[-1] == exe)
            binary = bundle.read(member)
    else:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as bundle:
            member = next(item for item in bundle.getmembers() if item.name.rsplit("/", 1)[-1] == exe)
            binary = bundle.extractfile(member).read()  # type: ignore[union-attr]

    OUT.mkdir(parents=True, exist_ok=True)
    for stale in OUT.iterdir():
        if stale.name != ".gitkeep":
            stale.unlink()
    path = OUT / exe
    path.write_bytes(binary)
    path.chmod(0o755)

    if sys.platform == "darwin" and "apple" in target:
        identity = os.environ.get("APPLE_SIGNING_IDENTITY", "-")
        args = ["codesign", "--force", "--sign", identity]
        if identity != "-":
            args += ["--options", "runtime", "--timestamp"]
        subprocess.run([*args, str(path)], check=True)
    print(f"uv {UV_VERSION} ready at {path.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
