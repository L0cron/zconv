use crate::hardware::{HardwareAcceleration, HardwareEncoder};
use serde::Deserialize;
use std::{io, process::Command};

pub(crate) fn is_audio_format(format: &str) -> bool {
    matches!(format, "mp3" | "wav" | "flac" | "ogg" | "aac")
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeedPreset {
    #[default]
    Fast,
    Balanced,
    Slow,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Compact,
    #[default]
    Standard,
    High,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EncodingOptions {
    pub preset: SpeedPreset,
    pub quality: Quality,
    pub max_height: Option<u16>,
    pub max_width: Option<u16>,
    pub frame_rate: Option<u16>,
    pub threads: Option<u16>,
    pub audio_bitrate: Option<u16>,
    pub hardware: HardwareAcceleration,
}

impl EncodingOptions {
    pub fn validate(&self) -> io::Result<()> {
        let valid_height = self
            .max_height
            .is_none_or(|height| (16..=4320).contains(&height) && height % 2 == 0);
        if !valid_height
            || self
                .max_width
                .is_some_and(|width| !(16..=7680).contains(&width) || width % 2 != 0)
            || self
                .frame_rate
                .is_some_and(|rate| !(1..=240).contains(&rate))
            || self
                .threads
                .is_some_and(|threads| !(1..=64).contains(&threads))
            || self
                .audio_bitrate
                .is_some_and(|bitrate| !(32..=512).contains(&bitrate))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid FFmpeg encoding options",
            ));
        }
        Ok(())
    }

    pub(crate) fn apply(
        &self,
        command: &mut Command,
        format: &str,
        hardware: Option<&HardwareEncoder>,
    ) {
        let audio_only = is_audio_format(format);
        if audio_only {
            command.arg("-vn");
        } else {
            // An embedded cover is not a video track. Transcoding it to H.264
            // while retaining attached_pic makes MP4/MOV reject the output.
            command.args(["-map", "0:V:0?", "-map", "0:a:0?"]);
            match format {
                "webm" if hardware.is_some() => {
                    command.args(["-c:a", "libopus"]);
                }
                "webm" => {
                    let (deadline, speed) = match self.preset {
                        SpeedPreset::Fast => ("realtime", "6"),
                        SpeedPreset::Balanced => ("good", "4"),
                        SpeedPreset::Slow => ("good", "2"),
                    };
                    let crf = match self.quality {
                        Quality::Compact => "39",
                        Quality::Standard => "32",
                        Quality::High => "24",
                    };
                    command.args([
                        "-c:v",
                        "libvpx-vp9",
                        "-deadline",
                        deadline,
                        "-cpu-used",
                        speed,
                        "-row-mt",
                        "1",
                        "-crf",
                        crf,
                        "-b:v",
                        "0",
                        "-c:a",
                        "libopus",
                    ]);
                }
                "mp4" | "mkv" | "mov" => {
                    if hardware.is_none() {
                        let preset = match self.preset {
                            SpeedPreset::Fast => "veryfast",
                            SpeedPreset::Balanced => "medium",
                            SpeedPreset::Slow => "slow",
                        };
                        let crf = match self.quality {
                            Quality::Compact => "28",
                            Quality::Standard => "23",
                            Quality::High => "18",
                        };
                        command.args(["-c:v", "libx264", "-preset", preset, "-crf", crf]);
                    }
                }
                "avi" if hardware.is_none() => {
                    let quality = match self.quality {
                        Quality::Compact => "7",
                        Quality::Standard => "4",
                        Quality::High => "2",
                    };
                    command.args(["-c:v", "mpeg4", "-q:v", quality]);
                }
                _ => {}
            }
            if let Some(hardware) = hardware {
                hardware.output_args(command, self);
            }
            let mut filters = Vec::new();
            if let (Some(width), Some(height)) = (self.max_width, self.max_height) {
                // Fit the chosen landscape/portrait box without stretching or upscaling.
                filters.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_owned());
                filters.push(format!(
                    "scale=w='min(iw,if(gte(iw,ih),{width},{height}))':h='min(ih,if(gte(iw,ih),{height},{width}))':force_original_aspect_ratio=decrease:force_divisible_by=2"
                ));
            } else if let Some(height) = self.max_height {
                filters.push(format!("scale=-2:'max(2,trunc(min(ih,{height})/2)*2)'"));
            } else if let Some(width) = self.max_width {
                filters.push(format!("scale='max(2,trunc(min(iw,{width})/2)*2)':-2"));
            }
            if (matches!(format, "mp4" | "mkv" | "mov") || hardware.is_some())
                && !(self.max_width.is_some() && self.max_height.is_some())
            {
                // H.264 and the hardware encoders use subsampled chroma.
                // Pad by at most one pixel rather than cropping source content.
                filters.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_owned());
            }
            if let Some(hardware) = hardware {
                filters.push(hardware.filter().to_owned());
            }
            if !filters.is_empty() {
                command.arg("-vf").arg(filters.join(","));
            }
            if let Some(rate) = self.frame_rate {
                command.arg("-r").arg(rate.to_string());
            } else if matches!(format, "mp4" | "mkv" | "webm" | "mov") {
                // Use the source time base so the encoder can keep uneven frame intervals.
                command.args(["-fps_mode:v", "vfr", "-enc_time_base:v", "-1"]);
            }
        }
        if let Some(threads) = self.threads {
            command.arg("-threads").arg(threads.to_string());
        }
        if let Some(bitrate) = self
            .audio_bitrate
            .filter(|_| !matches!(format, "wav" | "flac"))
        {
            command.arg("-b:a").arg(format!("{bitrate}k"));
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlobalEncodingOptions {
    pub hardware: HardwareAcceleration,
    pub threads: Option<u16>,
    pub audio_bitrate: Option<u16>,
}

impl GlobalEncodingOptions {
    pub fn validate(&self) -> io::Result<()> {
        EncodingOptions {
            hardware: self.hardware,
            threads: self.threads,
            audio_bitrate: self.audio_bitrate,
            ..Default::default()
        }
        .validate()
    }

    pub fn apply_to(&self, options: &mut EncodingOptions) {
        options.hardware = self.hardware;
        options.threads = self.threads;
        options.audio_bitrate = self.audio_bitrate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webm_sets_audio_bitrate_only_when_requested() {
        let mut options = EncodingOptions::default();
        let mut auto = Command::new("ffmpeg");
        options.apply(&mut auto, "webm", None);
        assert!(auto.get_args().all(|arg| arg != "-b:a"));

        options.audio_bitrate = Some(96);
        let mut manual = Command::new("ffmpeg");
        options.apply(&mut manual, "webm", None);
        let args: Vec<_> = manual.get_args().collect();
        assert!(args.windows(2).any(|pair| pair == ["-b:a", "96k"]));
    }
}
