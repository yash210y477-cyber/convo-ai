#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[cfg(windows)]
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::keybd_event;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
    SetForegroundWindow, ShowWindow,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};

const SHORTCUT: &str = "Ctrl+Shift+E";
const TRAY_ID: &str = "convo-tray";

fn debug_log(message: &str) {
    if std::env::var_os("CONVO_DEBUG").is_some() {
        if let Ok(mut path) = std::env::temp_dir().into_os_string().into_string() {
            path.push_str("convo-tauri-debug.log");
            if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
                use std::io::Write;
                let _ = writeln!(file, "{message}");
            }
        }
    }
    eprintln!("{message}");
}

#[derive(Clone, Serialize)]
struct FloatingState {
    text: String,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivacyInfo {
    privacy_on: bool,
    shortcut: &'static str,
    shortcut_registered: bool,
}

#[derive(Clone, Serialize)]
struct ReplaceResult {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

struct AppState {
    privacy_on: AtomicBool,
    capturing: AtomicBool,
    floating_focused: AtomicBool,
    target_hwnd: Mutex<isize>,
    floating_state: Mutex<Option<FloatingState>>,
    settings_path: PathBuf,
    shortcut_registered: AtomicBool,
    autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
}

// ---- Settings file (privacy + start with Windows) ----

fn read_settings(path: &Path) -> serde_json::Value {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

fn write_settings(path: &Path, value: &serde_json::Value) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = fs::write(path, text);
    }
}

// ---- Windows helpers: send Ctrl+C / Ctrl+V and focus the target app ----

#[cfg(windows)]
unsafe fn send_ctrl(key: u8) {
    keybd_event(0x11, 0, 0, 0);
    thread::sleep(Duration::from_millis(25));
    keybd_event(key, 0, 0, 0);
    thread::sleep(Duration::from_millis(35));
    keybd_event(key, 0, 2, 0);
    thread::sleep(Duration::from_millis(15));
    keybd_event(0x11, 0, 2, 0);
}

#[cfg(windows)]
unsafe fn focus_window(target: HWND) {
    let fg = GetForegroundWindow();
    let mut pid: u32 = 0;
    let fg_thread = GetWindowThreadProcessId(fg, &mut pid);
    let me = GetCurrentThreadId();
    AttachThreadInput(me, fg_thread, 1);
    ShowWindow(target, 9);
    SetForegroundWindow(target);
    BringWindowToTop(target);
    AttachThreadInput(me, fg_thread, 0);
}

#[cfg(windows)]
fn capture_selection() -> Result<Option<(String, isize)>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    let old_text = clipboard.get_text().ok();
    let _ = clipboard.clear();

    // This runs before the popup opens, so the foreground window is the target app.
    let hwnd = unsafe { GetForegroundWindow() };
    thread::sleep(Duration::from_millis(40));
    unsafe { send_ctrl(0x43) };

    let deadline = Instant::now() + Duration::from_millis(1000);
    let mut text = String::new();
    while Instant::now() < deadline {
        if let Ok(value) = clipboard.get_text() {
            if !value.trim().is_empty() {
                text = value;
                break;
            }
        }
        thread::sleep(Duration::from_millis(35));
    }

    // Put the user's clipboard back. Copy and Replace write to it later if chosen.
    match old_text {
        Some(old) if !old.is_empty() => {
            let _ = clipboard.set_text(old);
        }
        _ => {
            let _ = clipboard.clear();
        }
    }

    if text.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some((text, hwnd as isize)))
}

#[cfg(not(windows))]
fn capture_selection() -> Result<Option<(String, isize)>, String> {
    Err("The floating assistant works on Windows in this version.".to_string())
}

#[cfg(windows)]
fn paste_into(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        let target = hwnd as HWND;
        focus_window(target);
        thread::sleep(Duration::from_millis(140));
        send_ctrl(0x56);
    }
    true
}

#[cfg(not(windows))]
fn paste_into(_hwnd: isize) -> bool {
    false
}

// ---- Window helpers ----

fn create_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Convo AI")
        .inner_size(1100.0, 760.0)
        .min_inner_size(820.0, 560.0)
        .build()
}

fn show_main_window(app: &AppHandle) {
    let win = match app.get_webview_window("main") {
        Some(win) => win,
        None => match create_main_window(app) {
            Ok(win) => win,
            Err(err) => {
                eprintln!("Could not open the main window: {err}");
                return;
            }
        },
    };
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

fn create_floating_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(
        app,
        "floating",
        WebviewUrl::App("index.html#floating".into()),
    )
    .title("Convo AI")
    .inner_size(440.0, 580.0)
    .min_inner_size(380.0, 320.0)
    .decorations(false)
    .resizable(true)
    .maximizable(false)
    .minimizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible(false)
    .build()
}

fn hide_floating(app: &AppHandle) {
    debug_log("hide_floating called");
    if let Some(state) = app.try_state::<AppState>() {
        *state.floating_state.lock().unwrap() = None;
        *state.target_hwnd.lock().unwrap() = 0;
        state.floating_focused.store(false, Ordering::SeqCst);
    }
    let _ = app.emit("floating:reset", ());
    if let Some(win) = app.get_webview_window("floating") {
        // Destroy the popup when it closes. WebView2 keeps memory only while a
        // window is open, so the app stays light between uses.
        debug_log("destroying floating window");
        let _ = win.destroy();
    }
}

#[cfg(windows)]
fn move_near_cursor(win: &tauri::WebviewWindow) {
    let Ok(size) = win.outer_size() else {
        return;
    };
    let w = size.width as i32;
    let h = size.height as i32;
    let margin = 12;

    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return;
        }
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let area = if GetMonitorInfoW(monitor, &mut info) != 0 {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        };

        let mut x = pt.x - w / 2;
        let mut y = pt.y - h - 18;
        if y < area.top + margin {
            y = pt.y + 24;
        }
        x = x.max(area.left + margin).min(area.right - w - margin);
        y = y.max(area.top + margin).min(area.bottom - h - margin);
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(not(windows))]
fn move_near_cursor(_win: &tauri::WebviewWindow) {}

fn show_floating(app: &AppHandle, payload: FloatingState) {
    if let Some(state) = app.try_state::<AppState>() {
        *state.floating_state.lock().unwrap() = Some(payload.clone());
        state.floating_focused.store(false, Ordering::SeqCst);
    }
    let win = match app.get_webview_window("floating") {
        Some(win) => win,
        None => match create_floating_window(app) {
            Ok(win) => win,
            Err(err) => {
                eprintln!("Could not open the popup window: {err}");
                return;
            }
        },
    };
    move_near_cursor(&win);
    let _ = app.emit("floating:state", &payload);
    let _ = win.show();
    let _ = win.set_focus();
}

// Triggered only by the global shortcut. Nothing is read in the background.
fn trigger_floating(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !state.privacy_on.load(Ordering::SeqCst) {
        return;
    }
    if state.capturing.swap(true, Ordering::SeqCst) {
        return;
    }

    // The shortcut was pressed while the popup already has focus. Do not copy again.
    if let Some(win) = app.get_webview_window("floating") {
        if win.is_visible().unwrap_or(false) && win.is_focused().unwrap_or(false) {
            let _ = win.set_focus();
            state.capturing.store(false, Ordering::SeqCst);
            return;
        }
    }

    if !state.privacy_on.load(Ordering::SeqCst) {
        state.capturing.store(false, Ordering::SeqCst);
        return;
    }

    match capture_selection() {
        Ok(Some((text, hwnd))) => {
            if state.privacy_on.load(Ordering::SeqCst) {
                *state.target_hwnd.lock().unwrap() = hwnd;
                show_floating(
                    app,
                    FloatingState {
                        text,
                        error: None,
                    },
                );
            }
        }
        Ok(None) => {
            *state.target_hwnd.lock().unwrap() = 0;
            show_floating(
                app,
                FloatingState {
                    text: String::new(),
                    error: Some(
                        "No text is selected. Select text in another app, then press Ctrl+Shift+E."
                            .to_string(),
                    ),
                },
            );
        }
        Err(err) => {
            eprintln!("Could not read the selected text: {err}");
            *state.target_hwnd.lock().unwrap() = 0;
            show_floating(
                app,
                FloatingState {
                    text: String::new(),
                    error: Some(
                        "Convo AI could not read the selected text. Select it again and press Ctrl+Shift+E."
                            .to_string(),
                    ),
                },
            );
        }
    }

    state.capturing.store(false, Ordering::SeqCst);
}

// ---- Commands called by the page ----

#[tauri::command]
fn privacy_get(state: State<AppState>) -> PrivacyInfo {
    PrivacyInfo {
        privacy_on: state.privacy_on.load(Ordering::SeqCst),
        shortcut: SHORTCUT,
        shortcut_registered: state.shortcut_registered.load(Ordering::SeqCst),
    }
}

#[tauri::command]
fn privacy_set(app: AppHandle, state: State<AppState>, on: bool) -> bool {
    let on = on;
    state.privacy_on.store(on, Ordering::SeqCst);

    let mut data = read_settings(&state.settings_path);
    data["privacyOn"] = serde_json::json!(on);
    write_settings(&state.settings_path, &data);

    if !on {
        debug_log("privacy_set off");
        hide_floating(&app);
    }
    let _ = app.emit("privacy:changed", on);
    on
}

#[tauri::command]
fn floating_ready(state: State<AppState>) -> Option<FloatingState> {
    state.floating_state.lock().unwrap().clone()
}

#[tauri::command]
fn floating_copy(value: String) -> Result<bool, String> {
    if value.trim().is_empty() {
        return Err("There is no suggestion to copy.".to_string());
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    clipboard.set_text(value).map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
fn floating_replace(app: AppHandle, state: State<AppState>, value: String) -> ReplaceResult {
    debug_log("floating_replace command");
    if !state.privacy_on.load(Ordering::SeqCst) {
        return ReplaceResult {
            ok: false,
            error: Some("Privacy is OFF. Turn it on before you use the shortcut.".to_string()),
        };
    }
    if value.trim().is_empty() {
        return ReplaceResult {
            ok: false,
            error: Some("There is no suggestion to replace with.".to_string()),
        };
    }
    let hwnd = *state.target_hwnd.lock().unwrap();
    if hwnd == 0 {
        return ReplaceResult {
            ok: false,
            error: Some("Convo AI lost the target app. Select the text again.".to_string()),
        };
    }

    // The user chose Replace, so the new text goes on the clipboard for Ctrl+V.
    let copied = arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(value))
        .is_ok();
    hide_floating(&app);

    if !copied {
        return ReplaceResult {
            ok: false,
            error: Some(
                "Could not replace the text. The suggestion is on your clipboard. Press Ctrl+V."
                    .to_string(),
            ),
        };
    }

    // Give Windows time to return focus to the target app before Ctrl+V.
    thread::sleep(Duration::from_millis(160));
    thread::spawn(move || {
        if !paste_into(hwnd) {
            eprintln!("Could not paste the suggestion.");
        }
    });

    ReplaceResult {
        ok: true,
        error: None,
    }
}

#[tauri::command]
fn floating_close(app: AppHandle) {
    debug_log("floating_close command");
    hide_floating(&app);
}

// ---- Main ----

fn main() {
    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyE);
    let shortcut_for_handler = shortcut.clone();

    let builder = tauri::Builder::default()
        // Starting the app again opens the main window of the running copy.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(move |app| {
            let handle = app.handle().clone();

            // Settings: privacy and start with Windows.
            let config_dir = app.path().app_config_dir()?;
            let settings_path = config_dir.join("settings.json");
            let data = read_settings(&settings_path);
            let privacy_on = data
                .get("privacyOn")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let auto_start = data
                .get("autoStart")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            app.manage(AppState {
                privacy_on: AtomicBool::new(privacy_on),
                capturing: AtomicBool::new(false),
                floating_focused: AtomicBool::new(false),
                target_hwnd: Mutex::new(0),
                floating_state: Mutex::new(None),
                settings_path: settings_path.clone(),
                shortcut_registered: AtomicBool::new(false),
                autostart_item: Mutex::new(None),
            });

            // Keep the Windows startup entry in sync with the saved choice.
            let autolaunch = app.autolaunch();
            if auto_start {
                let _ = autolaunch.enable();
            } else {
                let _ = autolaunch.disable();
            }

            // Windows are created only when needed (popup on shortcut, main on tray click),
            // so the tray idle state uses almost no memory.
            // `--window` opens the main window at start.
            if std::env::args().any(|a| a == "--window") {
                show_main_window(&handle);
            }

            // Global shortcut: Ctrl+Shift+E.
            let shortcut_handle = handle.clone();
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |_app, sc, event| {
                        if sc == &shortcut_for_handler && event.state() == ShortcutState::Pressed {
                            let app_handle = shortcut_handle.clone();
                            thread::spawn(move || trigger_floating(&app_handle));
                        }
                    })
                    .build(),
            )?;
            let registered = app.global_shortcut().register(shortcut).is_ok();
            app.state::<AppState>()
                .shortcut_registered
                .store(registered, Ordering::SeqCst);
            if !registered {
                eprintln!("Could not register the {SHORTCUT} shortcut. Another app may use it.");
            }

            // Tray menu.
            let open_item = MenuItem::with_id(app, "open", "Open Convo AI", true, None::<&str>)?;
            let autostart_item = CheckMenuItem::with_id(
                app,
                "autostart",
                "Start with Windows",
                true,
                autolaunch.is_enabled().unwrap_or(auto_start),
                None::<&str>,
            )?;
            let shortcut_item = MenuItem::with_id(
                app,
                "shortcut",
                format!("Shortcut: {SHORTCUT} (select text, then press)"),
                false,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Convo AI", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open_item,
                    &PredefinedMenuItem::separator(app)?,
                    &autostart_item,
                    &shortcut_item,
                    &PredefinedMenuItem::separator(app)?,
                    &quit_item,
                ],
            )?;
            *app.state::<AppState>().autostart_item.lock().unwrap() = Some(autostart_item);

            let mut tray = TrayIconBuilder::with_id(TRAY_ID)
                .tooltip(format!(
                    "Convo AI is running. Select text in any app and press {SHORTCUT}."
                ))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
                    "autostart" => {
                        let state = app.state::<AppState>();
                        let now_on = state
                            .autostart_item
                            .lock()
                            .unwrap()
                            .as_ref()
                            .and_then(|item| item.is_checked().ok())
                            .unwrap_or(false);
                        let mut data = read_settings(&state.settings_path);
                        data["autoStart"] = serde_json::json!(now_on);
                        write_settings(&state.settings_path, &data);
                        let autolaunch = app.autolaunch();
                        if now_on {
                            let _ = autolaunch.enable();
                        } else {
                            let _ = autolaunch.disable();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // Closing the main window keeps the app in the tray, so the shortcut still works.
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            tauri::WindowEvent::Focused(true) if window.label() == "floating" => {
                debug_log("floating focused=true");
                window
                    .app_handle()
                    .state::<AppState>()
                    .floating_focused
                    .store(true, Ordering::SeqCst);
            }
            tauri::WindowEvent::Focused(false) if window.label() == "floating" => {
                debug_log("floating focused=false");
                // A small assistant window should not stay open while the user works elsewhere.
                // Ignore the focus event that comes while the new window is still starting.
                let app = window.app_handle().clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(120));
                    let state = app.state::<AppState>();
                    if !state.floating_focused.load(Ordering::SeqCst) {
                        debug_log("blur ignored: never focused");
                        return;
                    }
                    if let Some(win) = app.get_webview_window("floating") {
                        let visible = win.is_visible().unwrap_or(false);
                        let focused = win.is_focused().unwrap_or(false);
                        debug_log(&format!("blur check: visible={visible} focused={focused}"));
                        if visible && !focused {
                            hide_floating(&app);
                        }
                    }
                });
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            privacy_get,
            privacy_set,
            floating_ready,
            floating_copy,
            floating_replace,
            floating_close
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(err) => {
            eprintln!("Could not start Convo AI: {err}");
            return;
        }
    };

    // Keep running in the tray when no window is open.
    app.run(|_app, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
