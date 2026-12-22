use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("zconv-cli-{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_zconv-cli"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cli_transcodes_video_and_audio_and_handles_failures() {
    let fixture = Fixture::new();
    let input = fixture.0.join("-видео с пробелами.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=64x48:rate=10:duration=0.2",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=0.2",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ])
            .arg(&input)
            .status()
            .unwrap()
            .success()
    );
    let original = fs::read(&input).unwrap();
    let output = fixture.run(&["--", "-видео с пробелами.mp4", "-результат.WEBM"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("not found"));
    let progress = String::from_utf8_lossy(&output.stderr);
    assert!(progress.starts_with("Total files: 1\n"));
    assert!(progress.contains("└─ |"));
    assert!(progress.contains("100%|> ✓"));
    assert!(!progress.contains("-> 1/1"));
    assert!(!progress.contains('\x1b'));
    let metadata = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(fixture.0.join("-результат.WEBM"))
        .output()
        .unwrap();
    assert!(metadata.status.success());
    let metadata = String::from_utf8_lossy(&metadata.stdout);
    assert!(metadata.lines().any(|line| line == "vp9"), "{metadata}");
    assert!(metadata.lines().any(|line| line == "opus"), "{metadata}");

    let output = fixture.run(&[
        "-i",
        "./-видео с пробелами.mp4",
        "./-видео с пробелами.mp4",
        "-o",
        "audio.mp3",
        "audio.wav",
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let progress = String::from_utf8_lossy(&output.stderr);
    assert!(progress.starts_with("Total files: 2\n"));
    assert_eq!(
        progress
            .lines()
            .filter(|line| line.starts_with("└─"))
            .count(),
        2
    );
    assert!(progress.lines().last().unwrap().starts_with("-> 2/2 |"));
    for name in ["audio.mp3", "audio.wav"] {
        assert!(fs::metadata(fixture.0.join(name)).unwrap().len() > 0);
    }

    for format in ["mp4", "mkv", "mov", "avi", "flac", "ogg", "aac"] {
        let name = format!("output.{format}");
        let output = fixture.run(&["./-видео с пробелами.mp4", &name]);
        assert!(
            output.status.success(),
            "{format}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let metadata = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name",
                "-of",
                "csv=p=0",
            ])
            .arg(fixture.0.join(&name))
            .output()
            .unwrap();
        assert!(metadata.status.success(), "{format}");
        assert!(!metadata.stdout.is_empty(), "{format}");
    }

    let saved_audio = fs::read(fixture.0.join("audio.mp3")).unwrap();
    let output = fixture.run(&["./-видео с пробелами.mp4", "audio.mp3"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read(fixture.0.join("audio.mp3")).unwrap(), saved_audio);
    let output = fixture.run(&["--", "-видео с пробелами.mp4", "-видео с пробелами.mp4"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(fs::read(&input).unwrap(), original);

    fs::write(fixture.0.join("broken.mp4"), "not media").unwrap();
    let output = fixture.run(&["broken.mp4", "failed.webm"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
    assert!(!fixture.0.join("failed.webm").exists());

    let output = fixture.run(&[
        "-i",
        "./-видео с пробелами.mp4",
        "broken.mp4",
        "./-видео с пробелами.mp4",
        "-o",
        "first.wav",
        "failed.webm",
        "skipped.wav",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let progress = String::from_utf8_lossy(&output.stderr);
    assert!(progress.contains("%|> ✗"));
    let total = progress.lines().last().unwrap();
    assert!(total.starts_with("-> 1/3 |") && total.ends_with("33%|>"));
    assert!(fixture.0.join("first.wav").exists());
    assert!(!fixture.0.join("skipped.wav").exists());

    let output = fixture.run(&["missing.mp4", "missing.webm"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!fixture.0.join("missing.webm").exists());
    let output = fixture.run(&["./-видео с пробелами.mp4", "unsupported.xyz"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!fixture.0.join("unsupported.xyz").exists());
}

#[test]
fn invalid_arguments_fail_before_creating_output() {
    let fixture = Fixture::new();
    for args in [
        vec!["--unknown"],
        vec!["-i", "one.mp4", "two.mp4", "-o", "out.webm"],
        vec!["one.mp4", "out.webm", "extra.webm"],
    ] {
        let output = fixture.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(!output.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 0);
    assert!(fixture.run(&["--help"]).status.success());
}
