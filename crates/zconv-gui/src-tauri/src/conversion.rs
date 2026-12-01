use std::sync::{Condvar, Mutex};
use tauri::ipc::Channel;
use zconv_core::{
    batch::{self, BatchJob as ConversionInput, BatchProgress as ConversionProgress, BatchResult},
    control::ConversionControl,
    encoding::{EncodingOptions, GlobalEncodingOptions},
    output::OutputOptions,
};

struct ConversionSession {
    active: Option<ConversionControl>,
    generation: u64,
    closing: bool,
}
static SESSION: Mutex<ConversionSession> = Mutex::new(ConversionSession {
    active: None,
    generation: 0,
    closing: false,
});
static BATCH_FINISHED: Condvar = Condvar::new();

struct ActiveBatch;
impl Drop for ActiveBatch {
    fn drop(&mut self) {
        SESSION.lock().unwrap().active = None;
        BATCH_FINISHED.notify_all();
    }
}

fn register_batch(generation: u64) -> Result<(ConversionControl, ActiveBatch), String> {
    let mut session = SESSION.lock().unwrap();
    if session.closing || generation != session.generation {
        return Err("The app reloaded or is closing".to_owned());
    }
    if session.active.is_some() {
        return Err("A conversion is already running".to_owned());
    }
    let control = ConversionControl::default();
    session.active = Some(control.clone());
    Ok((control, ActiveBatch))
}

pub fn has_active_conversion() -> bool {
    SESSION.lock().unwrap().active.is_some()
}

pub fn stop_on_reload() {
    let mut session = SESSION.lock().unwrap();
    session.generation = session.generation.wrapping_add(1);
    if let Some(control) = &session.active {
        control.stop();
    }
}

/// Returns whether exit must wait for FFmpeg termination and partial-file cleanup.
pub fn begin_shutdown() -> bool {
    let mut session = SESSION.lock().unwrap();
    session.closing = true;
    session.generation = session.generation.wrapping_add(1);
    if let Some(control) = &session.active {
        control.stop();
    }
    session.active.is_some()
}

pub fn wait_for_shutdown() {
    let mut session = SESSION.lock().unwrap();
    while session.active.is_some() {
        session = BATCH_FINISHED.wait(session).unwrap();
    }
}

#[tauri::command]
pub fn set_conversion_paused(paused: bool) -> Result<(), String> {
    let session = SESSION.lock().unwrap();
    session
        .active
        .as_ref()
        .ok_or("No conversion is running")?
        .set_paused(paused);
    Ok(())
}

#[tauri::command]
pub fn stop_conversion() -> Result<(), String> {
    let session = SESSION.lock().unwrap();
    session
        .active
        .as_ref()
        .ok_or("No conversion is running")?
        .stop();
    Ok(())
}

fn configure_global_options(
    files: &mut [ConversionInput],
    defaults: &mut EncodingOptions,
    global: &GlobalEncodingOptions,
) -> Result<(), String> {
    global.validate().map_err(|error| error.to_string())?;
    defaults.preset = Default::default();
    defaults.quality = Default::default();
    global.apply_to(defaults);
    for file in files {
        let options = file.options.get_or_insert(*defaults);
        options.preset = defaults.preset;
        options.quality = defaults.quality;
        global.apply_to(options);
    }
    Ok(())
}

#[tauri::command]
pub async fn convert_batch(
    mut files: Vec<ConversionInput>,
    options: Option<EncodingOptions>,
    output_options: Option<OutputOptions>,
    parallel_jobs: Option<usize>,
    global_options: Option<GlobalEncodingOptions>,
    on_progress: Channel<ConversionProgress>,
) -> Result<BatchResult, String> {
    let mut defaults = options.unwrap_or_default();
    let global = global_options.unwrap_or(GlobalEncodingOptions {
        hardware: defaults.hardware,
        threads: defaults.threads,
        audio_bitrate: defaults.audio_bitrate,
    });
    configure_global_options(&mut files, &mut defaults, &global)?;
    let generation = SESSION.lock().unwrap().generation;
    tauri::async_runtime::spawn_blocking(move || {
        let (control, _guard) = register_batch(generation)?;
        batch::convert_batch(
            &files,
            &defaults,
            &output_options.unwrap_or_default(),
            parallel_jobs.unwrap_or(1),
            &control,
            |event| {
                let _ = on_progress.send(event);
            },
        )
        .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    static SESSION_TEST: Mutex<()> = Mutex::new(());

    #[test]
    fn reload_and_close_stop_active_batches_and_reject_old_work() {
        let _test_guard = SESSION_TEST.lock().unwrap();
        use std::{sync::mpsc, thread, time::Duration};
        let old_generation = SESSION.lock().unwrap().generation;
        let (control, guard) = register_batch(old_generation).unwrap();
        control.set_paused(true);
        stop_on_reload();
        assert!(control.is_stopped());
        assert!(register_batch(old_generation).is_err());

        let (sender, receiver) = mpsc::channel();
        let waiter = thread::spawn(move || {
            wait_for_shutdown();
            sender.send(()).unwrap();
        });
        assert!(receiver.recv_timeout(Duration::from_millis(50)).is_err());
        drop(guard);
        receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        waiter.join().unwrap();

        let new_generation = SESSION.lock().unwrap().generation;
        let (control, guard) = register_batch(new_generation).unwrap();
        assert!(begin_shutdown());
        assert!(control.is_stopped());
        drop(guard);
        let generation = SESSION.lock().unwrap().generation;
        assert!(register_batch(generation).is_err());
        SESSION.lock().unwrap().closing = false;
    }

    #[test]
    fn batch_failure_preserves_completed_output_paths() {
        use std::{
            fs,
            process::Command,
            time::{SystemTime, UNIX_EPOCH},
        };
        let _test_guard = SESSION_TEST.lock().unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("zconv-batch-{}-{unique}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(directory.clone());
        let input = directory.join("sample.wav");
        assert!(
            Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=0.1"])
                .arg(&input)
                .status()
                .unwrap()
                .success()
        );
        let invalid = directory.join("broken.wav");
        fs::write(&invalid, "not media").unwrap();
        let files = vec![input.clone(), invalid]
            .into_iter()
            .map(|path| ConversionInput {
                path,
                format: "mp3".to_owned(),
                options: None,
            })
            .collect();
        let result = tauri::async_runtime::block_on(convert_batch(
            files,
            None,
            None,
            None,
            None,
            Channel::new(|_| Ok(())),
        ))
        .unwrap();
        assert!(!result.stopped);
        assert!(result.error.unwrap().contains("broken.wav"));
        assert_eq!(result.outputs, vec![directory.join("sample_converted.mp3")]);
        assert!(result.outputs[0].is_file());
        assert!(!directory.join("broken_converted.mp3").exists());

        // A validation error in the second file must not mark the first as completed.
        let current = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = current.clone();
        let completed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
        let observed_completed = completed.clone();
        let channel = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(json) = body {
                let event: serde_json::Value = serde_json::from_str(&json).unwrap();
                observed.store(
                    event["current"].as_u64().unwrap() as usize,
                    std::sync::atomic::Ordering::Relaxed,
                );
                observed_completed.store(
                    event["completed"].as_u64().unwrap() as usize,
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            Ok(())
        });
        let files = vec![input, directory.join("missing.wav")]
            .into_iter()
            .map(|path| ConversionInput {
                path,
                format: "mp3".to_owned(),
                options: None,
            })
            .collect();
        let result =
            tauri::async_runtime::block_on(convert_batch(files, None, None, None, None, channel))
                .unwrap();
        assert!(result.outputs.is_empty());
        assert!(result.error.unwrap().contains("missing.wav"));
        assert_eq!(current.load(std::sync::atomic::Ordering::Relaxed), 2);
        assert_eq!(completed.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert!(!directory.join("sample_converted_1.mp3").exists());
    }
}

#[cfg(test)]
mod global_option_tests {
    use super::*;
    use zconv_core::{
        encoding::{Quality, SpeedPreset},
        hardware::HardwareAcceleration,
    };
    #[test]
    fn global_device_and_threads_override_legacy_per_file_values() {
        let mut files = vec![
            ConversionInput {
                path: "/first.mp4".into(),
                format: "mp4".to_owned(),
                options: Some(EncodingOptions {
                    hardware: HardwareAcceleration::Nvidia,
                    threads: Some(1),
                    max_width: Some(1280),
                    max_height: Some(720),
                    frame_rate: Some(60),
                    preset: SpeedPreset::Slow,
                    quality: Quality::High,
                    ..Default::default()
                }),
            },
            ConversionInput {
                path: "/second.mp4".into(),
                format: "mp4".to_owned(),
                options: Some(EncodingOptions {
                    hardware: HardwareAcceleration::Apple,
                    threads: Some(64),
                    frame_rate: Some(24),
                    ..Default::default()
                }),
            },
        ];
        let mut defaults = EncodingOptions::default();
        let global = GlobalEncodingOptions {
            hardware: HardwareAcceleration::Intel,
            threads: Some(4),
            audio_bitrate: Some(192),
        };
        configure_global_options(&mut files, &mut defaults, &global).unwrap();
        for file in &files {
            let options = file.options.unwrap();
            assert_eq!(options.hardware, HardwareAcceleration::Intel);
            assert_eq!(options.threads, Some(4));
            assert_eq!(options.audio_bitrate, Some(192));
            assert!(matches!(options.preset, SpeedPreset::Fast));
            assert!(matches!(options.quality, Quality::Standard));
        }
        assert_eq!(files[0].options.unwrap().max_width, Some(1280));
        assert_eq!(files[0].options.unwrap().frame_rate, Some(60));
        assert_eq!(files[1].options.unwrap().frame_rate, Some(24));
    }
}
