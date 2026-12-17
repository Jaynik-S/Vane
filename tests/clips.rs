use std::{fs, path::Path, process::Command};
use vane::{
    export::{self, Mode},
    timeline::{Edge, Timeline},
};

fn probe(path: &Path, entry: &str) -> String {
    let result = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", entry, "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

fn video_packets(path: &Path) -> Vec<String> {
    let result = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=data_hash",
            "-show_data_hash",
            "sha256",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
#[ignore = "requires FFmpeg with libx264 and ffprobe on PATH"]
fn export_real_clips() {
    let dir = std::env::temp_dir().join(format!("vane clips {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut t = Timeline::default();
    t.set_duration(5.0);
    t.mark(Edge::Out, 3.5);
    for ext in ["mp4", "mkv", "mov"] {
        let input = dir.join(format!("vidéo 1.{ext}"));
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-v",
            "error",
            "-nostdin",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30",
        ]);
        if ext != "mov" {
            cmd.args(["-f", "lavfi", "-i", "anullsrc", "-c:a", "aac"]);
        }
        assert!(
            cmd.args(["-t", "5", "-c:v", "libx264", "-g", "30", "-bf", "0"])
                .arg(&input)
                .status()
                .unwrap()
                .success()
        );
        // The second keyframe is 1s into the video stream. MKV can start
        // earlier due to AAC priming, so use the actual container origin.
        let origin: f64 = probe(&input, "format=start_time").parse().unwrap();
        let video: f64 = probe(&input, "stream=start_time")
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        t.mark(Edge::In, 1.0 + video - origin);
        for mode in [Mode::Fast, Mode::Precise] {
            if mode == Mode::Precise {
                t.mark(Edge::In, 1.3);
            }
            let dest = dir.join(format!("out.{}", mode.extension(&input)));
            export::run(&input, t, mode, &dest).unwrap();
            let duration: f64 = probe(&dest, "format=duration").parse().unwrap();
            let codecs = probe(&dest, "stream=codec_name");
            println!(
                "{ext} {mode:?} {duration:.3}s {}",
                codecs.replace('\n', " ")
            );
            assert!(codecs.contains("h264"));
            assert_eq!(codecs.contains("aac"), ext != "mov");
            assert!((duration - (t.end() - t.start())).abs() < 0.075);
            if mode == Mode::Fast {
                // With no B-frames the keyframe at 1s is packet 30. Verify the
                // compressed data itself, since a re-encode can also be H.264.
                let source = video_packets(&input);
                let clip = video_packets(&dest);
                assert!((74..=75).contains(&clip.len()));
                assert!(clip.iter().all(|p| p.starts_with("SHA256:")));
                assert_eq!(clip, source[30..30 + clip.len()]);
            }
            assert!(
                Command::new("ffmpeg")
                    .args(["-v", "error", "-xerror", "-i"])
                    .arg(&dest)
                    .args(["-f", "null", "-"])
                    .status()
                    .unwrap()
                    .success()
            );
            assert!(export::run(&input, t, mode, &dest).is_err());
            fs::remove_file(dest).unwrap();
        }
        fs::remove_file(input).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}
