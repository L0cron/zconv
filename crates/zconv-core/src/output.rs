use serde::Deserialize;
use std::{
    ffi::{OsStr, OsString},
    io,
};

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
#[serde(default, rename_all = "camelCase")]
pub struct OutputOptions {
    pub naming: OutputNaming,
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
