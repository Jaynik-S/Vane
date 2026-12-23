//! Clip export is a separate, short-lived process. Call run() on a worker.
use crate::timeline::Timeline;
use std::{
    env, fs,
    io::{self, BufRead, Read},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::MoveFileW;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Fast,
    Precise,
}

impl Mode {
    pub fn extension(self, input: &Path) -> String {
        if self == Self::Precise {
            return "mp4".into();
        }
        let ext = input
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        match ext.as_str() {
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "ts" | "m4v" | "wmv" => ext,
            _ => "mkv".into(),
        }
    }
}

pub fn suggested_name(input: &Path, mode: Mode, dir: Option<&Path>) -> String {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let ext = mode.extension(input);
    let base = format!("{stem} - clip.{ext}");
    let Some(dir) = dir.filter(|d| d.is_dir()) else {
        return base;
    };
    if !dir.join(&base).exists() {
        return base;
    }
    let mut n = 2u32;
    loop {
        let candidate = format!("{stem} - clip {n}.{ext}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
        n += 1;
    }
}

fn ffmpeg() -> Result<PathBuf, String> {
    let local = env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("ffmpeg.exe");
    if local.is_file() {
        return Ok(local);
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join("ffmpeg.exe"))
        .find(|p| p.is_file())
        .ok_or_else(|| "Install FFmpeg or put ffmpeg.exe next to vane.exe to export clips.".into())
}

fn command(program: &Path, input: &Path, time: Timeline, mode: Mode, temp: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(0x08000000) // CREATE_NO_WINDOW
        .args([
            "-v",
            "error",
            "-nostdin",
            "-n",
            "-progress",
            "pipe:1",
            "-ss",
        ])
        .arg(format!("{:.6}", time.start()))
        .arg("-i")
        .arg(input)
        .arg("-t")
        .arg(format!("{:.6}", time.end() - time.start()))
        .args(["-map", "0:V:0", "-map", "0:a?", "-map_chapters", "-1"]);
    match mode {
        Mode::Fast => cmd.args(["-c", "copy"]),
        Mode::Precise => cmd.args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ]),
    };
    cmd.arg(temp);
    cmd
}

// MoveFileW fails if a file appeared after the Save dialog. std::fs::rename replaces it.
fn publish(temp: &Path, destination: &Path) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(temp).as_ptr(), wide(destination).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn parse_progress_line(line: &str, total_secs: f64) -> Option<u8> {
    if !total_secs.is_finite() || total_secs <= 0.0 {
        return None;
    }
    let line = line.trim();
    if line == "progress=end" {
        return Some(100);
    }
    if let Some(raw) = line.strip_prefix("out_time_us=") {
        let us: i64 = raw.parse().ok()?;
        if us < 0 {
            return Some(0);
        }
        let pct = ((us as f64) / (total_secs * 1_000_000.0) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;
        return Some(pct);
    }
    None
}

pub fn run_with_progress<F>(
    input: &Path,
    time: Timeline,
    mode: Mode,
    dest: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<Outcome, String>
where
    F: FnMut(u8) + Send,
{
    let total_secs = time.end() - time.start();
    if total_secs < 0.001 {
        return Err("Select a longer clip.".into());
    }
    if dest.exists() {
        return Err("Choose a new filename. Existing files are protected.".into());
    }
    if !dest
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(mode.extension(input)))
    {
        return Err(format!(
            "Use the .{} extension for this export.",
            mode.extension(input)
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    let program = ffmpeg()?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(Outcome::Cancelled);
    }
    let scratch = dest.with_file_name(format!(
        ".vane-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&scratch).map_err(|e| format!("Cannot write to the selected folder. {e}"))?;
    let temp = scratch.join(format!("clip.{}", mode.extension(input)));
    let result = (|| {
        let mut child = command(&program, input, time, mode, &temp)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start FFmpeg. {e}"))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (status_res, cancelled, stderr) = std::thread::scope(|s| {
            let stderr_handle = s.spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut err) = stderr {
                    let _ = err.read_to_end(&mut buf);
                }
                String::from_utf8_lossy(&buf).into_owned()
            });
            s.spawn(move || {
                let Some(out) = stdout else {
                    return;
                };
                let mut last = None;
                for line in io::BufReader::new(out).lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some(pct) = parse_progress_line(&line, total_secs) {
                        if last != Some(pct) && !cancel.load(Ordering::Relaxed) {
                            last = Some(pct);
                            on_progress(pct);
                        }
                    }
                }
            });
            let (status_res, cancelled) = loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    break (child.wait(), true);
                }
                match child.try_wait() {
                    Ok(Some(status)) => break (Ok(status), false),
                    Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                    Err(e) => break (Err(e), false),
                }
            };
            let stderr = stderr_handle.join().unwrap_or_default();
            (status_res, cancelled, stderr)
        });
        if cancelled || cancel.load(Ordering::Relaxed) {
            return Ok(Outcome::Cancelled);
        }
        let status = status_res.map_err(|e| format!("Could not wait for FFmpeg. {e}"))?;
        if !status.success() || !fs::metadata(&temp).is_ok_and(|m| m.len() > 0) {
            let hint = if mode == Mode::Fast {
                " Try Precise mode."
            } else {
                ""
            };
            return Err(format!(
                "Export failed.{hint}\n{}",
                stderr.trim().chars().take(450).collect::<String>()
            ));
        }
        publish(&temp, dest)
            .map(|()| Outcome::Saved)
            .map_err(|e| format!("Could not save the clip. {e}"))
    })();
    // Only remove the file and directory owned by this job.
    let _ = fs::remove_file(temp);
    let _ = fs::remove_dir(scratch);
    result
}

pub fn run(input: &Path, time: Timeline, mode: Mode, dest: &Path) -> Result<(), String> {
    let cancel = AtomicBool::new(false);
    match run_with_progress(input, time, mode, dest, &cancel, |_| {})? {
        Outcome::Saved => Ok(()),
        Outcome::Cancelled => Err("Export cancelled.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Edge;

    #[test]
    fn export_uses_source_seconds_and_optional_audio() {
        let mut t = Timeline::default();
        t.set_duration(12.0);
        t.mark(Edge::In, 1.125);
        t.mark(Edge::Out, 5.625);
        let input = Path::new("a b.MOV");
        assert_eq!(Mode::Fast.extension(input), "mov");
        assert_eq!(Mode::Precise.extension(input), "mp4");
        for mode in [Mode::Fast, Mode::Precise] {
            let cmd = command(Path::new("ffmpeg"), input, t, mode, Path::new("out"));
            let args = cmd
                .get_args()
                .map(|s| s.to_str().unwrap())
                .collect::<Vec<_>>();
            assert!(args.windows(2).any(|w| w == ["-progress", "pipe:1"]));
            assert!(
                args.windows(6)
                    .any(|w| w == ["-ss", "1.125000", "-i", "a b.MOV", "-t", "4.500000"])
            );
            assert!(args.contains(&"0:a?"));
            assert_eq!(args.contains(&"copy"), mode == Mode::Fast);
            assert_eq!(args.contains(&"libx264"), mode == Mode::Precise);
        }
    }

    #[test]
    fn publish_never_replaces_a_competing_file() {
        let dir = env::temp_dir().join(format!("vane-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let src = dir.join("partial");
        let dst = dir.join("final");
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        assert!(publish(&src, &dst).is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"old");
        fs::remove_file(&dst).unwrap();
        publish(&src, &dst).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        fs::remove_file(dst).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn parse_progress_line_handles_ffmpeg_output() {
        assert_eq!(parse_progress_line("out_time_us=0", 10.0), Some(0));
        assert_eq!(parse_progress_line("out_time_us=2500000", 5.0), Some(50));
        assert_eq!(
            parse_progress_line("  out_time_us=5000000\r\n", 5.0),
            Some(100)
        );
        assert_eq!(parse_progress_line("out_time_us=9000000", 5.0), Some(100));
        assert_eq!(parse_progress_line("out_time_us=-1234", 5.0), Some(0));
        assert_eq!(parse_progress_line("out_time_us=N/A", 5.0), None);
        assert_eq!(parse_progress_line("progress=end", 5.0), Some(100));
        assert_eq!(parse_progress_line("  progress=end  ", 5.0), Some(100));
        assert_eq!(parse_progress_line("progress=continue", 5.0), None);
        assert_eq!(parse_progress_line("frame=42", 5.0), None);
        assert_eq!(parse_progress_line("", 5.0), None);

        for bad in [0.0, -2.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(parse_progress_line("out_time_us=1000000", bad), None);
            assert_eq!(parse_progress_line("progress=end", bad), None);
        }
    }

    #[test]
    fn pre_cancelled_export_returns_cancelled_without_creating_dest() {
        let mut t = Timeline::default();
        t.set_duration(10.0);
        t.mark(Edge::In, 1.0);
        t.mark(Edge::Out, 5.0);
        let dest = env::temp_dir().join(format!("vane-cancelled-{}.mp4", std::process::id()));
        let _ = fs::remove_file(&dest);
        let cancel = AtomicBool::new(true);
        let mut called = false;
        let outcome = run_with_progress(
            Path::new("input.mp4"),
            t,
            Mode::Precise,
            &dest,
            &cancel,
            |_| called = true,
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Cancelled);
        assert!(!called);
        assert!(!dest.exists());
    }

    #[test]
    fn suggested_name_deduplicates_collisions() {
        let dir = env::temp_dir().join(format!(
            "vane-suggested-name-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let input = Path::new("sample.MOV");

        // No dir / empty dir -> no collision.
        assert_eq!(suggested_name(input, Mode::Fast, None), "sample - clip.mov");
        assert_eq!(
            suggested_name(input, Mode::Fast, Some(&dir)),
            "sample - clip.mov"
        );
        assert_eq!(
            suggested_name(input, Mode::Precise, Some(&dir)),
            "sample - clip.mp4"
        );

        // First collision -> clip 2.
        fs::write(dir.join("sample - clip.mov"), b"").unwrap();
        assert_eq!(
            suggested_name(input, Mode::Fast, Some(&dir)),
            "sample - clip 2.mov"
        );

        // Multiple collisions -> clip 3.
        fs::write(dir.join("sample - clip 2.mov"), b"").unwrap();
        assert_eq!(
            suggested_name(input, Mode::Fast, Some(&dir)),
            "sample - clip 3.mov"
        );

        // Gap filling: clip + clip 3 -> clip 2.
        fs::write(dir.join("sample - clip 3.mov"), b"").unwrap();
        fs::remove_file(dir.join("sample - clip 2.mov")).unwrap();
        assert_eq!(
            suggested_name(input, Mode::Fast, Some(&dir)),
            "sample - clip 2.mov"
        );

        let _ = fs::remove_file(dir.join("sample - clip.mov"));
        let _ = fs::remove_file(dir.join("sample - clip 3.mov"));
        let _ = fs::remove_dir(&dir);
    }
}
