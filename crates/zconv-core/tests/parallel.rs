use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use zconv_core::{
    batch::{self, BatchJob, TaskStatus},
    control::ConversionControl,
    encoding::EncodingOptions,
    hardware::{HardwareAcceleration, detect_hardware},
    output::OutputOptions,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("zconv-parallel-{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn video(&self) -> PathBuf {
        let path = self.0.join("source.mkv");
        let output = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=30:duration=1",
                "-c:v",
                "ffv1",
            ])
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
fn job(path: PathBuf) -> BatchJob {
    BatchJob {
        path,
        format: "mp4".to_owned(),
        options: None,
    }
}

#[test]
fn selected_destinations_preserve_existing_files_and_use_the_requested_names() {
    use zconv_core::output::{OutputDestination, OutputOptions};
    let fixture = Fixture::new();
    let input = fixture.video();
    let folder = fixture.0.join("my output folder");
    fs::create_dir(&folder).unwrap();
    let default_name = folder.join("source_converted.mp4");
    fs::write(&default_name, "existing file").unwrap();
    let folder_options = OutputOptions {
        destination: OutputDestination::Directory {
            path: folder.clone(),
        },
        ..Default::default()
    };
    let files = [job(input.clone()), job(input.clone())];
    let convert = |files: &[BatchJob], options: &OutputOptions| {
        batch::convert_batch(
            files,
            &Default::default(),
            options,
            2,
            &Default::default(),
            |_| {},
        )
    };
    let result = convert(&files, &folder_options).unwrap();
    assert!(result.error.is_none());
    assert_eq!(result.outputs.len(), 2);
    assert!(folder.join("source_converted_1.mp4").is_file());
    assert!(folder.join("source_converted_2.mp4").is_file());
    assert_eq!(fs::read_to_string(&default_name).unwrap(), "existing file");
    assert!(!fixture.0.join("source_converted.mp4").exists());

    let exact = folder.join("мой результат.MP4");
    let file_options = OutputOptions {
        destination: OutputDestination::File {
            path: exact.clone(),
        },
        ..Default::default()
    };
    assert!(convert(&files, &file_options).is_err());
    assert!(!exact.exists());
    let result = convert(&files[..1], &file_options).unwrap();
    assert!(result.error.is_none());
    assert_eq!(result.outputs, vec![exact.canonicalize().unwrap()]);
    let saved = fs::read(&exact).unwrap();
    assert_eq!(
        convert(&files[..1], &file_options).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&exact).unwrap(), saved);
}

#[test]
fn workers_are_bounded_and_results_do_not_overwrite_each_other() {
    let fixture = Fixture::new();
    let input = fixture.video();
    let original = fs::read(&input).unwrap();
    let jobs = vec![job(input.clone()); 4];
    let peak = AtomicUsize::new(0);
    let fractions = Mutex::new(Vec::new());
    let result = batch::convert_batch(
        &jobs,
        &Default::default(),
        &Default::default(),
        2,
        &Default::default(),
        |event| {
            let active = event
                .tasks
                .iter()
                .filter(|task| matches!(task.status, TaskStatus::Preparing | TaskStatus::Running))
                .count();
            peak.fetch_max(active, Ordering::Relaxed);
            fractions.lock().unwrap().push(event.overall_progress);
        },
    )
    .unwrap();
    assert_eq!(peak.load(Ordering::Relaxed), 2);
    assert_eq!(result.outputs.len(), 4);
    assert!(!result.stopped);
    assert!(result.error.is_none());
    let mut paths = result.outputs.clone();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 4);
    assert!(
        result
            .tasks
            .iter()
            .all(|task| task.status == TaskStatus::Completed)
    );
    for path in &result.outputs {
        assert!(fs::metadata(path).unwrap().len() > 0);
    }
    assert_eq!(fs::read(input).unwrap(), original);
    let fractions = fractions.lock().unwrap();
    assert_eq!(fractions.first(), Some(&None));
    assert_eq!(fractions.last(), Some(&Some(1.0)));
    // A worker preparing its next file must not reset a known overall percentage.
    assert!(fractions.windows(2).all(|pair| pair[1] >= pair[0]));
}

#[test]
fn one_failed_job_does_not_cancel_other_files() {
    let fixture = Fixture::new();
    let input = fixture.video();
    let invalid = fixture.0.join("broken.mp4");
    fs::write(&invalid, "not media").unwrap();
    let result = batch::convert_batch(
        &[job(input.clone()), job(invalid), job(input)],
        &Default::default(),
        &Default::default(),
        2,
        &Default::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(result.outputs.len(), 2);
    assert!(result.error.unwrap().contains("broken.mp4"));
    assert_eq!(result.tasks[0].status, TaskStatus::Completed);
    assert_eq!(result.tasks[1].status, TaskStatus::Failed);
    assert_eq!(result.tasks[2].status, TaskStatus::Completed);
    assert!(!fixture.0.join("broken_converted.mp4").exists());
}

#[test]
fn stopping_parallel_jobs_removes_all_unfinished_outputs() {
    let fixture = Fixture::new();
    let input = fixture.video();
    let control = ConversionControl::default();
    let result = batch::convert_batch(
        &vec![job(input.clone()); 4],
        &Default::default(),
        &Default::default(),
        2,
        &control,
        |event| {
            if event
                .tasks
                .iter()
                .filter(|task| task.status == TaskStatus::Running)
                .count()
                == 2
            {
                control.stop();
            }
        },
    )
    .unwrap();
    assert!(result.stopped);
    assert!(result.error.is_none());
    assert!(
        result
            .tasks
            .iter()
            .all(|task| matches!(task.status, TaskStatus::Completed | TaskStatus::Stopped))
    );
    let paths: Vec<_> = fs::read_dir(&fixture.0)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(paths.len(), 1 + result.outputs.len());
    assert!(input.is_file());
}

#[test]
fn invalid_worker_count_is_rejected_before_creating_output() {
    let fixture = Fixture::new();
    let input = fixture.video();
    for workers in [0, 9, usize::MAX] {
        assert!(
            batch::convert_batch(
                &[job(input.clone())],
                &Default::default(),
                &OutputOptions::default(),
                workers,
                &Default::default(),
                |_| {}
            )
            .is_err()
        );
    }
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
}

#[test]
fn auto_hardware_produces_valid_video_and_unavailable_explicit_devices_fail_cleanly() {
    let fixture = Fixture::new();
    let input = fixture.video();
    let control = ConversionControl::default();
    let devices = detect_hardware(&control, false).unwrap();
    for device in &devices {
        println!("{}: {}", device.name, device.available);
    }
    let options = EncodingOptions {
        hardware: HardwareAcceleration::Auto,
        threads: Some(1),
        ..Default::default()
    };
    let result = batch::convert_batch(
        &[job(input.clone())],
        &options,
        &Default::default(),
        1,
        &control,
        |_| {},
    )
    .unwrap();
    assert!(result.error.is_none(), "{:?}", result.error);
    assert_eq!(result.outputs.len(), 1);
    let check = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(&result.outputs[0])
        .output()
        .unwrap();
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("h264"));
    if let Some(device) = devices.iter().find(|device| !device.available) {
        let explicit = EncodingOptions {
            hardware: device.id,
            ..Default::default()
        };
        let result = batch::convert_batch(
            &[job(input)],
            &explicit,
            &Default::default(),
            1,
            &control,
            |_| {},
        )
        .unwrap();
        assert!(result.outputs.is_empty());
        assert!(result.error.unwrap().contains("unavailable"));
        assert!(!fixture.0.join("source_converted_1.mp4").exists());
    }
}

#[cfg(unix)]
#[test]
fn auto_hardware_retries_on_cpu_when_a_gpu_session_fails() {
    const CHILD: &str = "ZCONV_TEST_GPU_RETRY_CHILD";
    if let Some(directory) = std::env::var_os(CHILD) {
        let directory = PathBuf::from(directory);
        let input = directory.join("source.mkv");
        let auto = EncodingOptions {
            hardware: HardwareAcceleration::Auto,
            threads: Some(1),
            ..Default::default()
        };
        let result = batch::convert_batch(
            &[job(input.clone())],
            &auto,
            &Default::default(),
            1,
            &Default::default(),
            |_| {},
        )
        .unwrap();
        assert_eq!(result.outputs.len(), 1, "{:?}", result.error);
        assert!(result.error.is_none());
        let trace = fs::read_to_string(directory.join("attempts")).unwrap();
        assert_eq!(trace, "gpu\ncpu\n");
        assert!(result.tasks[0].hardware_encoder.is_none());
        let explicit = EncodingOptions {
            hardware: HardwareAcceleration::Nvidia,
            ..auto
        };
        let result = batch::convert_batch(
            &[job(input)],
            &explicit,
            &Default::default(),
            1,
            &Default::default(),
            |_| {},
        )
        .unwrap();
        assert!(result.outputs.is_empty());
        assert!(
            result
                .error
                .unwrap()
                .contains("Simulated GPU session failure")
        );
        assert!(!directory.join("source_converted_1.mp4").exists());
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let fixture = Fixture::new();
    fixture.video();
    let real_ffmpeg = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|path| path.join("ffmpeg"))
        .find(|path| path.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let bin = fixture.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let wrapper = bin.join("ffmpeg");
    fs::write(&wrapper, br##"#!/bin/sh
for argument in "$@"; do
  case "$argument" in
    -encoders) printf ' V..... h264_nvenc Simulated GPU\n'; exit 0 ;;
    color=*) exit 0 ;;
    h264_nvenc) printf 'gpu\n' >> "$ZCONV_GPU_ATTEMPTS"; printf 'Simulated GPU session failure\n' >&2; exit 1 ;;
  esac
done
printf 'cpu\n' >> "$ZCONV_GPU_ATTEMPTS"
exec "$ZCONV_REAL_FFMPEG" "$@"
"##).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "auto_hardware_retries_on_cpu_when_a_gpu_session_fails",
            "--nocapture",
        ])
        .env(CHILD, &fixture.0)
        .env("ZCONV_REAL_FFMPEG", real_ffmpeg)
        .env("ZCONV_GPU_ATTEMPTS", fixture.0.join("attempts"))
        .env("PATH", std::env::join_paths(paths).unwrap())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
