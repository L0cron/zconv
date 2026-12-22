use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
use zconv_core::{
    batch::{BatchJob, BatchResult, TaskStatus},
    process::capture,
};

const RECENT_LIMIT: usize = 100;
static LOG: Mutex<()> = Mutex::new(());

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaFormat {
    #[serde(rename = "name", alias = "format_name")]
    name: Option<String>,
    duration: Option<String>,
    #[serde(rename = "bitRate", alias = "bit_rate")]
    bit_rate: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaStream {
    #[serde(rename = "kind", alias = "codec_type")]
    kind: Option<String>,
    #[serde(rename = "codec", alias = "codec_name")]
    codec: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(rename = "frameRate", alias = "avg_frame_rate")]
    frame_rate: Option<String>,
    #[serde(rename = "sampleRate", alias = "sample_rate")]
    sample_rate: Option<String>,
    channels: Option<u32>,
    #[serde(rename = "bitRate", alias = "bit_rate")]
    bit_rate: Option<String>,
    #[serde(default, skip_serializing)]
    disposition: StreamDisposition,
}

#[derive(Default, Deserialize)]
struct StreamDisposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Default, Deserialize, Serialize)]
struct MediaInfo {
    #[serde(default)]
    format: MediaFormat,
    #[serde(default)]
    streams: Vec<MediaStream>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaFile {
    name: String,
    size_bytes: Option<u64>,
    info: Option<MediaInfo>,
}

impl MediaFile {
    fn read(path: &Path) -> Self {
        Self {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            size_bytes: fs::metadata(path).ok().map(|metadata| metadata.len()),
            info: probe(path),
        }
    }
}

fn probe(path: &Path) -> Option<MediaInfo> {
    let path = path.canonicalize().ok()?;
    let mut command = Command::new("ffprobe");
    command.args([
        "-v", "error", "-of", "json", "-show_entries",
        "format=format_name,duration,bit_rate:stream=codec_type,codec_name,width,height,avg_frame_rate,sample_rate,channels,bit_rate:stream_disposition=attached_pic",
        "-i",
    ]).arg(path);
    let output = capture(
        command,
        &Default::default(),
        Duration::from_secs(2),
        128 * 1024,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let mut info: MediaInfo = serde_json::from_slice(&output.stdout).ok()?;
    info.streams.retain(|stream| match stream.kind.as_deref() {
        Some("video") => stream.disposition.attached_pic == 0,
        Some("audio") => true,
        _ => false,
    });
    Some(info)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryEntry {
    timestamp_ms: u64,
    status: String,
    format: String,
    input: MediaFile,
    output: Option<MediaFile>,
    hardware_encoder: Option<String>,
    elapsed_ms: Option<u64>,
    requested_width: Option<u16>,
    requested_height: Option<u16>,
    requested_fps: Option<u16>,
}

pub(crate) fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?
        .join("conversion-history.jsonl"))
}

pub(crate) fn save(path: &Path, jobs: &[BatchJob], result: &BatchResult) -> io::Result<()> {
    let timestamp_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut serialized = Vec::new();
    for (job, task) in jobs.iter().zip(&result.tasks) {
        let status = match task.status {
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Stopped if task.elapsed_ms.is_some() => "stopped",
            _ => continue,
        };
        let options = job.options.unwrap_or_default();
        let entry = HistoryEntry {
            timestamp_ms,
            status: status.to_owned(),
            format: job.format.clone(),
            input: MediaFile::read(&job.path),
            output: task.output.as_deref().map(MediaFile::read),
            hardware_encoder: task.hardware_encoder.map(str::to_owned),
            elapsed_ms: task.elapsed_ms,
            requested_width: options.max_width,
            requested_height: options.max_height,
            requested_fps: options.frame_rate,
        };
        serde_json::to_writer(&mut serialized, &entry)?;
        serialized.push(b'\n');
    }
    if serialized.is_empty() {
        return Ok(());
    }
    let _guard = LOG.lock().unwrap();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)?;
    if file.metadata()?.len() > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != [b'\n'] {
            file.write_all(b"\n")?;
        }
    }
    file.write_all(&serialized)
}

pub(crate) fn recent(path: &Path) -> io::Result<Vec<HistoryEntry>> {
    let _guard = LOG.lock().unwrap();
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = VecDeque::with_capacity(RECENT_LIMIT);
    for line in BufReader::new(file).lines() {
        let Ok(entry) = serde_json::from_str(&line?) else {
            // An interrupted write should not hide earlier conversions.
            continue;
        };
        if entries.len() == RECENT_LIMIT {
            entries.pop_front();
        }
        entries.push_back(entry);
    }
    Ok(entries.into_iter().rev().collect())
}

#[tauri::command]
pub(crate) async fn conversion_history(app: AppHandle) -> Result<Vec<HistoryEntry>, String> {
    let path = path(&app)?;
    tauri::async_runtime::spawn_blocking(move || recent(&path).map_err(|error| error.to_string()))
        .await
        .map_err(|error| error.to_string())?
}
