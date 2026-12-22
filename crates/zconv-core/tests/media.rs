use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
use zconv_core::{
    batch::{BatchJob, TaskStatus, convert_batch},
    control::ConversionControl,
    conversion::{convert_to_format, convert_with_options},
    encoding::EncodingOptions,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("zconv-media-{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn generate(&self, name: &str, args: &[&str]) -> PathBuf {
        let path = self.0.join(name);
        let output = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin"])
            .args(args)
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn probe(path: &Path) -> String {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height,r_frame_rate,display_aspect_ratio",
            "-of",
            "default=nw=1",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

fn frame_timestamps(path: &Path) -> Vec<f64> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_frames",
            "-show_entries",
            "frame=best_effort_timestamp_time",
            "-of",
            "default=nw=1",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("best_effort_timestamp_time="))
        .map(|timestamp| timestamp.parse().unwrap())
        .collect()
}

#[test]
fn automatic_fps_preserves_variable_frame_intervals() {
    let fixture = Fixture::new();
    let input = fixture.generate(
        "variable.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=128x72:rate=30:duration=1",
            "-vf",
            "settb=1/1000,setpts=N*37+4*mod(N\\,3)",
            "-enc_time_base",
            "1/1000",
            "-fps_mode",
            "vfr",
            "-c:v",
            "libx264",
        ],
    );
    let expected = frame_timestamps(&input);
    assert_eq!(expected.len(), 30);
    for format in ["mp4", "mkv", "webm", "mov"] {
        let output = convert_to_format(&input, format, |_| {}).unwrap();
        let actual = frame_timestamps(&output);
        assert_eq!(actual.len(), expected.len(), "{format}");
        for (actual, expected) in actual.iter().zip(&expected) {
            assert!(
                (actual - expected).abs() <= 0.001,
                "{format}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn batch_progress_is_indeterminate_while_duration_is_unknown() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let fixture = Fixture::new();
    let input = fixture.generate(
        "raw.h264",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=10:duration=0.2",
            "-c:v",
            "libx264",
        ],
    );
    assert!(zconv_core::conversion::duration(&input).is_none());
    let saw_running = AtomicBool::new(false);
    let saw_complete = AtomicBool::new(false);
    let result = convert_batch(
        &[BatchJob {
            path: input,
            format: "mp4".into(),
            options: None,
        }],
        &Default::default(),
        &Default::default(),
        1,
        &Default::default(),
        |event| match event.tasks[0].status {
            TaskStatus::Running => {
                assert_eq!(event.file_progress, None);
                assert_eq!(event.overall_progress, None);
                assert_eq!(event.eta_seconds, None);
                saw_running.store(true, Ordering::Relaxed);
            }
            TaskStatus::Completed => {
                assert_eq!(event.overall_progress, Some(1.0));
                saw_complete.store(true, Ordering::Relaxed);
            }
            _ => {}
        },
    )
    .unwrap();
    assert!(result.error.is_none(), "{result:?}");
    assert!(saw_running.into_inner() && saw_complete.into_inner());
}

#[test]
fn h264_accepts_odd_sized_subsampled_video_without_cropping() {
    let fixture = Fixture::new();
    let input = fixture.generate(
        "odd.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=65x49:rate=10:duration=0.2",
            "-vf",
            "format=yuv420p",
            "-c:v",
            "ffv1",
        ],
    );
    let original = fs::read(&input).unwrap();
    for format in ["mp4", "mkv", "mov"] {
        let output = convert_to_format(&input, format, |_| {}).unwrap();
        let metadata = probe(&output);
        for expected in ["codec_name=h264", "width=66", "height=50"] {
            assert!(metadata.lines().any(|line| line == expected), "{metadata}");
        }
        let options = EncodingOptions {
            max_height: Some(32),
            ..Default::default()
        };
        let resized = convert_with_options(
            &input,
            format,
            &ConversionControl::default(),
            &options,
            |_| {},
        )
        .unwrap();
        assert!(probe(&resized).lines().any(|line| line == "height=32"));
    }
    assert_eq!(fs::read(input).unwrap(), original);
}

#[test]
fn attached_cover_art_does_not_break_conversion_to_video_containers() {
    let fixture = Fixture::new();
    let input = fixture.generate(
        "cover.mp3",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=duration=0.2",
            "-f",
            "lavfi",
            "-i",
            "color=size=64x64:duration=0.2",
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-frames:v",
            "1",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "mjpeg",
            "-disposition:v",
            "attached_pic",
        ],
    );
    assert!(probe(&input).contains("codec_name=mjpeg"));
    for format in ["mp4", "mkv", "webm", "mov", "avi"] {
        let output = convert_to_format(&input, format, |_| {}).unwrap();
        let metadata = probe(&output);
        assert!(metadata.contains("codec_name="));
        assert!(
            !metadata.contains("width="),
            "Cover must not become video: {metadata}"
        );
    }
}

#[test]
fn extracting_audio_from_a_silent_video_reports_failure_and_removes_output() {
    let fixture = Fixture::new();
    let input = fixture.generate(
        "silent.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=10:duration=0.2",
            "-c:v",
            "mpeg4",
        ],
    );
    let error = convert_to_format(&input, "flac", |_| {}).unwrap_err();
    assert_eq!(error.to_string(), "The source has no audio track.");
    assert!(!fixture.0.join("silent_converted.flac").exists());
    assert!(input.is_file());
}

#[test]
fn resolution_profiles_fit_landscape_portrait_and_wide_video_without_upscaling() {
    let fixture = Fixture::new();
    for (name, source, width, height) in [
        ("landscape.mkv", "1920x1080", 1280, 720),
        ("portrait.mkv", "1080x1920", 720, 1280),
        ("wide.mkv", "3840x720", 1280, 240),
        ("small.mkv", "640x360", 640, 360),
        ("classic.mkv", "1600x1200", 960, 720),
    ] {
        let source_filter = format!("testsrc2=size={source}:rate=30:duration=0.1");
        let input = fixture.generate(name, &["-f", "lavfi", "-i", &source_filter, "-c:v", "ffv1"]);
        let options = EncodingOptions {
            max_width: Some(1280),
            max_height: Some(720),
            frame_rate: Some(24),
            threads: Some(1),
            ..Default::default()
        };
        let output =
            convert_with_options(&input, "mp4", &Default::default(), &options, |_| {}).unwrap();
        let metadata = probe(&output);
        for expected in [
            format!("width={width}"),
            format!("height={height}"),
            "r_frame_rate=24/1".to_owned(),
        ] {
            assert!(
                metadata.lines().any(|line| line == expected),
                "{name}: {metadata}"
            );
        }
        let original_options = EncodingOptions {
            threads: Some(1),
            ..Default::default()
        };
        let original = convert_with_options(
            &input,
            "mp4",
            &Default::default(),
            &original_options,
            |_| {},
        )
        .unwrap();
        let metadata = probe(&original);
        let (original_width, original_height) = source.split_once('x').unwrap();
        for expected in [
            format!("width={original_width}"),
            format!("height={original_height}"),
        ] {
            assert!(
                metadata.lines().any(|line| line == expected),
                "{name}: {metadata}"
            );
        }
        assert_eq!(
            frame_timestamps(&original),
            frame_timestamps(&input),
            "{name}"
        );
    }
}
