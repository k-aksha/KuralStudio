# Create/refresh the local Python 3.12 voice-engine venv for KuralStudio (Windows).
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path

# Prefer the py launcher's 3.12; fall back to $env:PYTHON or python on PATH.
$Python = $env:PYTHON
$PythonArgs = @()
if (-not $Python) {
    if (Get-Command py -ErrorAction SilentlyContinue) {
        $Python = "py"
        $PythonArgs = @("-3.12")
    } elseif (Get-Command python -ErrorAction SilentlyContinue) {
        $Python = "python"
    } else {
        Write-Error "Python 3.12 is required. Install it from python.org (tick 'Add to PATH')."
    }
}

& $Python @PythonArgs -c "import sys; assert sys.version_info[:2] == (3, 12), sys.version"
if ($LASTEXITCODE -ne 0) { Write-Error "Python 3.12 is required for the torch wheels." }

& $Python @PythonArgs -m venv "$Root\.venv"
$Venv = "$Root\.venv\Scripts\python.exe"
$env:PYTHONUTF8 = "1"

& $Venv -m pip install -U pip
& $Venv -m pip install -r "$Root\requirements.txt"
# IndicF5 still declares numpy<=1.26.4; keep NumPy 2 for pyarrow.
& $Venv -m pip install "numpy>=2.0,<3"
& $Venv -c @"
import numpy, pyarrow, torch, torchaudio, transformers, soundfile, f5_tts, vocos
print('engine ready')
print('numpy', numpy.__version__)
print('torch', torch.__version__, 'cuda', torch.cuda.is_available())
"@
if ($LASTEXITCODE -ne 0) { Write-Error "Engine check failed." }
Write-Host "Next (optional self-contained binary): npm run build:engine:win"
