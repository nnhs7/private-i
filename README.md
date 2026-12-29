<div align="center">

<img src="assets/icon.png" width="112" alt="Private I logo">

# Private I

An activity tracker for Windows. Tracking and AI both run on your PC.

[![CI](https://github.com/nnhs7/private-i/actions/workflows/ci.yml/badge.svg)](https://github.com/nnhs7/private-i/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nnhs7/private-i)](https://github.com/nnhs7/private-i/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)

**English** · [한국어](README.ko.md)

</div>

Private I records the foreground window and shows your day as a schedule. A local LLM groups related activity into topics such as "Operating Systems assignment". The app's interface is in Korean.

![Daily schedule (sample data)](assets/screenshot.png)

## Install

Download `Private.I_x.y.z_x64-setup.exe` from [Releases](https://github.com/nnhs7/private-i/releases/latest) and run it. Requires 64-bit Windows 10 or 11.

The installer is not code-signed, so SmartScreen may warn you. Choose **More info → Run anyway**.

To update, open **설정 (Settings) → 업데이트 확인 (Check for updates)**. Your records and models are kept.

## Features

- Time per app and per site
- Daily schedule and list views
- Topic grouping with a local LLM, with renamable topics
- Reads Chrome, Edge and Whale addresses without an extension
- YouTube watch time per channel
- Away detection (5 minutes by default, except during video and full-screen apps)
- Four color themes
- Runs in the tray, can be paused, starts with Windows

## AI models

Topic grouping needs a model, which you download from Settings. Everything else works without one.

| Model | Size | Memory | Notes |
|---|---|---|---|
| Qwen3.5 9B | 5.3 GB | ~8 GB | Default. Most specific topic names |
| Gemma 4 E4B | 4.6 GB | ~7 GB | Faster than 9B |
| Qwen3.5 4B | 2.6 GB | ~4 GB | For PCs with 8 GB of RAM |

A day is grouped automatically once it is over and you are away, or right away with **지금 정리 (Group now)**. It uses the GPU through Vulkan and falls back to the CPU.

To add a model by hand, put the `Q4_K_M` file from [unsloth](https://huggingface.co/unsloth) in `%APPDATA%\PrivateI\models\` without renaming it.

## Privacy

Records are stored in `%APPDATA%\PrivateI\privatei.db`. Deleting that file deletes all of them.

| Stored | Example |
|---|---|
| Start and end time, away or not | 09:12:03 – 09:40:51 |
| Process name | `chrome.exe` |
| Window title | `Inbox - Gmail - Chrome` |
| Browser address | `mail.google.com/mail/u/0` (anything after `?` or `#` is dropped) |
| Channel name | For video playing in the browser, from Windows media info, or from the page on `youtube.com/watch` |
| App and site icons | Copied from the executable and the browser's cache |

Keystrokes, screen contents, the clipboard and file contents are never read. Window titles can include email subjects and document names, and the database is not encrypted yet.

There is no server, account or telemetry. The app connects only when you click to download a model or to check for or install an update. Downloads are verified with SHA-256.

All network code is in [`crates/net`](crates/net). In CI, [`scripts/check-no-network.sh`](scripts/check-no-network.sh) checks the dependencies, source, CSP and built executable.

<details>
<summary>Notes for auditors</summary>

- `reqwest` appears in `Cargo.lock` because Tauri uses it on Android and iOS. It is not in the desktop build.
- Tauri pulls in tokio's socket support. The app's code never calls it.
- llama.cpp's model download module is never called, so the linker drops it.
- If WebView2 is missing, the installer downloads it from Microsoft.

</details>

## Building

You need stable Rust (MSVC), Node.js 20+, Visual Studio Build Tools (C++), CMake and LLVM. GPU builds also need the Vulkan SDK.

```sh
git clone https://github.com/nnhs7/private-i.git
cd private-i
npm install

npx tauri dev                    # development
npx tauri build                  # CPU build
npx tauri build --features gpu   # Vulkan build
```

The installer is written to `target/release/bundle/nsis/`.

If `tauri dev` shows a blank window, a filter such as AdGuard may be blocking the local connection. Add an exception for `msedgewebview2.exe`.

```sh
cargo test --workspace
sh scripts/check-no-network.sh
```

## Layout

```
crates/core       URL cleanup, away detection, timeline
crates/store      SQLite
crates/platform   Windows API
crates/ai         title cleanup, prompt, llama.cpp
crates/net        model and update downloads
src-tauri         tracking loop, tray, commands
src               Svelte 5 frontend
```

Window changes arrive through WinEvent hooks. Raw events are stored as they are, and short switches are merged when a day is opened. The LLM only names activities. Durations are computed in code.

## To do

- [ ] Weekly and monthly views
- [ ] App and site exclusions
- [ ] Database encryption
- [ ] Browser extension
- [ ] macOS
- [ ] Code signing

## Contributing

Issues and pull requests are welcome. Please open an issue before starting a large change. Changes that use the network outside `crates/net` will not be accepted.

## License

[GPL-3.0-or-later](LICENSE). The bundled Galmuri and Pretendard fonts are under the SIL OFL 1.1.
