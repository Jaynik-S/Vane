<div align="center">

<img src="assets/vane.ico" alt="Vane icon" width="72" height="72" />

# Vane

**A native Windows video player built to scrub, trim, and export a clip without leaving playback.**

[![Release](https://img.shields.io/badge/version-0.2.2-d4a259?style=flat-square)](https://github.com/Jaynik-S/Vane/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-3b3129?style=flat-square)](#getting-started)
[![Architecture](https://img.shields.io/badge/arch-x64%20%7C%20ARM64-3b3129?style=flat-square)](#getting-started)

[Download x64](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-x86_64.zip) ·
[Download ARM64](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-aarch64.zip) ·
[Quick Start](#getting-started) ·
[Shortcuts](#playback-shortcuts) ·
[How It Works](#how-it-works)

<br />

![Vane playing Fractal.mp4 with a 15-second selection highlighted between two gold trim handles](assets/player.png)

</div>

---

## Overview

Most media players only play video, and full editors are slow to open when you just want one clip. **Vane** combines everyday local playback with single-clip trimming in a lightweight native Windows app.

Written in Rust with `windows-sys` and Windows GDI/GDI+, Vane embeds `libmpv` directly in a child window so Direct3D 11 presents frames without passing pixels through Rust. There is no web runtime, no separate UI process, and no continuous render loop.

## Key Features

| Capability | When it helps | What you get |
| --- | --- | --- |
| **Zero-overhead playback** | Opening large MP4, MKV, or MOV files on Windows x64 or ARM64 | Hardware-decoded playback via `libmpv` (with software fallback) and direct D3D11 presentation |
| **Inline single-clip trimming** | Grabbing a highlight or cutting out the moment you need | Source-time `In` / `Out` handles right on the seek bar, live range duration, and **L** to loop the selection |
| **Fast & precise export** | Sharing a clip quickly vs. cutting cleanly between keyframes | Background FFmpeg worker that copies streams in **Fast** mode or re-encodes H.264/AAC MP4 in **Precise** mode without interrupting playback |
| **Responsive speed control** | Reviewing recordings or finding an exact frame | Step speed with **S** / **D**, toggle a custom quick speed with **G**, step frame-by-frame with `,` / `.`, and reset to `1×` with **0** or **R** |
| **Customizable shortcuts & settings** | Matching muscle memory from other players | Floating **Ctrl+,** settings panel with persisted preferences and conflict-swapping keybinds in `%APPDATA%\Vane\settings.ini` |
| **Portable & non-intrusive** | Trying Vane without changing system defaults | Extract anywhere, optionally register in **Open with**, and remove cleanly with `Unregister-Vane.cmd` |
| **Small in-place updates** | Staying current without re-downloading `libmpv` | Background release check on launch plus **Updates** in **Ctrl+,** — downloads only `vane.exe` (~0.6 MB) when `libmpv` is unchanged, or swaps the full ZIP when `libmpv` bumps |

## Getting Started

### 1. Download and launch

1. Download the archive for your PC: **[Vane-x86_64.zip](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-x86_64.zip)** (Intel/AMD) or **[Vane-aarch64.zip](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-aarch64.zip)** (Snapdragon).
2. Choose **Extract All** on Windows 10 or 11 and place the folder somewhere permanent. Keep `libmpv-2.dll` beside `vane.exe`.
3. Open `vane.exe` and drag a video onto the window, or press **Ctrl+O**. Playback works without FFmpeg.

> **Optional for clip export:** Place [FFmpeg](https://ffmpeg.org/download.html#build-windows) (`ffmpeg.exe`) beside `vane.exe` or add it to your `PATH`. Release ZIPs omit FFmpeg.

### 2. Save your first clip

1. Press **I** at the start and **O** at the end, or press **T** to show the gold trim handles and drag them into place.
2. Press **L** to loop the selected range. Press **[** or **]** to jump straight to the `In` or `Out` edge.
3. Right-click the export arrow to choose **Fast** (stream copy, original container) or **Precise** (H.264/AAC MP4).
4. Press **E** and choose a destination file. Vane shows progress in the bar while you keep watching, and never overwrites an existing file. To abort, right-click the export arrow and select **Cancel export**.

<details>
<summary><strong>Open videos from File Explorer (optional)</strong></summary>

1. Double-click `Register-Vane.cmd` in the extracted folder. This adds Vane to **Open with** for your Windows account without changing your defaults.
2. Right-click an MP4 and choose **Open with → Choose another app → Vane**. Select **Always** (Windows 11) or check **Always use this app** (Windows 10) to make it the default.
3. For other extensions (such as `.mkv` or `.mov`), open **Settings → Apps → Default apps** and assign Vane per extension. See [Microsoft's default apps guide](https://support.microsoft.com/en-us/windows/apps/change-default-apps-in-windows).

If Vane does not appear in the list, browse to `vane.exe` via **Choose an app on your PC** or **Look for another app on this PC**.

If you move the folder, run `Register-Vane.cmd` again from the new location. To uninstall, switch defaults to another player, run `Unregister-Vane.cmd`, and delete the folder. Preferences remain in `%APPDATA%\Vane\settings.ini`.

</details>

## Playback Shortcuts

| Action | Default |
| --- | --- |
| Play or pause | `Space` |
| Seek back or forward | `←` / `→` |
| Jump to start | `Home` |
| Step one frame back or forward | `,` / `.` |
| Change speed, toggle quick speed | `S` / `D`, `G` |
| Reset speed to `1×` | `0` or `R` |
| Adjust volume, mute | Mouse wheel or `↑` / `↓`, `M` |
| Show or hide trim handles | `T` |
| Mark In / Out, jump to In / Out | `I` / `O`, `[` / `]` (or `Shift+I` / `Shift+O`) |
| Loop trimmed selection | `L` |
| Export clip | `E` |
| Toggle fullscreen | `F` or `F11` |
| Open video | `Ctrl+O` |
| Open settings and customize shortcuts | `Ctrl+,` |

## How It Works

When you press **E** to export a clip, Vane captures the ordered source-time `In` and `Out` endpoints from `src/timeline.rs` (independent of playback speed), prompts for a non-colliding output path, and spawns `ffmpeg.exe` on a background worker thread (`src/export.rs`). Progress lines stream back to the Win32 window thread while `libmpv` continues presenting frames in its own child window (`src/player.rs`).

```mermaid
flowchart LR
    Input["Win32 Input / Shortcuts"] --> App["App State (src/main.rs)"]
    App --> Timeline["Source-Time Timeline (src/timeline.rs)"]
    App --> Settings["Settings & Keybinds (src/settings.rs)"]
    App --> Player["libmpv Child Window (src/player.rs)"]
    App --> Export["FFmpeg Worker (src/export.rs)"]
    Player --> D3D["Direct3D 11 Video Surface"]
    Export --> File["Clip File (No Overwrite)"]
```

- **UI & rendering:** `src/ui.rs`, `src/canvas.rs`, `src/paint.rs`, and `src/settings_panel.rs` handle layout, hit-testing, and GDI/GDI+ painting with per-monitor DPI support.
- **Safety & isolation:** Timeline math and keybind rules have zero Windows handle dependencies so they can be unit-tested directly.
- **Persistence:** User preferences, window bounds, volume, mute state, and custom keybinds are stored in `%APPDATA%\Vane\settings.ini` (overridable via `VANE_SETTINGS_PATH`).

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full design rationale and verification checklist.

<details>
<summary><strong>Build from source on Windows</strong></summary>

**Prerequisites:** Rust 1.85 or newer with a Windows linker and resource compiler.

`scripts/Build.ps1` compiles the release binary, downloads a [pinned `libmpv` build](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210) (`scripts/Get-Mpv.ps1`), verifies its SHA-256 hash, unpacks it with 7-Zip or Windows `tar`, and packages a runnable folder plus ZIP under `dist\`.

```powershell
.\scripts\Build.ps1
cargo test --locked
```

- Pass `-Arch aarch64` or `-Arch x86_64` to target another architecture (with its Rust target and toolchain installed).
- Pass `-WithFFmpeg` to bundle an installed standalone `ffmpeg.exe` into the output archive.
- `tests/clips.rs` includes an ignored end-to-end FFmpeg export test (`export_real_clips`) that requires `ffmpeg` with `libx264` and `ffprobe` on `PATH`.

</details>

## License and Credits

This repository has no separate root `LICENSE` file. Package metadata in [Cargo.toml](Cargo.toml) marks the crate as `publish = false` at version `0.2.2`.

Vane builds on:
- [windows-sys](https://github.com/microsoft/windows-rs) — Rust bindings for Windows APIs
- [mpv](https://github.com/mpv-player/mpv) (`libmpv`, packaged from [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)) — video decoding and presentation
- [FFmpeg](https://ffmpeg.org/) *(optional, not bundled)* — clip stream copying and H.264/AAC encoding

Each project is governed by its own license.
