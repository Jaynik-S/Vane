# Vane

A native Windows video player and single-clip trimmer. Open **vane.exe** with **libmpv-2.dll** beside it. Drop a local video, press **Ctrl+O**, or pass a file path on the command line. Media stays on your computer.

## Controls

| Action | Shortcut |
| --- | --- |
| Open a video | Ctrl+O, drag and drop, or Enter on the welcome screen |
| Play or pause | Space or click the video |
| Go back or forward (configurable, default 5 seconds) | Left or Right |
| Seek | Click or drag the timeline, Home to restart |
| Step one frame back or forward | Comma or period |
| Change speed from 0.25× to 4× | Minus or plus, 0 to reset, or the speed dropdown |
| Quick speed toggle (configurable, default 2.5× ↔ 1×) | G |
| Adjust speed by configurable step (default 0.1×) | S (slower) or D (faster) |
| Volume and mute | Up or Down, M |
| Fullscreen | F, F11, or double-click the video. Escape to return |
| Show or hide trimming | T or the scissors icon |
| Mark start and end | I and O, right-click Trim, or drag the curved brass handles |
| Export clip | E or the export icon (right-click for Fast copy / Precise) |
| Settings | Ctrl+Comma or the sliders icon |

## Trim a clip

1. Seek to the first frame and press **I**. Seek to the end and press **O**. The gold-leaf segment is the selected interval. Right-click the scissors icon or handles for **Reset trim** to restore the whole video.
2. Right-click the export icon (or video) to switch between **Fast copy** and **Precise**. **Fast copy** performs a quick lossless stream copy (which can include footage before the In point or extra frames at the end). Use **Precise** when the boundaries matter; it re-encodes to H.264 and AAC in MP4 and is intended for SDR material.
3. Click the export icon (or press **E**) and choose a new filename. Existing files are protected. You can keep watching while it exports. Closing Vane during export waits for the job to finish.

Exports use source time, regardless of viewing speed or mute. They include the first video stream and audio tracks when present. Subtitles, chapters, and attachments are omitted. Some codecs cannot be copied into every container.

Export needs **ffmpeg.exe** beside Vane or on PATH. Use a static FFmpeg build with libx264 and AAC for Precise mode. Playback works without the FFmpeg executable.

## Build from source

Use Windows 10 or 11, stable Rust 1.85 or newer, a matching Windows linker, and PowerShell. For MSVC, install the C++ build tools and Windows SDK. For the Rust gnullvm targets, put LLVM-MinGW on PATH. Run in a developer shell with rc.exe or windres available for the icon. The packaging script uses curl.exe and 7-Zip or Windows tar to unpack the checksum-verified libmpv archive.

```powershell
.\scripts\Build.ps1
.\scripts\Build.ps1 -WithFFmpeg
```

The first command writes a folder and ZIP under **dist** for the Rust host architecture. The second also copies your installed ffmpeg.exe. Use **-Arch x86_64** or **-Arch aarch64** with the corresponding Rust target and linker for a cross-build. For a plain cargo build, copy the matching libmpv-2.dll next to the executable before opening media.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --test clips -- --ignored --nocapture
.\scripts\Test-Player.ps1 -Player .\dist\Vane-aarch64\vane.exe
```

The clip test generates and decodes MP4, MKV, and MOV fixtures using FFmpeg and ffprobe. The PowerShell check opens the actual player for playback, resizing, and keyboard tests. Substitute the x86_64 folder for an x64 build. Set the optional VANE_MPV_LOG environment variable to a new log file path for decoding diagnostics. Logs may include media paths.

## Components

Vane uses [windows-sys](https://github.com/microsoft/windows-rs) and the Win32 API. Playback uses [mpv](https://github.com/mpv-player/mpv) through the [shinchiro Windows builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210). Clip export uses [FFmpeg](https://ffmpeg.org/). Third-party binaries are excluded from the source tree. The packaged files are for local use. Review component licenses and source distribution requirements before redistribution.
