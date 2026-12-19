<div align="center">

<img src="assets/vane.ico" alt="Vane icon" width="72" height="72" />

# Vane

**A featherlight, native Windows video player and single-clip trimmer.**

[![Latest Release](https://img.shields.io/github/v/release/Jaynik-S/Vane?style=flat&label=Release&labelColor=24170f&color=d9a366)](https://github.com/Jaynik-S/Vane/releases/latest)
![Platform: Windows 10/11 (ARM64 & x64)](https://img.shields.io/badge/Windows-ARM64%20%7C%20x64-19100c?style=flat&labelColor=24170f&color=d9a366)
![Rust 1.85+](https://img.shields.io/badge/Rust-1.85%2B-19100c?style=flat&labelColor=24170f&color=d9a366)
![UI: Native Win32 + GDI/GDI+](https://img.shields.io/badge/UI-Win32%20%2B%20D3D11-19100c?style=flat&labelColor=24170f&color=d9a366)

</div>

---

## Overview

Vane is a local Windows video player designed for fast playback, flexible speed control, and quick single-clip trimming—without launching a web runtime or a full nonlinear editor. Open `vane.exe`, drop in a video, scrub to the moment you want, mark In/Out, and export while you keep watching.

### Why Vane

- **Zero web runtime, single crate dependency:** Built directly on Rust `std` and Microsoft's `windows-sys` bindings. No Electron, WebView2, or background UI process.
- **Native Windows ARM64 & x64:** Engineered with ARM64 as a first-class target and compiled from the same source for x64.
- **Direct GPU presentation:** Loads `libmpv-2.dll` lazily on first file open and renders straight to a Win32 child window over Direct3D 11—no frame copies through Rust and no continuous UI render loop.
- **Sundial interface:** A single-row, per-monitor DPI-aware control bar drawn on demand with GDI+ vector shapes and ClearType text, styled in obsidian, brass, and gold-leaf tones.
- **Non-blocking, overwrite-safe export:** Runs FFmpeg on a background worker thread and publishes finished clips atomically without overwriting existing files.
- **Strictly local:** Media stays on your computer. No accounts, telemetry, or runtime network access.

---

## Visuals

> **Screenshots pending capture** — Capture the views below from a running `vane.exe` build, save them under `assets/`, and uncomment the image lines:
>
> - `assets/screenshot-player.png` — Active video playback showing the Sundial inline control bar and gold-leaf trim handles.
> - `assets/screenshot-welcome.png` — Empty welcome state with the brass sundial gnomon emblem and `Open video` button.
> - `assets/screenshot-settings.png` — Floating Sundial Settings panel (`Ctrl+,`) displaying the General or Shortcuts tab.

<!--
![Vane playback and trim bar](assets/screenshot-player.png)

| Welcome Screen | Settings Panel |
| :---: | :---: |
| ![Vane welcome screen](assets/screenshot-welcome.png) | ![Vane settings panel](assets/screenshot-settings.png) |
-->

---

## Key Features & Use Cases

### Core Capabilities

- **Responsive Playback & Speed Control:** Hardware-accelerated decoding (`hwdec=auto`) with software fallback, frame-by-frame stepping (`,` / `.`), preset speeds from `0.25×` to `4×`, fine incremental speed adjustments, and a one-key quick-speed toggle (default `2.5× ↔ 1×`).
- **Single-Clip Trimming:** Toggleable curved brass In/Out handles with a gold-leaf selection interval on the timeline. All trim boundaries are tracked in source time regardless of playback speed or mute state.
- **Two Export Modes:** Instant lossless **Fast copy** in the source container, or frame-accurate **Precise** H.264/AAC MP4 re-encoding. Keep watching while exporting; closing Vane mid-export pauses playback and waits for the job to finish.
- **Customizable Controls & Settings:** Floating settings panel (`Ctrl+,`) with **General** preferences (seek step, quick speed, speed increment, volume step, default export mode, default export folder, hardware decoding toggle) and **Shortcuts** rebinding with automatic conflict swapping.
- **Fullscreen & Context Menus:** Auto-hiding fullscreen controls and cursor after 2 seconds of inactivity, plus Sundial-styled right-click menus on the video, speed readout, trim controls, and export button.

### Typical Use Cases

- **Reviewing lectures, meetings, or screen recordings** with custom quick-speed toggles (`G`) and fine speed steps (`S`/`D`).
- **Snipping bug reproductions, demos, or gameplay highlights** in seconds without opening a heavy video editor.
- **Lightweight daily playback** on Windows ARM64 and x64 laptops where idle overhead and battery life matter.

---

## Getting Started & Usage

### Download

Download the latest release ZIP from the **[GitHub Releases](https://github.com/Jaynik-S/Vane/releases/latest)** page and choose the archive for your Windows architecture:

| Architecture | Download Archive | Notes |
| --- | --- | --- |
| **Windows ARM64** (Snapdragon / ARM laptops) | `Vane-aarch64.zip` | Includes `vane.exe` + `libmpv-2.dll` (ARM64) |
| **Windows x64** (Intel / AMD PCs) | `Vane-x86_64.zip` | Includes `vane.exe` + `libmpv-2.dll` (x64) |

1. Extract the ZIP to any folder (keep `vane.exe` and `libmpv-2.dll` together in the same directory).
2. Double-click `vane.exe`, drag and drop a video onto it, or pass a file path on the command line:

```powershell
.\vane.exe "C:\path\to\video.mp4"
```

> **Note:** Playback works out of the box with just `vane.exe` and `libmpv-2.dll`—no installation required. Clip export requires `ffmpeg.exe` either placed beside `vane.exe` or available on `PATH` (use a build with `libx264` and `aac` for **Precise** mode).

### Opening Videos

- **Drag and drop** a local video file onto the window
- Press **`Ctrl+O`** (or **`Enter`** on the welcome screen)
- Pass a file path on the command line: `vane.exe "C:\path\to\video.mp4"`

### Trimming & Exporting a Clip

1. **Mark the range:** Seek to the start frame and press **`I`**, then seek to the end frame and press **`O`** (or click the scissors icon / press **`T`** and drag the brass handles). Right-click the scissors icon or handles and choose **Reset trim** to restore the full duration.
2. **Choose a mode:** Right-click the export icon (or the video) to switch between **Fast copy** and **Precise**:

   | Mode | How it works | Output | Best for |
   | --- | --- | --- | --- |
   | **Fast copy** | Lossless packet copy (`-c copy`) | Source container (`.mp4`, `.mov`, `.mkv`, `.avi`, `.webm`, `.ts`, `.m4v`, `.wmv`; `.mkv` fallback) | Instant cuts where keyframe-aligned boundaries are acceptable |
   | **Precise** | Re-encodes video (`libx264`, CRF 18, `yuv420p`) and audio (`aac` 192k, `+faststart`) | `.mp4` (SDR) | Frame-accurate boundaries between keyframes |

3. **Export:** Click the export icon or press **`E`** and pick a new filename. Existing files are never overwritten.

Exports always use source timestamps (unaffected by playback speed or mute) and include the primary video stream and audio tracks when present; subtitles, chapters, and attachments are omitted.

### Controls & Shortcuts

Actions marked with `*` can be rebound in **Settings → Shortcuts** (`Ctrl+,`). Rebinding a key already assigned to another action swaps the two bindings automatically.

| Action | Default Shortcut / Input |
| --- | --- |
| Open a video | `Ctrl+O`, drag & drop, or `Enter` on welcome screen |
| Play / Pause `*` | `Space` or click video |
| Rewind / Fast-forward `*` | `Left` / `Right` (configurable, default `5s`) |
| Seek | Click or drag timeline; `Home` to restart |
| Step one frame back / forward | `,` / `.` |
| Preset speed (`0.25×`–`4×`) | `-` / `+`, `0` to reset to `1×`, or click speed readout |
| Quick speed toggle `*` | `G` (configurable, default `2.5× ↔ 1×`) |
| Fine speed slower / faster `*` | `S` / `D` (configurable, default `0.1×` step) |
| Volume & Mute `*` | `Up` / `Down` (default `5%` step), `M` |
| Fullscreen `*` | `F`, `F11`, or double-click video; `Esc` to exit |
| Show / hide trim handles `*` | `T` or scissors icon (`Esc` hides handles when windowed) |
| Mark In / Out `*` | `I` / `O`, drag brass handles, or right-click Trim |
| Export clip `*` | `E` or export icon (right-click to switch Fast copy / Precise) |
| Settings | `Ctrl+,` or sliders icon |

### Configuration & Diagnostics

- **Settings file:** Saved automatically as plain `key=value` lines at `%APPDATA%\Vane\settings.ini`.
- **Custom settings path:** Set `VANE_SETTINGS_PATH` to store/read `settings.ini` elsewhere.
- **mpv diagnostic log:** Set `VANE_MPV_LOG` to a file path to record decoding and playback logs (note: logs may include media file paths).

---

## Building from Source

### Prerequisites

- **OS:** Windows 10 or 11
- **Toolchain:** Stable Rust **1.85+** with a matching Windows linker:
  - **MSVC:** Visual Studio C++ Build Tools + Windows SDK (`rc.exe` embeds the app icon and version metadata)
  - **gnullvm:** LLVM-MinGW on `PATH` (`windres` embeds the app icon and version metadata)
- **Packaging utilities:** PowerShell, `curl.exe`, and 7-Zip (`7z.exe`) or Windows `tar.exe` to unpack the SHA-256-verified `libmpv` archive
- **Optional:** `ffmpeg.exe` and `ffprobe.exe` on `PATH` for `-WithFFmpeg` packaging and integration tests

### Build & Package

```powershell
# Build release binary, fetch checksum-verified libmpv-2.dll, and create dist\Vane-<arch>\ + .zip
.\scripts\Build.ps1

# Same as above, plus bundle your installed ffmpeg.exe
.\scripts\Build.ps1 -WithFFmpeg

# Cross-build for a specific architecture (requires the matching Rust target and linker)
.\scripts\Build.ps1 -Arch x86_64
.\scripts\Build.ps1 -Arch aarch64
```

For a plain `cargo build --release`, copy the matching `libmpv-2.dll` (fetched via `.\scripts\Get-Mpv.ps1 -Arch <aarch64|x86_64>`) next to `vane.exe` before opening a video.

### Lint & Test

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked

# Real FFmpeg/ffprobe clip export tests (generates and verifies MP4, MKV, and MOV fixtures)
cargo test --locked --test clips -- --ignored --nocapture

# Native UI integration test (opens Vane to verify playback, resize, seek, 4x speed, and clean exit)
# Replace Vane-aarch64 with Vane-x86_64 on x64 builds
.\scripts\Test-Player.ps1 -Player .\dist\Vane-aarch64\vane.exe
```

---

## How It Works

Vane separates pure playback/timeline/export logic from Win32 windowing and rendering. The main thread runs a standard blocking Win32 `GetMessageW` loop—there is no background polling loop or frame-by-frame UI tick.

```mermaid
flowchart LR
    Input["Win32 Input & Events\n(Keyboard, Mouse, Drag & Drop)"] --> App["App Loop (src/main.rs)\nWin32 Message Pump"]
    App -->|"Hit-test & DPI Layout"| UI["Layout & Timeline\n(src/ui.rs, src/timeline.rs)"]
    App -->|"On-demand Repaint"| Paint["GDI+ / GDI Canvas\n(src/paint.rs, src/canvas.rs)"]
    App -->|"Async Commands"| Mpv["libmpv-2.dll (src/player.rs)\nDirect3D 11 Child HWND"]
    Mpv -->|"PostMessageW(WAKE)"| App
    App -->|"Worker Thread"| Export["FFmpeg Export (src/export.rs)\nTemp Dir → MoveFileW"]
    Export -->|"PostMessageW(WAKE)"| App
    App <-->|"Load / Save INI"| Settings["Settings & Panel\n(src/settings.rs, src/settings_panel.rs)"]
```

### Architecture & Module Map

| Module | Responsibility |
| --- | --- |
| [`src/main.rs`](src/main.rs) | Win32 message loop, input dispatch, drag/seek handling, export lifecycle, and app state |
| [`src/player.rs`](src/player.rs) | Narrow dynamic binding to `libmpv` client API 2.x; lazy DLL load, D3D11 child-window presentation, async commands, and `WAKE` notifications |
| [`src/timeline.rs`](src/timeline.rs) | Source-time position, duration, ordered In/Out trim bounds, speed steps, and clock formatting |
| [`src/ui.rs`](src/ui.rs) | Window-independent DIP geometry and hit-testing shared by rendering and mouse input |
| [`src/paint.rs`](src/paint.rs) & [`src/canvas.rs`](src/canvas.rs) | Sundial S1 visuals rendered to a double-buffered control strip via GDI+ vectors and ClearType GDI text |
| [`src/window.rs`](src/window.rs) | Win32 window creation, DWM dark frame, per-monitor DPI scaling, fullscreen transitions, and cursor management |
| [`src/dialog.rs`](src/dialog.rs) | Native Open/Save file dialogs and Sundial-styled popup context menus |
| [`src/settings.rs`](src/settings.rs) & [`src/settings_panel.rs`](src/settings_panel.rs) | INI persistence, keybind conflict swapping, and the floating General/Shortcuts settings panel |
| [`src/export.rs`](src/export.rs) | FFmpeg argument construction for Fast copy and Precise modes, scratch directory handling, and atomic `MoveFileW` publishing |

See [`ARCHITECTURE.md`](ARCHITECTURE.md) for the concise design rationale.

---

## Components & Licensing

- **[windows-sys](https://github.com/microsoft/windows-rs)** — Rust bindings for the Win32 API.
- **[mpv](https://github.com/mpv-player/mpv)** — Playback engine via [shinchiro's Windows builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210).
- **[FFmpeg](https://ffmpeg.org/)** — External CLI used for clip export.

Third-party binaries are excluded from the source repository and fetched/verified at packaging time. Packaged builds are intended for local use; review each component's license and source distribution requirements before redistributing binaries.
