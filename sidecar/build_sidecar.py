"""Build the IndicF5 sidecar with PyInstaller and the Tauri target triple."""

from __future__ import annotations

import platform
import subprocess
import sys
from pathlib import Path


def target_triple() -> str:
    system = platform.system()
    machine = platform.machine().lower()
    if system == "Darwin" and machine in {"arm64", "aarch64"}:
        return "aarch64-apple-darwin"
    if system == "Darwin":
        return "x86_64-apple-darwin"
    if system == "Windows" and machine in {"amd64", "x86_64"}:
        return "x86_64-pc-windows-msvc"
    raise SystemExit(f"Unsupported sidecar target: {system} {machine}")


def main() -> None:
    root = Path(__file__).resolve().parent
    project = root.parent
    output = project / "src-tauri" / "binaries"
    output.mkdir(parents=True, exist_ok=True)
    name = f"tts-engine-{target_triple()}"
    work = root / "build"
    command = [
        sys.executable,
        "-m",
        "PyInstaller",
        "--onefile",
        "--clean",
        "--name",
        name,
        "--distpath",
        str(output),
        "--workpath",
        str(work),
        "--specpath",
        str(work),
        "--hidden-import",
        "transformers",
        "--hidden-import",
        "soundfile",
        "--hidden-import",
        "torchaudio",
        "--hidden-import",
        "numpy",
        "--collect-all",
        "transformers",
        "--collect-submodules",
        "transformers",
        str(root / "tts_worker.py"),
    ]
    subprocess.check_call(command)
    binary = output / name
    if platform.system() == "Windows":
        binary = binary.with_suffix(".exe")
    print(f"Wrote {binary}")


if __name__ == "__main__":
    main()
