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
    if platform.system() == "Windows":
        venv_python = root / ".venv" / "Scripts" / "python.exe"
    else:
        venv_python = root / ".venv" / "bin" / "python"
    python = str(venv_python if venv_python.is_file() else Path(sys.executable))
    output = project / "src-tauri" / "binaries"
    output.mkdir(parents=True, exist_ok=True)
    name = f"tts-engine-{target_triple()}"
    work = root / "build"
    command = [
        python,
        "-m",
        "PyInstaller",
        "--noconfirm",
        "--clean",
        "--onefile",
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
        "--hidden-import",
        "f5_tts",
        "--hidden-import",
        "vocos",
        "--hidden-import",
        "pydub",
        "--hidden-import",
        "safetensors",
        "--hidden-import",
        "einops",
        "--hidden-import",
        "ema_pytorch",
        "--hidden-import",
        "librosa",
        "--hidden-import",
        "omegaconf",
        "--collect-all",
        "transformers",
        "--collect-all",
        "f5_tts",
        "--collect-all",
        "vocos",
        "--collect-submodules",
        "transformers",
        str(root / "tts_worker.py"),
    ]
    print("Running:", " ".join(command))
    subprocess.check_call(command)
    binary = output / name
    if platform.system() == "Windows":
        binary = binary.with_suffix(".exe")
    if platform.system() == "Darwin":
        subprocess.check_call(["chmod", "+x", str(binary)])
        subprocess.check_call(["codesign", "-s", "-", "--force", str(binary)])
    print(f"Wrote {binary}")
    print("Note: model weights stay in Application Support; this binary is the engine only.")


if __name__ == "__main__":
    main()
