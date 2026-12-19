//! Clip export is a separate, short-lived process. Call run() on a worker.
use crate::timeline::Timeline;
use std::{
    env, fs, io,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows_sys::Win32::Storage::FileSystem::MoveFileW;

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
        .args(["-v", "error", "-nostdin", "-n", "-ss"])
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

pub fn run(input: &Path, time: Timeline, mode: Mode, dest: &Path) -> Result<(), String> {
    if time.end() - time.start() < 0.001 {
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
    let program = ffmpeg()?;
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
        let output = command(&program, input, time, mode, &temp)
            .output()
            .map_err(|e| format!("Could not start FFmpeg. {e}"))?;
        if !output.status.success() || !fs::metadata(&temp).is_ok_and(|m| m.len() > 0) {
            let hint = if mode == Mode::Fast {
                " Try Precise mode."
            } else {
                ""
            };
            let error = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "Export failed.{hint}\n{}",
                error.trim().chars().take(450).collect::<String>()
            ));
        }
        publish(&temp, dest).map_err(|e| format!("Could not save the clip. {e}"))
    })();
    // Only remove the file and directory owned by this job.
    let _ = fs::remove_file(temp);
    let _ = fs::remove_dir(scratch);
    result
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
