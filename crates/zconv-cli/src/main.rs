use colored::Colorize;
use std::{
    ffi::OsString,
    io::{self, IsTerminal},
    path::PathBuf,
    process::exit,
};
use zconv_core::{
    conversion::duration,
    encoders::ffmpeg::{check_ffmpeg, run_ffmpeg},
    files::convert_file_with_progress,
    get_version as core_version,
};

mod terminal;
use terminal::{ProgressDisplay, error, progress_columns, success};

const HELP: &str = "Usage:
  zconv input.ext output.ext
  zconv -i input1.ext input2.ext -o output1.ext output2.ext
  zconv --fmpeg <ffmpeg arguments...>

Options:
  -i, --input       Input files
  -o, --output      Output files, in the same order as the inputs
  -h, --help       Show this help (also --help+, -h+, --help-flags, -hf)
  --               Treat the remaining arguments as filenames

Supported output formats: mp4, mkv, webm, mov, avi, mp3, wav, flac, ogg, aac.
Existing output files are never overwritten.
Everything after --fmpeg goes unchanged to FFmpeg; earlier zconv options are ignored.";

#[derive(Debug, PartialEq)]
enum Request {
    Help,
    Convert(Vec<(PathBuf, PathBuf)>),
}

#[derive(Clone, Copy)]
enum Mode {
    Positional,
    Input,
    Output,
}

fn parse_args(args: Vec<OsString>) -> Result<Request, String> {
    let mut positional = Vec::new();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut mode = Mode::Positional;
    let mut literal = false;
    let mut pending_flag: Option<OsString> = None;
    let mut flags_mode = false;
    for arg in args {
        if !literal && arg == "--" {
            literal = true;
            continue;
        }
        if !literal && arg.to_string_lossy().starts_with('-') {
            match arg.to_str() {
                Some("-h" | "--help" | "-h+" | "--help+" | "-hf" | "--help-flags") => {
                    return Ok(Request::Help);
                }
                Some("-i" | "--input" | "-o" | "--output") => {
                    if let Some(flag) = pending_flag {
                        return Err(format!(
                            "Missing filenames after {}",
                            flag.to_string_lossy()
                        ));
                    }
                    mode = if arg == "-i" || arg == "--input" {
                        Mode::Input
                    } else {
                        Mode::Output
                    };
                    flags_mode = true;
                    pending_flag = Some(arg);
                    continue;
                }
                _ => return Err(format!("Unknown option: {}", arg.to_string_lossy())),
            }
        }
        pending_flag = None;
        match mode {
            Mode::Positional => positional.push(PathBuf::from(arg)),
            Mode::Input => inputs.push(PathBuf::from(arg)),
            Mode::Output => outputs.push(PathBuf::from(arg)),
        }
    }
    if let Some(flag) = pending_flag {
        return Err(format!(
            "Missing filenames after {}",
            flag.to_string_lossy()
        ));
    }
    if flags_mode {
        if !positional.is_empty() {
            return Err("Use either two positional filenames or -i/-o lists".to_owned());
        }
        if inputs.is_empty() || inputs.len() != outputs.len() {
            return Err("Provide the same nonzero number of input and output files".to_owned());
        }
        Ok(Request::Convert(inputs.into_iter().zip(outputs).collect()))
    } else {
        if positional.len() != 2 {
            return Err(
                "Provide exactly one input and one output filename; use -i/-o for a batch"
                    .to_owned(),
            );
        }
        let output = positional.pop().unwrap();
        let input = positional.pop().unwrap();
        Ok(Request::Convert(vec![(input, output)]))
    }
}

fn main() {
    let raw_args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(boundary) = raw_args
        .iter()
        .take_while(|arg| *arg != "--")
        .position(|arg| arg == "--fmpeg")
    {
        // Keep stdout clean for FFmpeg's binary media output.
        match run_ffmpeg(&raw_args[boundary + 1..]) {
            Ok(status) => {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    exit(
                        status
                            .code()
                            .unwrap_or_else(|| 128 + status.signal().unwrap_or(1)),
                    );
                }
                #[cfg(not(unix))]
                exit(status.code().unwrap_or(1));
            }
            Err(err) => {
                eprintln!("Failed to start FFmpeg: {err}");
                exit(if err.kind() == std::io::ErrorKind::NotFound {
                    127
                } else {
                    1
                });
            }
        }
    }

    let pairs = match parse_args(raw_args) {
        Ok(Request::Help) => {
            println!("{HELP}");
            return;
        }
        Ok(Request::Convert(pairs)) => pairs,
        Err(reason) => {
            error(&reason);
            eprintln!("{HELP}");
            exit(2);
        }
    };
    if !check_ffmpeg() {
        error("FFmpeg was not found or could not be run. Install it and add it to PATH.");
        exit(127);
    }
    let columns = progress_columns();
    let show_standard_messages = !io::stdout().is_terminal() || columns.is_none();
    if show_standard_messages {
        println!(
            "{} (zconv-core v{})",
            format!("zconv v{}", env!("CARGO_PKG_VERSION")).cyan(),
            core_version()
        );
    }

    let mut display = ProgressDisplay::new(io::stderr(), pairs.len(), columns);
    for (input, output) in pairs {
        display.start(&input, &output);
        let media_duration = columns.and_then(|_| duration(&input));
        if media_duration.is_some() {
            display.update(0);
        }
        let result = convert_file_with_progress(&input, &output, |seconds| {
            if let Some(duration) = media_duration {
                display.update((seconds / duration * 100.0).clamp(0.0, 99.0) as u8);
            }
        });
        display.finish_file(result.is_ok());
        match result {
            Ok(()) if show_standard_messages => success(&format!("Saved {}", output.display())),
            Ok(()) => {}
            Err(reason) => {
                error(&format!("{}: {reason}", input.display()));
                display.show_total(true);
                exit(1);
            }
        }
        display.show_total(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Request, String> {
        parse_args(args.iter().map(OsString::from).collect())
    }

    #[test]
    fn parses_single_files_batches_and_literal_paths() {
        assert_eq!(
            parse(&["a file.mp4", "out.webm"]).unwrap(),
            Request::Convert(vec![("a file.mp4".into(), "out.webm".into())])
        );
        assert_eq!(
            parse(&["-i", "a.mp4", "b.mp4", "-o", "a.webm", "b.webm"]).unwrap(),
            Request::Convert(vec![
                ("a.mp4".into(), "a.webm".into()),
                ("b.mp4".into(), "b.webm".into())
            ])
        );
        assert_eq!(
            parse(&["--", "-input.mp4", "-output.webm"]).unwrap(),
            Request::Convert(vec![("-input.mp4".into(), "-output.webm".into())])
        );
        assert_eq!(parse(&["--help+"]).unwrap(), Request::Help);
    }

    #[test]
    fn rejects_invalid_arguments_instead_of_silently_skipping_them() {
        for args in [
            vec![],
            vec!["a.mp4"],
            vec!["a", "b", "c"],
            vec!["--unknown"],
            vec!["-i", "a", "-o"],
            vec!["-i", "-o", "b"],
            vec!["-i", "a", "b", "-o", "c"],
            vec!["a", "-i", "b", "-o", "c"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn preserves_non_utf8_filenames() {
        use std::os::unix::ffi::OsStringExt;
        let input = OsString::from_vec(b"input-\xff.mp4".to_vec());
        assert_eq!(
            parse_args(vec![input.clone(), "output.webm".into()]).unwrap(),
            Request::Convert(vec![(input.into(), "output.webm".into())])
        );
    }
}
