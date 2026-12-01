#![cfg(unix)]

use std::{
    ffi::OsString,
    fs,
    io::Write,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt},
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("zconv-passthrough-{}-{unique}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_zconv-cli"));
        command.env("PATH", &self.0);
        command
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn passthrough_preserves_arguments_streams_and_exit_status() {
    let fixture = Fixture::new();
    let executable = fixture.0.join("ffmpeg");
    fs::write(&executable, b"#!/bin/sh\nif [ \"$#\" -gt 0 ]; then printf '%s\\0' \"$@\"; fi\n/bin/cat\nprintf 'ffmpeg diagnostic' >&2\nexit 23\n").unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();

    let arguments = [
        OsString::from("-i"),
        OsString::from("a file with spaces.mp4"),
        OsString::from("-c:v"),
        OsString::from("libx264"),
        OsString::from("-metadata"),
        OsString::from("title=literal $(command); 'quotes'"),
        OsString::from("--help"),
        OsString::from("--fmpeg"),
        OsString::from_vec(b"non-utf8-\xff.mp4".to_vec()),
    ];
    let mut child = fixture
        .command()
        .args(["ignored-input", "-o", "ignored-output", "--fmpeg"])
        .args(&arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"media bytes\0\xff")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let mut expected = Vec::new();
    for argument in arguments {
        expected.extend(argument.into_vec());
        expected.push(0);
    }
    expected.extend(b"media bytes\0\xff");
    assert_eq!(output.stdout, expected);
    assert_eq!(output.stderr, b"ffmpeg diagnostic");
    assert_eq!(output.status.code(), Some(23));

    // An empty tail also reaches FFmpeg unchanged, without injected options.
    let output = fixture.command().arg("--fmpeg").output().unwrap();
    assert!(output.stdout.is_empty());
    assert_eq!(output.status.code(), Some(23));
}

#[test]
fn missing_ffmpeg_returns_failure_without_stdout_output() {
    let fixture = Fixture::new();
    let output = fixture
        .command()
        .args(["--fmpeg", "-version"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(127));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Failed to start FFmpeg"));

    let output = fixture
        .command()
        .args(["input.mp4", "output.webm"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&output.stderr).contains("FFmpeg was not found"));
    assert!(
        fixture
            .command()
            .arg("--help")
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn literal_passthrough_marker_is_treated_as_a_filename() {
    let fixture = Fixture::new();
    // A literal filename must go through the normal conversion preflight.
    // Without honoring `--`, this would run the fake FFmpeg directly.
    let executable = fixture.0.join("ffmpeg");
    fs::write(&executable, b"#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    let output = fixture
        .command()
        .current_dir(&fixture.0)
        .args(["--", "--fmpeg", "output.mp4"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--fmpeg"));
    assert!(!fixture.0.join("output.mp4").exists());
}
