use serde::Serialize;
use std::process::Command;
use zconv_core::encoding::{EncodingOptions, GlobalEncodingOptions};
use zconv_core::output::OutputOptions;

#[derive(Serialize)]
pub struct FfmpegStatus {
    ffmpeg: Option<String>,
    ffprobe: Option<String>,
}

fn version(program: &str) -> Option<String> {
    let output = Command::new(program).arg("-version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .to_owned();
    Some(line.split_whitespace().nth(2).unwrap_or(&line).to_owned())
}

#[tauri::command]
pub async fn ffmpeg_status() -> Result<FfmpegStatus, String> {
    tauri::async_runtime::spawn_blocking(|| FfmpegStatus {
        ffmpeg: version("ffmpeg"),
        ffprobe: version("ffprobe"),
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn validate_output_options(
    options: OutputOptions,
    encoding_options: Option<EncodingOptions>,
    parallel_jobs: Option<usize>,
    global_options: Option<GlobalEncodingOptions>,
) -> Result<(), String> {
    if parallel_jobs.is_some_and(|jobs| !(1..=8).contains(&jobs)) {
        return Err("Select between 1 and 8 parallel jobs".to_owned());
    }
    if let Some(encoding) = encoding_options {
        encoding.validate().map_err(|error| error.to_string())?;
    }
    if let Some(global) = global_options {
        global.validate().map_err(|error| error.to_string())?;
    }
    options.validate().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn hardware_status(
    refresh: Option<bool>,
) -> Result<Vec<zconv_core::hardware::HardwareStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        zconv_core::hardware::detect_hardware(&Default::default(), refresh.unwrap_or(false))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
