mod settings;
use settings::{ffmpeg_status, hardware_status, validate_output_options};
mod desktop;
use desktop::{hide_to_tray, quit_app, set_app_language};
use tauri::Manager;
mod conversion;
use conversion::{convert_batch, set_conversion_paused, stop_conversion};
mod history;
use history::conversion_history;
mod media;
use media::media_dimensions;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
async fn media_thumbnail(path: String) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
        if !path.is_file() {
            return Err("Expected a media file".to_owned());
        }
        let mut command = std::process::Command::new("ffmpeg");
        command
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                "1",
                "-filter_threads",
                "1",
                "-i",
            ])
            .arg(path)
            .args([
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-vf",
                "scale=160:90:force_original_aspect_ratio=decrease",
                "-threads",
                "1",
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "pipe:1",
            ]);
        let output = zconv_core::process::capture(
            command,
            &Default::default(),
            std::time::Duration::from_secs(15),
            2 * 1024 * 1024,
        )
        .map_err(|error| error.to_string())?;
        if output.status.success() && !output.stdout.is_empty() {
            Ok(output.stdout)
        } else {
            Err(format!(
                "Preview unavailable: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(desktop::setup)
        .invoke_handler(tauri::generate_handler![
            greet,
            media_thumbnail,
            media_dimensions,
            convert_batch,
            conversion_history,
            set_conversion_paused,
            stop_conversion,
            set_app_language,
            hide_to_tray,
            quit_app,
            ffmpeg_status,
            hardware_status,
            validate_output_options
        ])
        .on_page_load(|_, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                conversion::stop_on_reload();
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                desktop::request_close(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                    desktop::request_quit(app);
                } else if conversion::begin_shutdown() {
                    api.prevent_exit();
                    let app = app.clone();
                    std::thread::spawn(move || {
                        conversion::wait_for_shutdown();
                        app.exit(code.unwrap_or(0));
                    });
                }
            }
        });
}
