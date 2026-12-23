# VoiceDrop

Cross-platform, tray-first Speech-to-Text dictation utility built with **Tauri v2**, **Rust**, **Vue 3**, **TypeScript**, and **Tailwind CSS v4**.

Dictate in **Thai, English, or mixed speech** into any desktop application (IDE, browser, chat, Office) at your active cursor, and switch between cloud or local ASR models instantaneously using global hotkeys.

---

## Download

Get the Windows installer (64-bit, Windows 10 or later) from the [latest release](https://github.com/iceman951/voicedrop/releases/latest).

1. Run `VoiceDrop_<version>_x64-setup.exe`. The installer is not code-signed, so Windows SmartScreen may warn about an unknown publisher. You can compare the file with `SHA256SUMS.txt` from the release: `Get-FileHash <file>` in PowerShell.
2. VoiceDrop opens its settings the first time. Press **Download** to get the default model (57 MB).
3. Click into any text field, press `Ctrl+Shift+Space`, speak, and press it again.

If a model does not load, install the [Microsoft Visual C++ Redistributable (x64)](https://aka.ms/vs/17/release/vc_redist.x64.exe). There are no macOS or Linux installers yet.

## Privacy

- **On-device models** never send your voice anywhere. VoiceDrop only goes online to download them from Hugging Face.
- **Cloud models** (Groq, OpenAI, or a server address you enter) receive each recording. This only happens after you select one and give it an API key or address.
- API keys are saved **unencrypted** in `config.json`, in your own user profile. The dictation history is kept in memory and is gone when you quit.
- Text is pasted through the clipboard. If Windows clipboard history (`Win+V`) is on, dictated text shows up there.

---

## Features

- **Tray-First, Low-RAM Design:** Starts silently in the System Tray; closing the Settings window hides it back to the tray instead of quitting (and uses `ActivationPolicy::Accessory` on macOS).
- **Dictate at Any Cursor:** Supports both **Toggle-to-Record** and **Push-to-Talk** via `tauri-plugin-global-shortcut`.
- **Instant Hotkey Model Switching:** Jump directly to model slots (`Ctrl+Alt+1..9`) or cycle models (`Ctrl+Alt+M`), displaying a sleek **non-focus-stealing Floating Pill HUD** (`Idle` / `Recording` with live waveform / `Transcribing` / `Error`).
- **Hardware-Safe 16 kHz Audio Pipeline:** Captures audio on a dedicated `cpal` thread at any native device sample rate (e.g., 44.1 kHz / 48 kHz) and channel layout, downmixes to mono, applies an anti-aliased Blackman-windowed sinc resampler to **16 kHz**, and encodes **16-bit PCM WAV** in memory with `hound`.
- **Unified Multi-Model Engine:**
  - Async `Transcriber` trait with a single generic **OpenAI-Compatible Multipart Client** (`openai_compat.rs`) supporting **Groq Whisper**, **OpenAI**, and local OpenAI-compatible servers (`faster-whisper-server`, `whisper-server`, `mlx-whisper`, etc.).
  - **On-device Thai models** (`transcriber/local/`): **Paxa PoopeyASR** (the default), **Genius-Tree Pruksa**, **Pathumma ASR Streaming** and **VISAI OpenSpeech** run inside the app on ONNX Runtime. No server, API key or GPU.
  - Persistent JSON model profiles stored under Tauri's `app_config_dir()` (`config.json`).
- **Unicode / Thai-Safe Paste Injection:** Backs up the existing clipboard (text or image) via `arboard`, copies UTF-8 text, sleeps a configurable pre-paste delay (`50ms`), simulates layout-independent `Ctrl+V` (`VK_V = 0x56` on Windows) / `Cmd+V` (`kVK_ANSI_V = 0x09` on macOS) via `enigo` so pasting works even when a Thai keyboard layout is active, sleeps (`120ms`), and restores the previous clipboard.
- **Live Text While You Speak:** With Paxa PoopeyASR, the floating pill shows the words as you say them. The finished text is still pasted once, when you stop. Other models show their text after you stop.
- **OS-Isolated Non-Activating HUD:** Uses `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` + `SW_SHOWNOACTIVATE` on Windows (`windows-sys`) and `objc2` AppKit non-activating `NSWindow`/`NSPanel` hooks + `orderFrontRegardless` on macOS.

---

## Project Structure

```text
voicedrop/
├── app-icon.svg                      # Vector app icon source (use with `bun run icons`)
├── index.html                        # Settings window entry
├── pill.html                         # Floating Pill HUD entry
├── scripts/                          # Third-party notices and release build
├── src/
│   ├── api.ts                        # Typed Tauri v2 invoke/listen bindings
│   ├── types.ts                      # Shared TypeScript interfaces
│   ├── pill/                         # Minimal transparent Floating Pill Vue app
│   └── settings/                     # Settings Vue app (Models, Hotkeys & Audio, History)
└── src-tauri/
    ├── build.rs                      # Auto-bootstraps icons if missing + tauri_build
    ├── capabilities/default.json     # Tauri v2 ACL permissions
    ├── tauri.conf.json               # Tauri v2 multi-window config
    └── src/
        ├── audio/                    # cpal capture thread + 16kHz windowed-sinc resampler + WAV
        ├── transcriber/              # Transcriber trait, openai_compat.rs, local/ (on-device models)
        ├── os/                       # paste.rs + window.rs + windows.rs / macos.rs / fallback.rs
        ├── config.rs                 # JSON profile persistence in app_config_dir()
        ├── hotkeys.rs                # Global shortcut registration & Toggle/PTT dispatch
        ├── captions.rs               # Live text while the user is still speaking
        ├── state.rs                  # Thread-safe dictation pipeline & HUD orchestrator
        ├── icon.rs                   # Logo drawn in code for the tray states
        ├── tray.rs                   # Dynamic Tauri v2 system tray menu & status icon
        ├── commands.rs               # Frontend IPC commands
        └── lib.rs                    # Tauri v2 app entry & close-to-tray lifecycle
```

---

## Default Hotkeys

| Action | Default Shortcut |
| --- | --- |
| Start / Stop Dictation (Toggle or Push-to-Talk) | `CommandOrControl+Shift+Space` |
| Cycle Active STT Model | `Ctrl+Alt+M` |
| Switch Directly to Model Slot 1–9 | `Ctrl+Alt+1` … `Ctrl+Alt+9` |

All shortcuts can be customized in **Settings → Hotkeys & Audio**.

---

## Getting Started

### Prerequisites

- **Bun** 1.1+ (or Node.js 20+ with npm/pnpm)
- **Rust** stable toolchain (`rustup`, Cargo)
- **Tauri v2 OS prerequisites:**
  - **Windows:** WebView2 Runtime (preinstalled on Windows 10/11) and MSVC Build Tools
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`)

### Development

```bash
# 1. Install frontend dependencies
bun install

# 2. (Optional) Generate full multi-size icons from app-icon.svg
#    Note: src-tauri/build.rs also bootstraps valid default icons automatically on first build.
bun run icons

# 3. Launch VoiceDrop in development mode (starts in the System Tray)
bun run tauri:dev
```

> **Tip:** VoiceDrop starts silently in the System Tray. Click the tray icon (or right-click → **Settings...**) to configure your API keys, local server URLs, microphone, and hotkeys.

### Typecheck, Tests & Production Build

```bash
# Typecheck Vue + TypeScript and build frontend bundles
bun run build

# Run Rust unit tests (resampler, WAV encoding, endpoint normalization)
cargo test --manifest-path src-tauri/Cargo.toml

# Build production desktop installers
bun run tauri:build

# Build the Windows installers for a release, with checksums, into src-tauri/target/publish
bun run release
```

---

## Platform Permissions

### macOS
- **Microphone:** macOS prompts automatically on first recording (`NSMicrophoneUsageDescription`).
- **Accessibility (required for `Cmd+V` paste injection):** Grant access to VoiceDrop (or your terminal when running `tauri dev`) under **System Settings → Privacy & Security → Accessibility**.

### Windows
- Works out of the box for standard user applications. To paste into elevated (Administrator) windows, run VoiceDrop with matching elevation.

---

## On-Device Models

Open **Settings → Models**, pick (or add) an on-device profile and press **Download**. After that the model works offline. A new installation starts with Paxa PoopeyASR selected; it has to be downloaded once before the first dictation.

| Model | Download | Languages | License |
| --- | --- | --- | --- |
| [Paxa PoopeyASR](https://huggingface.co/paxalabs/paxa-poopeyasr-50m) (Paxa Labs), read as a stream, [int8 conversion](https://huggingface.co/pythainlp/pythaiasr-paxa-poopeyasr-50m-onnx) by PyThaiNLP | 57 MB | Thai, English, Isan | CC BY-SA 4.0 |
| [Pruksa-Stream v3.0](https://huggingface.co/geniustree/pruksa-stream) (Genius-Tree) | 663 MB | Thai, English | CC BY-SA 4.0 |
| [Pathumma ASR Streaming 0.6B](https://huggingface.co/nectec/Pathumma-asr-streaming-th-0.6b) (NECTEC), [8-bit conversion](https://huggingface.co/reclusive908/pathumma-asr-0.6b-web) by reclusive908 | 770 MB | Thai, English | NVIDIA Open Model License |
| [VISAI OpenSpeech](https://huggingface.co/VISAI-AI/visai-openspeech-offline-flash-preview) (VISAI AI), [int8 conversion](https://huggingface.co/ohmeet-com/visai-openspeech-offline-flash-onnx-int8) by OhMeet | 362 MB | Thai, English, Chinese | CC BY-SA 4.0 |

- The weights are downloaded by the user and are not part of this repository or its installers. VoiceDrop's MIT license does not cover them.
- Files are pinned by revision and SHA-256 in `src-tauri/src/transcriber/local/catalog.rs`.
- On Windows, `build.rs` downloads Microsoft's `onnxruntime.dll` on the first build and ships it next to the executable. It needs the Microsoft Visual C++ Redistributable.

---

## Compatible STT Backends (Examples)

| Backend | Base URL | Example Model | API Key |
| --- | --- | --- | --- |
| **Groq Whisper** | `https://api.groq.com/openai/v1` | `whisper-large-v3-turbo` | Required (`gsk_...`) |
| **OpenAI** | `https://api.openai.com/v1` | `gpt-4o-mini-transcribe` or `whisper-1` | Required (`sk-...`) |
| **faster-whisper-server / Speaches** | `http://127.0.0.1:8000/v1` | `Systran/faster-whisper-large-v3` | Optional |
| **mlx-whisper / whisper.cpp server** | `http://127.0.0.1:8080/v1` | `mlx-community/whisper-large-v3-turbo` | Optional |

---

## License

MIT — see [LICENSE](./LICENSE).
