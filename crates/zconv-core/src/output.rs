use serde::Deserialize;
use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

pub(crate) const OUTPUT_EXISTS: &str =
    "The selected output file already exists. Choose another filename.";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NamingMode {
    Prefix,
    #[default]
    Suffix,
    Original,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct OutputNaming {
    pub mode: NamingMode,
    pub text: String,
}

impl Default for OutputNaming {
    fn default() -> Self {
        Self {
            mode: NamingMode::Suffix,
            text: "_converted".to_owned(),
        }
    }
}

impl OutputNaming {
    pub(crate) fn stem(&self, input: &OsStr) -> io::Result<OsString> {
        if matches!(self.mode, NamingMode::Original) {
            return Ok(input.to_os_string());
        }
        if self.text.trim().is_empty()
            || self
                .text
                .chars()
                .any(|character| character.is_control() || "/\\:*?\"<>|".contains(character))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Enter valid text for the output filename",
            ));
        }
        let mut stem = OsString::new();
        if matches!(self.mode, NamingMode::Prefix) {
            stem.push(&self.text);
        }
        stem.push(input);
        if matches!(self.mode, NamingMode::Suffix) {
            stem.push(&self.text);
        }
        Ok(stem)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OutputDestination {
    #[default]
    Source,
    Directory {
        path: PathBuf,
    },
    File {
        path: PathBuf,
    },
}

impl OutputDestination {
    pub(crate) fn validate(&self, format: &str, count: usize) -> io::Result<()> {
        let message = match self {
            Self::Source => return Ok(()),
            Self::Directory { path } if path.is_absolute() && path.is_dir() => return Ok(()),
            Self::Directory { .. } => "The output folder does not exist.",
            Self::File { .. } if count != 1 => "Select an output folder for multiple files.",
            Self::File { path }
                if path.is_absolute()
                    && path
                        .extension()
                        .and_then(OsStr::to_str)
                        .is_some_and(|extension| extension.eq_ignore_ascii_case(format)) =>
            {
                if path.exists() {
                    return Err(io::Error::new(io::ErrorKind::AlreadyExists, OUTPUT_EXISTS));
                }
                return Ok(());
            }
            Self::File { .. } => "The output filename must match the selected format.",
        };
        Err(io::Error::new(io::ErrorKind::InvalidInput, message))
    }

    pub(crate) fn directory(&self, input: &Path) -> io::Result<PathBuf> {
        match self {
            Self::Directory { path } => path.canonicalize(),
            _ => Ok(input.parent().unwrap_or(Path::new(".")).to_path_buf()),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OutputOptions {
    pub naming: OutputNaming,
    pub destination: OutputDestination,
    pub extra_options: String,
}

impl OutputOptions {
    pub fn validate(&self) -> io::Result<()> {
        self.naming.stem(OsStr::new("input"))?;
        self.extra_args()?;
        Ok(())
    }

    pub(crate) fn extra_args(&self) -> io::Result<Vec<&str>> {
        const ALLOWED: &[&str] = &[
            "-crf",
            "-preset",
            "-cpu-used",
            "-threads",
            "-b:v",
            "-b:a",
            "-maxrate",
            "-bufsize",
            "-g",
            "-profile:v",
            "-level:v",
            "-pix_fmt",
            "-ar",
            "-ac",
            "-movflags",
            "-metadata",
        ];
        let mut args = Vec::new();
        for (index, line) in self.extra_options.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (flag, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let value = value.trim();
            if !ALLOWED.contains(&flag) || value.is_empty() || value.contains('\0') {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Invalid additional FFmpeg option on line {}: {flag}",
                        index + 1
                    ),
                ));
            }
            args.extend([flag, value]);
        }
        Ok(args)
    }
}
