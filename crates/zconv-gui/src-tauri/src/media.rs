use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command, time::Duration};

#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct VideoDimensions {
    width: u32,
    height: u32,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaInfo {
    dimensions: Option<VideoDimensions>,
    has_audio: bool,
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    side_data_list: Vec<serde_json::Value>,
    #[serde(default)]
    tags: std::collections::HashMap<String, String>,
}

#[derive(Default, Deserialize)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

fn media_info_for(path: &Path) -> Result<MediaInfo, String> {
    let path = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    if !path.is_file() {
        return Err("Expected a media file".to_owned());
    }
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height:stream_disposition=attached_pic:stream_side_data=rotation:stream_tags=rotate",
            "-of",
            "json",
            "-i",
        ])
        .arg(path);
    let output = zconv_core::process::capture(
        command,
        &Default::default(),
        Duration::from_secs(10),
        64 * 1024,
    )
    .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let probe: Probe = serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    let has_audio = probe
        .streams
        .iter()
        .any(|stream| stream.codec_type.as_deref() == Some("audio"));
    let dimensions = probe
        .streams
        .iter()
        .find(|stream| {
            stream.codec_type.as_deref() == Some("video") && stream.disposition.attached_pic == 0
        })
        .and_then(video_dimensions);
    Ok(MediaInfo {
        dimensions,
        has_audio,
    })
}

fn video_dimensions(stream: &Stream) -> Option<VideoDimensions> {
    let (mut width, mut height) = (stream.width?, stream.height?);
    if width == 0 || height == 0 {
        return None;
    }
    let rotation = stream
        .side_data_list
        .iter()
        .find_map(|data| data.get("rotation").and_then(serde_json::Value::as_f64))
        .or_else(|| {
            stream
                .tags
                .get("rotate")
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0.0);
    // FFmpeg autorotates before applying the profile's scale filter.
    if (rotation.rem_euclid(180.0) - 90.0).abs() < 0.01 {
        std::mem::swap(&mut width, &mut height);
    }
    Some(VideoDimensions { width, height })
}

#[tauri::command]
pub(crate) async fn media_info(path: String) -> Result<MediaInfo, String> {
    tauri::async_runtime::spawn_blocking(move || media_info_for(Path::new(&path)))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_real_video_rotation_and_audio_only_sources() {
        let directory = std::env::temp_dir().join(format!(
            "zconv-dimensions-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(directory.clone());
        let input = directory.join("source with spaces.mp4");
        let rotated = directory.join("portrait.mp4");
        let audio = directory.join("sound.wav");
        let run = |arguments: &[&std::ffi::OsStr]| {
            let output = Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-n"])
                .args(arguments)
                .output()
                .unwrap();
            assert!(output.status.success(), "{:?}", output.stderr);
        };
        run(&[
            "-f".as_ref(),
            "lavfi".as_ref(),
            "-i".as_ref(),
            "testsrc2=size=1280x720:rate=1".as_ref(),
            "-frames:v".as_ref(),
            "1".as_ref(),
            "-c:v".as_ref(),
            "libx264".as_ref(),
            "-preset".as_ref(),
            "ultrafast".as_ref(),
            input.as_os_str(),
        ]);
        run(&[
            "-display_rotation:v:0".as_ref(),
            "90".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-c".as_ref(),
            "copy".as_ref(),
            rotated.as_os_str(),
        ]);
        run(&[
            "-f".as_ref(),
            "lavfi".as_ref(),
            "-i".as_ref(),
            "sine=duration=0.1".as_ref(),
            audio.as_os_str(),
        ]);
        assert_eq!(
            media_info_for(&input).unwrap().dimensions,
            Some(VideoDimensions {
                width: 1280,
                height: 720
            })
        );
        assert_eq!(
            media_info_for(&rotated).unwrap().dimensions,
            Some(VideoDimensions {
                width: 720,
                height: 1280
            })
        );
        assert_eq!(
            media_info_for(&audio).unwrap(),
            MediaInfo {
                dimensions: None,
                has_audio: true
            }
        );
        assert!(!media_info_for(&input).unwrap().has_audio);
        assert!(media_info_for(&directory).is_err());
    }
}
