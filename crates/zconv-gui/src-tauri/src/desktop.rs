use crate::conversion;
use std::sync::atomic::{AtomicBool, Ordering};
static RUSSIAN: AtomicBool = AtomicBool::new(false);
fn text(en: &'static str, ru: &'static str) -> &'static str {
    if RUSSIAN.load(Ordering::Relaxed) {
        ru
    } else {
        en
    }
}
use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_notification::NotificationExt;

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    if app.tray_by_id("zconv").is_none() {
        return Err("System tray is unavailable".to_owned());
    }
    app.get_webview_window("main")
        .ok_or("Main window is unavailable")?
        .hide()
        .map_err(|error| error.to_string())?;
    // Notification delivery depends on the user's desktop notification settings.
    if let Err(error) = app
        .notification()
        .builder()
        .title(text("zconv is in the tray", "zconv свёрнут в трей"))
        .body(text(
            "Use the tray menu to reopen zconv. Active conversions continue in the background.",
            "Откройте zconv через меню трея. Конвертация продолжается в фоне.",
        ))
        .show()
    {
        eprintln!("Could not show tray notification: {error}");
    }
    Ok(())
}

pub fn request_close(app: &AppHandle) {
    if conversion::has_active_conversion() {
        show_window(app);
        let _ = app.emit_to("main", "confirm-close", "hide");
    } else if let Err(error) = hide_to_tray(app.clone()) {
        eprintln!("Could not hide to tray: {error}");
    }
}

pub fn request_quit(app: &AppHandle) {
    if conversion::has_active_conversion() {
        show_window(app);
        let _ = app.emit_to("main", "confirm-close", "quit");
    } else {
        app.exit(0);
    }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    conversion::begin_shutdown();
    std::thread::spawn(move || {
        conversion::wait_for_shutdown();
        app.exit(0);
    });
}

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "show", "Open zconv", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit zconv", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut tray = TrayIconBuilder::with_id("zconv")
        .menu(&menu)
        .tooltip("zconv")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_window(app),
            "quit" => request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[tauri::command]
pub fn set_app_language(app: AppHandle, language: String) -> Result<(), String> {
    if language != "ru" && language != "en" {
        return Err("Unsupported language".to_owned());
    }
    RUSSIAN.store(language == "ru", Ordering::Relaxed);
    let show = MenuItem::with_id(
        &app,
        "show",
        text("Open zconv", "Открыть zconv"),
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let quit = MenuItem::with_id(
        &app,
        "quit",
        text("Quit zconv", "Выйти из zconv"),
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let menu = Menu::with_items(&app, &[&show, &quit]).map_err(|error| error.to_string())?;
    if let Some(tray) = app.tray_by_id("zconv") {
        tray.set_menu(Some(menu))
            .map_err(|error| error.to_string())?;
    }
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_title("zconv")
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
