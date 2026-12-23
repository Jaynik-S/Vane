# Vane

Play local videos on Windows, mark the part you want to keep, and save it as a separate clip.

**[Download for x64 (Intel or AMD)](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-x86_64.zip)** · **[Download for ARM64 (Snapdragon)](https://github.com/Jaynik-S/Vane/releases/latest/download/Vane-aarch64.zip)**

On Windows 10 or 11, choose **Extract All** and keep the folder somewhere permanent. Open `vane.exe` and drag a video onto the window, or press **Ctrl+O**. Keep `libmpv-2.dll` beside the player. Playback works without FFmpeg.

![Vane playing a fractal video with a 15-second selection between the two gold trim handles](assets/player.png)

## Open videos from File Explorer

1. Double-click `Register-Vane.cmd` in the extracted folder. This adds Vane to **Open with** for your Windows account and leaves your defaults alone.
2. Right-click an MP4 and choose **Open with → Choose another app → Vane**. Select **Always** to make Vane the default for MP4 files. On Windows 10, check **Always use this app** before choosing **OK**.
3. For other formats, open **Settings → Apps → Default apps** and choose Vane for each extension you want, such as `.mkv` or `.mov`. [Microsoft’s guide to default apps](https://support.microsoft.com/en-us/windows/apps/change-default-apps-in-windows) covers both Windows versions.

If Vane is missing from the list, use **Choose an app on your PC** or **Look for another app on this PC** and browse to `vane.exe`. This also works if you prefer to skip registration.

If you move the folder, run `Register-Vane.cmd` again from its new location. To remove Vane, switch any defaults to another player, run `Unregister-Vane.cmd`, then delete the folder. Preferences stay in `%APPDATA%\Vane\settings.ini`.

## Save a clip

For export, put [FFmpeg](https://ffmpeg.org/download.html#build-windows) (`ffmpeg.exe`) beside `vane.exe` or add it to your PATH. The release ZIPs omit FFmpeg.

1. Press **I** at the start and **O** at the end. Drag either handle to fine-tune the cut. The time above the bar shows the selected range and duration.
2. Press **L** to loop the selection. Use **[** and **]** to jump to its edges.
3. Right-click the export arrow to choose **Fast** or **Precise**. Fast copies streams in the original container and may start at an earlier keyframe. Precise re-encodes to H.264/AAC MP4 for cuts between keyframes.
4. Press **E** and choose a new file. Vane shows progress while you watch. To stop, right-click the export arrow and choose **Cancel export**.

## Playback shortcuts

| Action | Default |
| --- | --- |
| Play or pause | Space |
| Seek back or forward | ← / → |
| Step one frame | Comma / period |
| Change speed, toggle quick speed, reset to 1× | S / D, G, 0 |
| Adjust volume, mute | Mouse wheel or ↑ / ↓, M |
| Toggle fullscreen | F or F11 |
| Show or hide trim handles | T |
| Open settings and customize shortcuts | Ctrl+, |

## Build on Windows

Install Rust 1.85 or newer with a Windows linker and resource compiler. The build script downloads a [pinned libmpv build](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210), verifies its SHA-256 hash, and extracts it with 7-Zip or Windows tar.

```powershell
.\scripts\Build.ps1
cargo test --locked
```

Find the native player and ZIP under `dist\`. To target another architecture, install its Rust target and matching toolchain, then pass `-Arch aarch64` or `-Arch x86_64`. Use `-WithFFmpeg` to include an installed standalone FFmpeg executable.

See [Architecture](ARCHITECTURE.md) for the Win32 playback and export design. Vane uses [windows-sys](https://github.com/microsoft/windows-rs), [mpv](https://github.com/mpv-player/mpv) and optionally [FFmpeg](https://ffmpeg.org/). These projects have their own licenses. This repository has no separate Vane license file.
