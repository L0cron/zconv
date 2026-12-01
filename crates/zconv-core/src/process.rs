use crate::control::ConversionControl;
use std::{
    io::{self, Read},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Bounded capture for short helper processes. Both pipes are always drained.
pub fn capture(
    mut command: Command,
    control: &ConversionControl,
    timeout: Duration,
    limit: usize,
) -> io::Result<Output> {
    control.wait_until_running()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    fn drain(mut stream: impl Read, limit: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        let _ = stream.by_ref().take(limit as u64).read_to_end(&mut bytes);
        let _ = io::copy(&mut stream, &mut io::sink());
        bytes
    }
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let out = thread::spawn(move || drain(stdout, limit));
    let err = thread::spawn(move || drain(stderr, limit));
    let started = Instant::now();
    let status = loop {
        if control.is_stopped() {
            break Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Conversion stopped",
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Err(error) => break Err(error),
            Ok(None) => {}
        }
        if started.elapsed() >= timeout {
            break Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "FFmpeg check timed out",
            ));
        }
        thread::sleep(Duration::from_millis(20));
    };
    if status.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let stdout = out.join().unwrap_or_default();
    let stderr = err.join().unwrap_or_default();
    Ok(Output {
        status: status?,
        stdout,
        stderr,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }
    #[test]
    fn captures_both_pipes_with_a_memory_limit() {
        let output = capture(
            shell("printf '123456789'; printf 'abcdefghi' >&2"),
            &Default::default(),
            Duration::from_secs(2),
            4,
        )
        .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"1234");
        assert_eq!(output.stderr, b"abcd");
    }
    #[test]
    fn times_out_and_reaps_the_helper() {
        let started = Instant::now();
        let error = capture(
            shell("exec sleep 30"),
            &Default::default(),
            Duration::from_millis(60),
            64,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn cancellation_interrupts_a_running_helper() {
        let control = ConversionControl::default();
        let stop = control.clone();
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(60));
            stop.stop();
        });
        let result = capture(shell("exec sleep 30"), &control, Duration::from_secs(5), 64);
        stopper.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
    }
}
