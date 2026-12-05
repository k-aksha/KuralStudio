"""Build the IndicF5 voice engine with PyInstaller as a one-folder bundle.

Output: src-tauri/binaries/tts-engine/ (tts-engine[.exe] + _internal/), which
tauri.conf.json ships as a resource. One-folder starts in about a second; the
old --onefile build unpacked ~1 GB to a temp folder on every launch (11-30 s).

macOS signing: set APPLE_SIGNING_IDENTITY (the same variable Tauri uses) to
sign every Mach-O file with the hardened runtime for notarization; without it
the bundle is ad-hoc signed, which is fine for local use only.
"""

from __future__ import annotations

import os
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
    name = "tts-engine"
    target_triple()  # fail early on unsupported platforms
    work = root / "build"
    command = [
        python,
        "-m",
        "PyInstaller",
        "--noconfirm",
        "--clean",
        "--onedir",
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
    bundle = output / name
    # Keep the placeholder git tracks so tauri.conf.json's resource path exists.
    (bundle / ".gitkeep").touch()
    if platform.system() == "Darwin":
        sign_bundle(bundle)
    exe = bundle / (name + (".exe" if platform.system() == "Windows" else ""))
    print(f"Wrote {exe}")
    print("Note: model weights stay in the app data folder; this bundle is the engine only.")


ENTITLEMENTS = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>com.apple.security.cs.allow-unsigned-executable-memory</key><true/>
  <key>com.apple.security.cs.disable-library-validation</key><true/>
</dict></plist>
"""


def is_macho(path: Path) -> bool:
    try:
        with open(path, "rb") as handle:
            magic = handle.read(4)
    except OSError:
        return False
    return magic in {
        b"\xcf\xfa\xed\xfe",
        b"\xce\xfa\xed\xfe",
        b"\xca\xfe\xba\xbe",
        b"\xfe\xed\xfa\xcf",
    }


def sign_bundle(bundle: Path) -> None:
    identity = os.environ.get("APPLE_SIGNING_IDENTITY", "").strip() or "-"
    base = ["codesign", "--force", "--sign", identity]
    if identity != "-":
        entitlements = bundle.parent / "tts-engine.entitlements"
        entitlements.write_text(ENTITLEMENTS)
        base += ["--options", "runtime", "--timestamp", "--entitlements", str(entitlements)]
    exe = bundle / "tts-engine"
    libraries = [
        path
        for path in bundle.rglob("*")
        if path.is_file() and not path.is_symlink() and path != exe and is_macho(path)
    ]
    print(f"Signing {len(libraries)} libraries with {'ad-hoc' if identity == '-' else identity}")
    for path in libraries:
        subprocess.check_call(base + [str(path)], stdout=subprocess.DEVNULL)
    subprocess.check_call(base + [str(exe)])

if __name__ == "__main__":
    main()
