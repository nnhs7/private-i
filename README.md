<div align="center">

<img src="assets/icon.png" width="112" alt="Private I logo">

# Private I

**A private eye for your own day. The case file never leaves your computer.**

Private I quietly records which window you actually had in front of you,
and at the end of the day shows it as a timeline with time per app and per site.

[![CI](https://github.com/nnhs7/private-i/actions/workflows/ci.yml/badge.svg)](https://github.com/nnhs7/private-i/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-informational)
![Network: only when you click](https://img.shields.io/badge/network-only%20when%20you%20click-success)

**English** · [한국어](README.ko.md)

</div>

---

## Features

- **Automatic, foreground only.** Records the process and window title of the window in front of you.
  Music playing in a closed window or apps running in the background are not counted.
- **Browser addresses without an extension.** In Chrome, Edge and Whale, Private I reads the address bar
  through Windows UI Automation. If that fails, it falls back to the window title.
- **Honest away time.** No keyboard or mouse input for 5 minutes (configurable) counts as away,
  and the away period starts at your last input. Watching a video or playing a full-screen game does not count as away.
  Locking the screen counts as away immediately.
- **A daily schedule.** Pick a day to see what you did hour by hour, as a vertical schedule or a list, with app icons
  and time per app and per site. Switches shorter than 30 seconds (configurable) are folded into the activity around them.
- **Topics, by an AI on your own PC.** When a day is over, a language model running locally groups it into topics
  named after what you actually worked on, such as "Operating Systems assignment" or "Stardew Valley", with the time
  spent on each and when. Videos are grouped by channel, such as "YouTube (channel) watching"; channels you watched for less than 10 minutes
  are grouped as just "YouTube". It runs while you are away from the keyboard, or right away when you click **Organize now** (with a progress bar), on the GPU
  through Vulkan when one is available, otherwise on the CPU.
- **Lives in the tray.** Pause and resume tracking, open today's review, or quit from the tray menu.
  Starts with Windows (can be turned off).
- **Light.** No polling: Windows wakes Private I only when the foreground window or its title changes.
  With the window closed it is a single small process using almost no CPU.

## Privacy

Private I has no server, no account and no telemetry. It goes online only when you click a button: to download the
AI model, or to check for and download an update. Your records are never sent anywhere.
You don't have to take our word for it. [Check it yourself](#verify-it-yourself).

### What is recorded

| Field | Example |
|---|---|
| Start and end time | 09:12:03 – 09:40:51 |
| Process name | `chrome.exe` |
| Window title | `Inbox - Gmail - Chrome` |
| Address (browsers only) | `mail.google.com/mail/u/0`: domain and path only. Everything after `?` or `#` is removed before saving. |
| Away | yes / no |
| App icon | taken once from the program file, to show next to its name |
| Site icon | copied once from the browser's own icon cache on this PC; nothing is downloaded |
| YouTube channel | read from the open page, only on `youtube.com/watch` |

Private I does **not** record keystrokes, screenshots, clipboard contents or file contents.
For input, it only asks Windows *when* the last input happened.

Window titles can contain personal text such as email subjects or document names. They are stored as is
for now. An exclusion list and database encryption are on the [roadmap](#roadmap).

### Where it is stored

In one SQLite file, `%APPDATA%\PrivateI\privatei.db`, together with the topics the AI produced.
Nothing is deleted automatically. Delete the file and your history is gone.

### What is sent

Nothing.

### Verify it yourself

- Only one crate, [`crates/net`](crates/net), may contain network code. It downloads a model file from a fixed
  Hugging Face address and checks it against a SHA-256 hash built into the app, and asks GitHub for the latest
  release, whose installer is checked against the SHA-256 that GitHub lists for it. It sends nothing else.
- [`scripts/check-no-network.sh`](scripts/check-no-network.sh) runs in CI on every push and fails if:
  1. any HTTP or WebSocket library (reqwest, hyper, ureq, …) reaches the Windows or macOS build except through
     `crates/net`;
  2. Rust code outside `crates/net` uses sockets, Windows networking APIs, or launches other programs;
  3. the web view's Content Security Policy allows anything but talking to the app itself;
  4. the frontend contains `fetch`, `XMLHttpRequest`, `WebSocket`, navigation, or remote URLs;
  5. the built executable refers to a Windows HTTP library (`WinHTTP`, `WinINet`, `URLMon`).
- The AI model is a file on your disk, run by llama.cpp inside the app. Your records go into it and the topics
  come out; nothing else is involved.
- Fonts come from Windows; nothing is downloaded at runtime.

<details>
<summary>Things worth knowing</summary>

- `Cargo.lock` lists `reqwest` because Tauri uses it on Android and iOS. It is never compiled into the
  desktop build, which is why the check inspects the real per-target dependency tree.
- Tauri's async runtime (tokio) is compiled with its socket feature, which Tauri uses for single-instance
  handling on macOS. Private I's code never calls it, and check 2 above enforces that.
- llama.cpp's source includes an optional module that can download models. The Rust bindings always compile
  it, but nothing in the app calls it, so the linker leaves it out.
- The UI is drawn by Microsoft WebView2. The CSP above blocks it from connecting anywhere.
- On a PC without WebView2, the installer downloads it from Microsoft. It ships with Windows 11 and recent
  Windows 10. This is part of installation and unrelated to your records.

</details>

## Installation

Download `Private.I_x.y.z_x64-setup.exe` from [Releases](https://github.com/nnhs7/private-i/releases) and run it.

> [!NOTE]
> The installer is not code-signed yet, so Windows SmartScreen may warn about an unknown publisher.
> Choose **More info → Run anyway**.

Requires Windows 10 or 11 (64-bit).

To update, open **Settings** and click **Check for updates**, or run the newer installer yourself. Either way the
app is replaced and your records and model are kept.

### AI model

Topics need a model file. Open **Settings**, pick a model and click **Download**; the app shows what it will
download and from where before it starts. It recommends one for your PC's memory:

| Model | Size | Memory | |
|---|---|---|---|
| Qwen3.5 9B (default) | 5.3 GB | about 8 GB | most specific topic names |
| Gemma 4 E4B | 4.6 GB | about 7 GB | faster, a little less specific |
| Qwen3.5 4B | 2.6 GB | about 4 GB | for PCs with 8 GB of memory |

You can also download one of these `Q4_K_M` files from [unsloth](https://huggingface.co/unsloth) yourself, keep its name and put it in
`%APPDATA%\PrivateI\models\`. Without a model, everything else works and the topics section says so.
A GPU with 8 GB or more makes a day take seconds instead of a minute.

## Building from source

**Prerequisites**

- [Rust](https://rustup.rs) (stable, MSVC toolchain)
- [Node.js](https://nodejs.org) 20+
- Visual Studio Build Tools with **Desktop development with C++**
- [CMake](https://cmake.org) and [LLVM](https://llvm.org) (for building llama.cpp)
- [Vulkan SDK](https://vulkan.lunarg.com), only for GPU builds
- WebView2 Runtime (preinstalled on Windows 11)

```sh
git clone https://github.com/nnhs7/private-i.git
cd private-i
npm install

npx tauri dev       # run in development mode
npx tauri build     # installer in target/release/bundle/nsis/
npx tauri build --features gpu   # the same, with Vulkan GPU acceleration
```

> [!TIP]
> If the window stays blank in `tauri dev`, an ad blocker or security tool that filters local traffic
> (for example AdGuard) may be breaking the connection to the dev server. Exclude `msedgewebview2.exe`
> from filtering. Release builds are not affected.

**Tests and checks**

```sh
cargo test --workspace
sh scripts/check-no-network.sh                              # source and dependencies
sh scripts/check-no-network.sh target/release/privatei.exe  # plus a built executable
```

**See what is being recorded**

```sh
cargo run -p privatei-store --example today      # raw records of the last 24 hours (works while the app runs)
cargo run -p privatei-store --example today 1    # last hour
cargo run -p privatei-platform --example probe   # what the tracker sees right now (writes nothing)
cargo run --release -p privatei-ai --example topics -- 2026-12-23            # the lines the model would see
cargo run --release -p privatei-ai --example topics -- 2026-12-23 model.gguf # group that day into topics (writes nothing)
```

## How it works

```
crates/
  core/       OS-independent rules: URL cleanup, away and video detection, timeline building (no I/O, tested)
  store/      SQLite storage; the only place that knows the schema
  platform/   OS-specific code: os_windows.rs today, os_macos.rs later
  ai/         turns a day into topics: title cleanup, prompt, llama.cpp, grouping (no network)
  net/        the only crate allowed to use the network: the model download
src-tauri/    the app: tracking loop, tray, commands for the UI
src/          the UI (Svelte 5)
```

**Raw records stay raw.** The `events` table is append-only, except that the end time of the ongoing event
is extended. Merging short switches and every other cleanup are computed from the raw records each time you
open a day, so changing a rule applies to your whole history. Per-app totals come from the raw records.

**Event-driven, not polling.** Private I registers WinEvent hooks for foreground and title changes, with the
title hook narrowed to the foreground process. Otherwise it wakes every 10 seconds only to check idle time.
The address bar is read only when a browser window or its title changes.

**Topics.** Window titles are cleaned up first (counters, spinners and suffixes such as " - YouTube" go), and
identical (app, site, title) rows are summed, which turns a day of a thousand records into a few dozen lines.
The model only writes, for each line, what it is about and what was done. Lines about the same thing become one
topic, and the code adds up the time, so the model never does arithmetic. Its output is constrained by a grammar,
so it always parses.

To keep names the same from day to day, a program whose window title is mostly one name close to its own
(a game such as `TFT` or `Endfield`) is named by that title instead of by the model, and the model sees the topic
names of the surrounding days. Rename a topic in the list view and the new name sticks to that topic on every day,
past and future.

**Self-changing titles.** Terminal spinners or `(3) Inbox`-style counters change titles on their own.
A title-only change within the same app and site is ignored while there is no input, and an event lasts
at least 10 seconds.

## Roadmap

- [x] Foreground tracking, away detection, browser addresses
- [x] Daily schedule and per-app and per-site totals
- [x] Tray, start with Windows, no-network check in CI
- [x] Group the day into topics with a local LLM (llama.cpp built in, GPU through Vulkan)
- [x] Download the model in the app, once and only after you agree; choose a smaller model for lighter PCs
- [ ] Weekly and monthly reviews
- [ ] Exclusion list for apps and sites, database encryption
- [ ] Optional browser extension over Native Messaging (no network port)
- [ ] macOS support
- [x] In-app update check and install
- [ ] Code-signed installer

## Contributing

Bug reports and pull requests are welcome. Please open an issue first for larger changes.

Before sending a pull request, run `cargo test --workspace` and `sh scripts/check-no-network.sh`.
A change that adds network access outside `crates/net` will not be accepted.

## License

[GPL-3.0-or-later](LICENSE).

GPL was chosen deliberately: anyone may use, study and modify Private I, but no one can ship a closed version
of it with tracking added. Modified versions must be released under the same terms.
