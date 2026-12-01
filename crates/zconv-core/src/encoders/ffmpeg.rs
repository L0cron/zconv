use std::{
    ffi::OsStr,
    io,
    process::{Command, ExitStatus},
};

/// Runs FFmpeg with exactly the supplied arguments and inherited standard streams.
/// No conversion defaults or overwrite flags are added.
pub fn run_ffmpeg<I, S>(args: I) -> io::Result<ExitStatus>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    Command::new("ffmpeg").args(args).status()
}

pub fn check_ffmpeg() -> bool {
    let output = Command::new("ffmpeg").arg("-version").output();

    match output {
        Ok(result) => result.status.success(),
        Err(_) => false,
    }
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ffmpeg_presence() {
        assert!(check_ffmpeg());
    }
}
