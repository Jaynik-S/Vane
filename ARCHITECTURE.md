# Vane

Vane is a local Windows video player with one clip selection. The first target is native Windows ARM64. The same sources target x64.

## Design

- Use Rust, the standard library, and Microsoft's windows-sys bindings. Keep the normal resizable window, system dialogs, and per-monitor DPI. Draw only the controls and empty state with Windows GDI and GDI+. No web runtime, separate UI process, or continuous render loop.
- Load libmpv from the application directory on first open. A child window lets Direct3D 11 present frames without passing pixels through Rust. Ask for hardware decoding with software fallback. Use asynchronous commands and wake the Win32 message pump on playback events. Keep blocking decoder shutdown off the window thread.
- Isolate timeline arithmetic and input rules from Windows handles. Represent positions in source time, independent of playback speed. Keep trim endpoints ordered and inside the source.
- Start FFmpeg on a worker only for export. Offer fast packet copying in the source container and a precise H.264/AAC MP4 encode for cuts between keyframes. Publish finished clips without overwriting files. The player stays usable during export.
- Keep media binaries out of Git. Pin and check the architecture-specific playback runtime at packaging time. Support a local FFmpeg next to the EXE or use an installed copy.

## Checks

Test timing, selection, and command construction in Rust. Exercise the release binary on generated MP4, MKV, and MOV files, including seeking, rate changes, marking, and export. Inspect decoded output and measure idle and playback costs separately.
