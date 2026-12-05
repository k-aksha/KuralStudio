# Kural Studio

Expressive narration in your own voice, in Tamil, Hindi, Kannada, Malayalam and
Telugu. Everything runs on your own computer: no account, no upload, works offline
after a one-time setup.

**Download:** https://kuralstudio.uxindian.com · [Releases](https://github.com/k-aksha/KuralStudio/releases)

- **Your own voice:** record 5–15 seconds of clean speech and every line is spoken in that voice.
- **Direct the performance:** mark phrases warm, excited, calm or urgent; drop in beats, breaths and pauses.
- **Style takes:** add a few extra recordings per voice for richer delivery.
- **Offline dictation:** type or speak your script (Whisper, on device).
- **Private by design:** voices, scripts and audio never leave your machine.

Runs on Apple Silicon Macs (macOS 14+) and Windows 10/11 (64-bit), with 8 GB RAM and
about 5 GB of free disk space recommended.

## How it works

A Tauri 2 app (React + Rust) drives a Python worker that runs
[IndicF5](https://huggingface.co/ai4bharat/IndicF5) for speech and Whisper for dictation.
The installer is small: on first launch the app installs a pinned, hash-checked Python
runtime with [uv](https://github.com/astral-sh/uv), then downloads the models. IndicF5
is a gated model, so you need a free Hugging Face account and access token.

## Build from source

Requirements: Node 20+, Rust (stable), Python 3.12.

```bash
npm install
npm run fetch:uv          # bundles the uv binary for your platform
npm run tauri dev         # run the app
npm run build:app         # build an installer
```

`npm run build:app:offline` builds a larger installer with the voice engine bundled
inside. The runtime lock files live in `sidecar/runtime/`; regenerate them with
`npm run lock:runtime`.

## Responsible use

Use only your own voice, or a voice you have clear permission to use. Don't imitate
anyone without their consent, and tell listeners when a voice is generated.

## Licence

[MIT](LICENSE). The IndicF5 model (AI4Bharat) and Whisper (OpenAI) have their own
licences and are downloaded separately.
