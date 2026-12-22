use crate::{
    control::ConversionControl,
    encoding::{EncodingOptions, Quality, SpeedPreset},
    process::capture,
};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf, process::Command, sync::Mutex, time::Duration};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HardwareAcceleration {
    #[default]
    Software,
    Auto,
    Nvidia,
    Intel,
    Amd,
    Vaapi,
    Apple,
    V4l2,
}

impl HardwareAcceleration {
    pub fn encoder(self) -> &'static str {
        match self {
            Self::Nvidia => "h264_nvenc",
            Self::Intel => "h264_qsv",
            Self::Amd => "h264_amf",
            Self::Vaapi => "h264_vaapi",
            Self::Apple => "h264_videotoolbox",
            Self::V4l2 => "mpeg4_v4l2m2m",
            _ => "libx264",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Nvidia => "NVIDIA NVENC",
            Self::Intel => "Intel Quick Sync",
            Self::Amd => "AMD AMF",
            Self::Vaapi => "VAAPI (Intel / AMD)",
            Self::Apple => "Apple VideoToolbox",
            Self::V4l2 => "V4L2 M2M",
            Self::Software => "CPU",
            Self::Auto => "Auto",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct HardwareStatus {
    pub id: HardwareAcceleration,
    pub name: &'static str,
    pub encoder: &'static str,
    pub formats: &'static [&'static str],
    pub available: bool,
    pub reason: Option<String>,
    #[serde(skip)]
    device: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub(crate) struct HardwareEncoder {
    kind: HardwareAcceleration,
    pub encoder: &'static str,
    device: Option<PathBuf>,
}
static CACHE: Mutex<Option<Vec<HardwareStatus>>> = Mutex::new(None);

const H264_FORMATS: &[&str] = &["mp4", "mkv", "mov"];
const WEBM_FORMATS: &[&str] = &["webm"];
const AVI_FORMATS: &[&str] = &["avi"];

const ENCODERS: &[(HardwareAcceleration, &str, &[&str])] = &[
    (HardwareAcceleration::Nvidia, "h264_nvenc", H264_FORMATS),
    (HardwareAcceleration::Intel, "h264_qsv", H264_FORMATS),
    (HardwareAcceleration::Amd, "h264_amf", H264_FORMATS),
    (HardwareAcceleration::Vaapi, "h264_vaapi", H264_FORMATS),
    (
        HardwareAcceleration::Apple,
        "h264_videotoolbox",
        H264_FORMATS,
    ),
    (HardwareAcceleration::Intel, "vp9_qsv", WEBM_FORMATS),
    (HardwareAcceleration::Vaapi, "vp9_vaapi", WEBM_FORMATS),
    (HardwareAcceleration::V4l2, "mpeg4_v4l2m2m", AVI_FORMATS),
];

impl HardwareEncoder {
    pub fn input_args(&self, command: &mut Command) {
        if let Some(device) = &self.device {
            command.arg("-vaapi_device").arg(device);
        }
    }
    pub fn filter(&self) -> &'static str {
        match self.kind {
            HardwareAcceleration::Vaapi => "format=nv12,hwupload",
            HardwareAcceleration::V4l2 => "format=yuv420p",
            _ => "format=nv12",
        }
    }
    pub fn output_args(&self, command: &mut Command, options: &EncodingOptions) {
        let quality = match options.quality {
            Quality::Compact => "28",
            Quality::Standard => "23",
            Quality::High => "18",
        };
        command.args(["-c:v", self.encoder]);
        if self.encoder.starts_with("vp9_") || self.kind == HardwareAcceleration::V4l2 {
            if self.kind != HardwareAcceleration::V4l2 {
                command.args(["-low_power", "1"]);
            }
            let bitrate = match options.quality {
                Quality::Compact => "1M",
                Quality::Standard => "3M",
                Quality::High => "6M",
            };
            command.args(["-b:v", bitrate]);
            return;
        }
        match self.kind {
            HardwareAcceleration::Nvidia => {
                let preset = match options.preset {
                    SpeedPreset::Fast => "p1",
                    SpeedPreset::Balanced => "p4",
                    SpeedPreset::Slow => "p7",
                };
                command.args(["-preset", preset, "-rc", "vbr", "-cq", quality, "-b:v", "0"]);
            }
            HardwareAcceleration::Intel => {
                let preset = match options.preset {
                    SpeedPreset::Fast => "veryfast",
                    SpeedPreset::Balanced => "medium",
                    SpeedPreset::Slow => "slow",
                };
                command.args(["-preset", preset, "-global_quality", quality]);
            }
            HardwareAcceleration::Amd => {
                let preset = match options.preset {
                    SpeedPreset::Fast => "speed",
                    SpeedPreset::Balanced => "balanced",
                    SpeedPreset::Slow => "quality",
                };
                command.args([
                    "-quality", preset, "-rc", "cqp", "-qp_i", quality, "-qp_p", quality,
                ]);
            }
            HardwareAcceleration::Vaapi => {
                command.args(["-rc_mode", "CQP", "-qp", quality]);
            }
            HardwareAcceleration::Apple => {
                let bitrate = match options.quality {
                    Quality::Compact => "2M",
                    Quality::Standard => "5M",
                    Quality::High => "10M",
                };
                command.args(["-allow_sw", "0", "-b:v", bitrate]);
            }
            _ => {}
        }
    }
}

/// Availability means a real one-frame encode succeeded, not just an encoder name.
pub fn detect_hardware(
    control: &ConversionControl,
    refresh: bool,
) -> io::Result<Vec<HardwareStatus>> {
    let mut cache = loop {
        control.wait_until_running()?;
        match CACHE.try_lock() {
            Ok(cache) => break cache,
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(error) => return Err(io::Error::other(error.to_string())),
        }
    };
    if !refresh && let Some(statuses) = cache.as_ref() {
        return Ok(statuses.clone());
    }
    let mut list = Command::new("ffmpeg");
    list.args(["-hide_banner", "-encoders"]);
    let encoders = capture(list, control, Duration::from_secs(3), 256 * 1024)?;
    if !encoders.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&encoders.stderr).into_owned(),
        ));
    }
    let encoders = String::from_utf8_lossy(&encoders.stdout);
    let mut statuses = Vec::new();
    for &(kind, encoder, formats) in ENCODERS {
        control.wait_until_running()?;
        let mut status = HardwareStatus {
            id: kind,
            name: kind.name(),
            encoder,
            formats,
            available: false,
            reason: None,
            device: None,
        };
        if !encoders
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(encoder))
        {
            status.reason = Some("Encoder is not included in this FFmpeg build".to_owned());
            statuses.push(status);
            continue;
        }
        let devices: Vec<Option<PathBuf>> = if kind == HardwareAcceleration::Vaapi {
            let mut devices: Vec<_> = std::fs::read_dir("/dev/dri")
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
                .map(|entry| Some(entry.path()))
                .collect();
            devices.sort();
            devices
        } else {
            vec![None]
        };
        if devices.is_empty() {
            status.reason = Some("No accessible VAAPI render device".to_owned());
        }
        for device in devices {
            let hardware = HardwareEncoder {
                kind,
                encoder,
                device: device.clone(),
            };
            let mut command = Command::new("ffmpeg");
            command.args(["-v", "error", "-nostdin", "-filter_threads", "1"]);
            hardware.input_args(&mut command);
            command.args([
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=320x240:r=30",
                "-vf",
                hardware.filter(),
            ]);
            hardware.output_args(&mut command, &EncodingOptions::default());
            command.args([
                "-frames:v",
                "1",
                "-an",
                "-abort_on",
                "empty_output",
                "-f",
                "null",
                "-",
            ]);
            match capture(command, control, Duration::from_secs(3), 16384) {
                Ok(output) if output.status.success() => {
                    status.available = true;
                    status.device = device;
                    status.reason = None;
                    break;
                }
                Ok(output) => {
                    status.reason = Some(
                        String::from_utf8_lossy(&output.stderr)
                            .chars()
                            .take(1500)
                            .collect(),
                    );
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => {
                    status.reason = Some(error.to_string());
                }
            }
        }
        statuses.push(status);
    }
    *cache = Some(statuses.clone());
    Ok(statuses)
}

pub(crate) fn resolve(
    kind: HardwareAcceleration,
    format: &str,
    control: &ConversionControl,
) -> io::Result<Option<HardwareEncoder>> {
    let matches = |device, formats: &[&str]| {
        formats.contains(&format) && (kind == HardwareAcceleration::Auto || device == kind)
    };
    if !ENCODERS
        .iter()
        .any(|&(device, _, formats)| matches(device, formats))
    {
        return Ok(None);
    }
    let statuses = match detect_hardware(control, false) {
        Ok(statuses) => statuses,
        Err(error)
            if kind == HardwareAcceleration::Auto && error.kind() != io::ErrorKind::Interrupted =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let found = statuses
        .iter()
        .find(|status| status.available && matches(status.id, status.formats));
    match found {
        Some(status) => Ok(Some(HardwareEncoder {
            kind: status.id,
            encoder: status.encoder,
            device: status.device.clone(),
        })),
        None if kind == HardwareAcceleration::Auto => Ok(None),
        None => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("{} is unavailable. Choose Auto or CPU.", kind.name()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_uses_encoder_specific_rate_control_and_filters() {
        for (kind, flag) in [
            (HardwareAcceleration::Nvidia, "-cq"),
            (HardwareAcceleration::Intel, "-global_quality"),
            (HardwareAcceleration::Amd, "-qp_i"),
            (HardwareAcceleration::Vaapi, "-qp"),
            (HardwareAcceleration::Apple, "-b:v"),
        ] {
            let encoder = HardwareEncoder {
                kind,
                encoder: kind.encoder(),
                device: None,
            };
            let mut command = Command::new("ffmpeg");
            let options = EncodingOptions {
                hardware: kind,
                ..Default::default()
            };
            options.apply(&mut command, "mp4", Some(&encoder));
            let args: Vec<_> = command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            assert!(args.windows(2).any(|args| args == ["-c:v", kind.encoder()]));
            assert!(args.iter().any(|arg| arg == flag));
            assert!(!args.iter().any(|arg| arg == "-crf"));
            assert!(args.iter().any(|arg| arg.contains("format=nv12")));
            assert_eq!(
                args.iter().any(|arg| arg.contains("hwupload")),
                kind == HardwareAcceleration::Vaapi
            );
        }
    }

    #[test]
    fn hardware_webm_and_avi_keep_their_output_codecs() {
        for (kind, encoder, format, pixel_filter) in [
            (
                HardwareAcceleration::Intel,
                "vp9_qsv",
                "webm",
                "format=nv12",
            ),
            (HardwareAcceleration::Vaapi, "vp9_vaapi", "webm", "hwupload"),
            (
                HardwareAcceleration::V4l2,
                "mpeg4_v4l2m2m",
                "avi",
                "format=yuv420p",
            ),
        ] {
            let hardware = HardwareEncoder {
                kind,
                encoder,
                device: None,
            };
            let mut command = Command::new("ffmpeg");
            EncodingOptions::default().apply(&mut command, format, Some(&hardware));
            let args: Vec<_> = command
                .get_args()
                .map(|arg| arg.to_string_lossy())
                .collect();
            assert!(args.windows(2).any(|args| args == ["-c:v", encoder]));
            assert!(args.windows(2).any(|args| args == ["-b:v", "3M"]));
            assert!(args.iter().any(|arg| arg.contains(pixel_filter)));
            if format == "webm" {
                assert!(args.windows(2).any(|args| args == ["-c:a", "libopus"]));
                assert!(!args.iter().any(|arg| arg == "-deadline"));
            } else {
                assert!(!args.iter().any(|arg| arg == "-q:v"));
            }
        }
    }

    #[test]
    fn formats_skip_hardware_backends_that_cannot_encode_them() {
        let control = ConversionControl::default();
        control.stop();
        for format in ["webm", "avi", "mp3", "wav", "flac", "ogg", "aac"] {
            assert!(
                resolve(HardwareAcceleration::Nvidia, format, &control)
                    .unwrap()
                    .is_none()
            );
        }
    }
}
