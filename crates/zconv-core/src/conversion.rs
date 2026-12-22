use crate::control::{ConversionControl, pause_process};
use crate::encoding::EncodingOptions;
use crate::output::{OUTPUT_EXISTS, OutputDestination, OutputOptions};
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub const OUTPUT_FORMATS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "mp3", "wav", "flac", "ogg", "aac",
];

/// Returns the media duration when ffprobe can determine it.
pub fn duration(input: &Path) -> Option<f64> {
    duration_controlled(input, &ConversionControl::default())
        .ok()
        .flatten()
}

/// Probing is optional, bounded, and cancellable just like the conversion.
pub fn duration_controlled(input: &Path, control: &ConversionControl) -> io::Result<Option<f64>> {
    let input = input.canonicalize()?;
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(input);
    probe_duration(command, control, Duration::from_secs(10))
}

fn probe_duration(
    mut command: Command,
    control: &ConversionControl,
    timeout: Duration,
) -> io::Result<Option<f64>> {
    control.wait_until_running()?;
    let mut child = match command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return Ok(None),
    };
    // Drain concurrently so even an unexpectedly verbose probe cannot block
    // on a full stdout pipe. Keep only the small duration response.
    let stdout = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        let mut stream = BufReader::new(stdout);
        let _ = stream.by_ref().take(4096).read_to_end(&mut output);
        let _ = io::copy(&mut stream, &mut io::sink());
        output
    });
    let started = Instant::now();
    let result = loop {
        if control.is_stopped() {
            break Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Conversion stopped",
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.success()),
            Err(_) => break Ok(false),
            Ok(None) => {}
        }
        if started.elapsed() >= timeout {
            break Ok(false);
        }
        thread::sleep(Duration::from_millis(20));
    };
    let _ = child.kill();
    let _ = child.wait();
    let output = reader.join().unwrap_or_default();
    if !result? {
        return Ok(None);
    }
    Ok(String::from_utf8_lossy(&output)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0))
}

/// Transcodes to a new sibling file. The callback receives encoded media seconds.
/// Existing files and the original input are never overwritten.
pub fn convert_to_format(
    input: &Path,
    format: &str,
    progress: impl FnMut(f64),
) -> io::Result<PathBuf> {
    convert_controlled(input, format, &ConversionControl::default(), progress)
}

pub fn convert_controlled(
    input: &Path,
    format: &str,
    control: &ConversionControl,
    progress: impl FnMut(f64),
) -> io::Result<PathBuf> {
    convert_with_options(
        input,
        format,
        control,
        &EncodingOptions::default(),
        progress,
    )
}

pub fn convert_with_options(
    input: &Path,
    format: &str,
    control: &ConversionControl,
    options: &EncodingOptions,
    progress: impl FnMut(f64),
) -> io::Result<PathBuf> {
    convert_with_output(
        input,
        format,
        control,
        options,
        &OutputOptions::default(),
        progress,
    )
}

pub fn convert_with_output(
    input: &Path,
    format: &str,
    control: &ConversionControl,
    options: &EncodingOptions,
    output_options: &OutputOptions,
    progress: impl FnMut(f64),
) -> io::Result<PathBuf> {
    convert_with_details(input, format, control, options, output_options, progress)
        .map(|(path, _)| path)
}

pub(crate) fn convert_with_details(
    input: &Path,
    format: &str,
    control: &ConversionControl,
    options: &EncodingOptions,
    output_options: &OutputOptions,
    progress: impl FnMut(f64),
) -> io::Result<(PathBuf, Option<&'static str>)> {
    options.validate()?;
    let extra_args = output_options.extra_args()?;
    control.wait_until_running()?;
    if !OUTPUT_FORMATS.contains(&format) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unsupported output format",
        ));
    }
    let input = input.canonicalize()?;
    if !input.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an input file",
        ));
    }
    output_options.destination.validate(format, 1)?;
    let output = if let OutputDestination::File { path } = &output_options.destination {
        reserve_exact_output(path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                io::Error::new(error.kind(), OUTPUT_EXISTS)
            } else {
                error
            }
        })?
    } else {
        let stem = output_options
            .naming
            .stem(input.file_stem().unwrap_or_default())?;
        let directory = output_options.destination.directory(&input)?;
        let mut index = 0;
        loop {
            let mut name = stem.clone();
            if index > 0 {
                name.push(format!("_{index}"));
            }
            name.push(format!(".{format}"));
            let candidate = directory.join(name);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(_) => break candidate,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => index += 1,
                Err(error) => return Err(error),
            }
        }
    };
    let hardware_encoder = run_conversion(
        &input, &output, format, control, options, extra_args, progress,
    )?;
    Ok((output, hardware_encoder))
}

/// Converts to the exact requested path, refusing to overwrite any existing file.
pub(crate) fn convert_to_path(
    input: &Path,
    output: &Path,
    progress: impl FnMut(f64),
) -> io::Result<()> {
    let format = output
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !OUTPUT_FORMATS.contains(&format.as_str()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unsupported output format",
        ));
    }
    let input = input.canonicalize()?;
    if !input.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an input file",
        ));
    }
    let output = reserve_exact_output(output)?;
    run_conversion(
        &input,
        &output,
        &format,
        &ConversionControl::default(),
        &EncodingOptions::default(),
        vec![],
        progress,
    )
    .map(|_| ())
}

fn reserve_exact_output(output: &Path) -> io::Result<PathBuf> {
    let filename = output.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "Expected an output filename")
    })?;
    let parent = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    // Absolute paths also prevent filenames starting with '-' from becoming options.
    let output = parent
        .unwrap_or(Path::new("."))
        .canonicalize()?
        .join(filename);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)?;
    Ok(output)
}

fn run_conversion(
    input: &Path,
    output: &Path,
    format: &str,
    control: &ConversionControl,
    options: &EncodingOptions,
    extra_args: Vec<&str>,
    mut progress: impl FnMut(f64),
) -> io::Result<Option<&'static str>> {
    let mut hardware_encoder = None;
    let result = (|| {
        control.wait_until_running()?;
        let hardware = crate::hardware::resolve(options.hardware, format, control)?;
        hardware_encoder = hardware.as_ref().map(|encoder| encoder.encoder);
        let mut command = Command::new("ffmpeg");
        if let Some(threads) = options.threads {
            command.args([
                "-threads",
                &threads.to_string(),
                "-filter_threads",
                &threads.to_string(),
            ]);
        }
        if let Some(hardware) = &hardware {
            hardware.input_args(&mut command);
        }
        command
            .args([
                "-v",
                "error",
                "-nostdin",
                "-nostats",
                "-progress",
                "pipe:1",
                "-i",
            ])
            .arg(input);
        options.apply(&mut command, format, hardware.as_ref());
        command.args(&extra_args);
        let mut child = command
            .arg("-y")
            .arg(output)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let stderr = child.stderr.take().unwrap();
        let diagnostic = thread::spawn(move || {
            // Keep draining stderr without allowing diagnostics to grow without bound.
            let mut tail = Vec::new();
            for chunk in BufReader::new(stderr).bytes() {
                let Ok(byte) = chunk else {
                    break;
                };
                if tail.len() >= 16384 {
                    tail.drain(..8192);
                }
                tail.push(byte);
            }
            String::from_utf8_lossy(&tail).into_owned()
        });
        let stdout = child.stdout.take().unwrap();
        let (sender, receiver) = mpsc::sync_channel(16);
        let reader = thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let mut video_encoded = false;
        let mut report = |line: &str| {
            if let Some(frame) = line.strip_prefix("frame=") {
                video_encoded |= frame.trim().parse::<u64>().is_ok_and(|count| count > 0);
            }
            if let Some(seconds) = progress_seconds(line) {
                progress(seconds);
            }
        };
        let mut failure = None;
        let mut paused = false;
        let status = loop {
            if control.is_stopped() {
                failure = Some(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Conversion stopped",
                ));
                let _ = child.kill();
                // Resume a suspended Windows process so termination can complete.
                if paused {
                    let _ = pause_process(&child, false);
                }
                break child.wait();
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(error);
                }
                Ok(None) => {}
            }
            let requested_pause = control.is_paused();
            if requested_pause != paused {
                if let Err(error) = pause_process(&child, requested_pause) {
                    failure = Some(error);
                    let _ = child.kill();
                    break child.wait();
                }
                paused = requested_pause;
            }
            if paused {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(Ok(line)) => report(&line),
                Ok(Err(error)) => {
                    failure = Some(error);
                    let _ = child.kill();
                    break child.wait();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        };
        // Wait for the reader to reach EOF: a nonblocking drain could miss the
        // final messages when FFmpeg exits before the reader gets scheduled.
        if failure.is_none() {
            for line in &receiver {
                match line {
                    Ok(line) => report(&line),
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
        }
        drop(receiver);
        let _ = reader.join();
        let diagnostic = diagnostic.join().unwrap_or_default();
        if let Some(error) = failure {
            return Err(error);
        }
        if !status?.success() {
            let message = if crate::encoding::is_audio_format(format)
                && diagnostic.contains("does not contain any stream")
            {
                "The source has no audio track."
            } else if diagnostic.trim().is_empty() {
                "FFmpeg conversion failed"
            } else {
                diagnostic.trim()
            };
            return Err(io::Error::other(message.to_owned()));
        }
        if !video_encoded {
            hardware_encoder = None;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(output);
        if hardware_encoder.is_some()
            && options.hardware == crate::hardware::HardwareAcceleration::Auto
            && !control.is_stopped()
        {
            // Reserve again: another process may have created this name since cleanup.
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)?;
            let software = EncodingOptions {
                hardware: crate::hardware::HardwareAcceleration::Software,
                ..*options
            };
            return run_conversion(
                input, output, format, control, &software, extra_args, progress,
            );
        }
        return Err(error);
    }
    Ok(hardware_encoder)
}

fn progress_seconds(line: &str) -> Option<f64> {
    let micros: f64 = line.strip_prefix("out_time_us=")?.parse().ok()?;
    micros
        .is_finite()
        .then_some((micros / 1_000_000.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn probing_times_out_and_can_be_stopped() {
        fn sleeping_probe() -> Command {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", "exec sleep 30"]);
            command
        }

        let started = Instant::now();
        assert_eq!(
            probe_duration(
                sleeping_probe(),
                &ConversionControl::default(),
                Duration::from_millis(100),
            )
            .unwrap(),
            None
        );
        assert!(started.elapsed() < Duration::from_secs(2));

        let control = ConversionControl::default();
        let stop = control.clone();
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            stop.stop();
        });
        let started = Instant::now();
        let result = probe_duration(sleeping_probe(), &control, Duration::from_secs(5));
        stopper.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn probing_requires_a_successful_positive_finite_duration() {
        for (script, expected) in [
            ("printf '1.5\\n'", Some(1.5)),
            ("printf '0\\n'", None),
            ("printf -- '-1\\n'", None),
            ("printf 'NaN\\n'", None),
            ("printf 'inf\\n'", None),
            ("printf 'N/A\\n'", None),
            ("printf '1.5\\n'; exit 1", None),
            // Output larger than a pipe buffer must not deadlock the probe.
            (
                "i=0; while [ $i -lt 10000 ]; do printf 'duration'; i=$((i+1)); done",
                None,
            ),
        ] {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", script]);
            assert_eq!(
                probe_duration(
                    command,
                    &ConversionControl::default(),
                    Duration::from_secs(2)
                )
                .unwrap(),
                expected,
                "{script}"
            );
        }
    }

    #[test]
    fn parses_ffmpeg_progress() {
        assert_eq!(progress_seconds("out_time_us=1500000"), Some(1.5));
        assert_eq!(progress_seconds("out_time_us=-100"), Some(0.0));
        for line in [
            "out_time_us=N/A",
            "out_time_us=NaN",
            "out_time_us=inf",
            "speed=2x",
        ] {
            assert_eq!(progress_seconds(line), None);
        }
    }

    #[test]
    fn transcodes_without_overwriting_and_cleans_failed_outputs() {
        struct TemporaryDirectory(PathBuf);
        impl Drop for TemporaryDirectory {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = TemporaryDirectory(
            std::env::temp_dir().join(format!("zconv-conversion-{}-{unique}", std::process::id())),
        );
        fs::create_dir(&directory.0).unwrap();
        let input = directory.0.join("a sample.wav");
        assert!(
            Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=0.2"])
                .arg(&input)
                .status()
                .unwrap()
                .success()
        );
        let original = fs::read(&input).unwrap();
        assert!(duration(&input).unwrap() > 0.0);
        let mut updates = Vec::new();
        let output = convert_to_format(&input, "mp3", |seconds| updates.push(seconds)).unwrap();
        assert!(output.ends_with("a sample_converted.mp3"));
        assert!(!fs::read(&output).unwrap().is_empty());
        assert!(updates.iter().any(|&seconds| seconds > 0.0));
        let first_output = fs::read(&output).unwrap();
        let second = convert_to_format(&input, "mp3", |_| {}).unwrap();
        assert!(second.ends_with("a sample_converted_1.mp3"));
        assert_eq!(fs::read(&output).unwrap(), first_output);
        assert_eq!(fs::read(&input).unwrap(), original);
        let unchanged_name = OutputOptions {
            naming: crate::output::OutputNaming {
                mode: crate::output::NamingMode::Original,
                ..Default::default()
            },
            extra_options: "-ar 22050".to_owned(),
            ..Default::default()
        };
        let renamed = convert_with_output(
            &input,
            "wav",
            &ConversionControl::default(),
            &EncodingOptions::default(),
            &unchanged_name,
            |_| {},
        )
        .unwrap();
        assert!(renamed.ends_with("a sample_1.wav"));
        assert_eq!(fs::read(&input).unwrap(), original);
        let metadata = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=sample_rate",
                "-of",
                "csv=p=0",
            ])
            .arg(renamed)
            .output()
            .unwrap();
        assert!(metadata.status.success());
        assert_eq!(String::from_utf8_lossy(&metadata.stdout).trim(), "22050");
        let prefix = crate::output::OutputNaming {
            mode: crate::output::NamingMode::Prefix,
            text: "ready_".to_owned(),
        };
        assert_eq!(
            prefix.stem(std::ffi::OsStr::new("sample")).unwrap(),
            "ready_sample"
        );
        assert!(
            OutputOptions {
                extra_options: "-i another-file.mp4".to_owned(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(convert_to_format(&input, "invalid", |_| {}).is_err());
        let invalid = directory.0.join("broken.wav");
        fs::write(&invalid, "not media").unwrap();
        assert!(convert_to_format(&invalid, "mp3", |_| {}).is_err());
        assert!(!directory.0.join("broken_converted.mp3").exists());

        let video = directory.0.join("sample.mp4");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=320x240:rate=30:duration=0.3",
                    "-c:v",
                    "mpeg4"
                ])
                .arg(&video)
                .status()
                .unwrap()
                .success()
        );
        let options = EncodingOptions {
            preset: crate::encoding::SpeedPreset::Balanced,
            quality: crate::encoding::Quality::Compact,
            max_height: Some(144),
            frame_rate: Some(15),
            threads: Some(2),
            audio_bitrate: None,
            ..Default::default()
        };
        let encoded = convert_with_options(
            &video,
            "webm",
            &ConversionControl::default(),
            &options,
            |_| {},
        )
        .unwrap();
        let metadata = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,height,r_frame_rate",
                "-of",
                "default=nw=1",
            ])
            .arg(encoded)
            .output()
            .unwrap();
        assert!(metadata.status.success());
        let metadata = String::from_utf8(metadata.stdout).unwrap();
        for expected in ["codec_name=vp9", "height=144", "r_frame_rate=15/1"] {
            assert!(metadata.lines().any(|line| line == expected), "{metadata}");
        }
    }

    #[test]
    fn pauses_resumes_and_stops_without_leaving_partial_output() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("zconv-control-{}-{unique}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        struct Cleanup(PathBuf, ConversionControl);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                self.1.stop();
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let control = ConversionControl::default();
        let _cleanup = Cleanup(directory.clone(), control.clone());
        let input = directory.join("long.mp4");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x360:rate=30:duration=60",
                    "-c:v",
                    "mpeg4",
                    "-q:v",
                    "8"
                ])
                .arg(&input)
                .status()
                .unwrap()
                .success()
        );
        let worker_control = control.clone();
        let (sender, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut updates = 0;
            convert_controlled(&input, "webm", &worker_control, |_| {
                updates += 1;
                if updates <= 2 {
                    worker_control.set_paused(true);
                    sender.send(()).unwrap();
                }
            })
        });
        receiver.recv_timeout(Duration::from_secs(20)).unwrap();
        let active_before = control.active_time();
        thread::sleep(Duration::from_millis(250));
        assert!(control.active_time().saturating_sub(active_before) < Duration::from_millis(50));
        assert!(
            receiver.try_recv().is_err(),
            "Progress must stop while paused"
        );
        control.set_paused(false);
        receiver.recv_timeout(Duration::from_secs(20)).unwrap();
        thread::sleep(Duration::from_millis(150));
        control.stop();
        assert_eq!(
            worker.join().unwrap().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert!(!directory.join("long_converted.webm").exists());
        assert!(directory.join("long.mp4").exists());
    }
}
