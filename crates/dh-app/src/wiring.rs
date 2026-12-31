//! The composition root: the only file naming concrete adapters.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use dh_ports::{Clock, SystemClock};
use dh_store::{prune_dated, read_versioned, write_versioned, RETENTION_DAYS};
use dh_text::{fr, TextKey};
use dh_types::{Channel, ChannelFile, UpdateReady, Version};
use dh_update::{wait_until_noted, UpdateDirs};
use dh_win_system::{clip_to_circle, program_data, start_apply_task, watch_screen};
use serde::{Deserialize, Serialize};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

const PANEL: &str = "panel";
const BUTTON: &str = "button";
const SHORTCUT: &str = "ctrl+alt+a";
const BUTTON_SIZE: f64 = 120.0;
/// The drawn circle's diameter, centred in the button window by the page's style.
const CIRCLE_SIZE: f64 = 96.0;
/// How often deskhelper looks for an update ready to install (D42).
const READY_POLL: Duration = Duration::from_secs(10 * 60);
/// How long deskhelper waits for the Updater to note it before exiting (D42).
const NOTED_WAIT: Duration = Duration::from_secs(60);

fn dirs() -> UpdateDirs {
    UpdateDirs::new(program_data())
}

fn installed() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_else(|_| Version::new(0, 0, 0))
}

/// Writes a panic to the diagnostics, which a program without a console otherwise loses.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "panicked");
        default(info);
    }));
}

/// `%LOCALAPPDATA%\deskhelper\diag\YYYY-MM-DD.log`, pruned after 30 days.
fn init_diagnostics() {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let diag = PathBuf::from(local).join("deskhelper").join("diag");
    let today = SystemClock.today();
    if fs::create_dir_all(&diag).is_err() {
        return;
    }
    let _ = prune_dated(&diag, today, RETENTION_DAYS);
    if let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(diag.join(format!("{today}.log"))) {
        let _ = tracing_subscriber::fmt().with_ansi(false).with_writer(Mutex::new(file)).try_init();
    }
}

pub fn run() {
    init_diagnostics();
    log_panics();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "start");
    let shortcuts = match tauri_plugin_global_shortcut::Builder::new().with_shortcuts([SHORTCUT]) {
        Ok(builder) => builder,
        Err(e) => {
            tracing::error!(error = %e, "the shortcut is refused");
            tauri_plugin_global_shortcut::Builder::new()
        }
    };
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_panel(app)))
        .plugin(
            shortcuts
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        show_panel(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![press_help, about, set_channel, report_view])
        .on_window_event(|window, event| {
            if window.label() == BUTTON {
                match event {
                    WindowEvent::Resized(size) => tracing::info!(?size, "help button resized"),
                    WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        tracing::info!(scale_factor, "help button scale changed")
                    }
                    _ => {}
                }
            }
            // Closing the panel hides it; deskhelper keeps running for the next press.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == PANEL {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| {
            open_windows(app.handle())?;
            let mut tray = TrayIconBuilder::new().tooltip("deskhelper").on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } =
                    event
                {
                    show_panel(tray.app_handle());
                }
            });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            watch_updates(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = result {
        tracing::error!(error = %e, "deskhelper stopped");
    }
}

fn open_windows(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App("index.html".into()))
        .title("deskhelper")
        .inner_size(560.0, 680.0)
        .center()
        .visible(false)
        .build()?;
    let mut button = WebviewWindowBuilder::new(app, BUTTON, WebviewUrl::App("index.html".into()))
        .title(fr(TextKey::HelpButton))
        .initialization_script("window.__DH_VIEW = 'button';")
        .inner_size(BUTTON_SIZE, BUTTON_SIZE)
        .decorations(false)
        .shadow(false)
        .skip_taskbar(true)
        .resizable(false);
    if let Some(spot) = button_spot(app) {
        tracing::info!(screen = ?spot.screen, x = spot.x, y = spot.y, "help button placed");
        button = button.position(spot.x, spot.y);
    }
    // WebView2 refuses a window created always-on-top in a uiAccess process (E_INVALIDARG).
    let window = button.build()?;
    window.set_always_on_top(true)?;
    // An opaque window cut to the circle: on the pilot VM a transparent window was sometimes
    // present and drawn by its page, yet never shown.
    clip_button(&window);
    follow_screen(app.clone(), &window);
    Ok(())
}

/// Where the help button goes: bottom right of the primary screen, above the taskbar, in
/// logical pixels.
struct ButtonSpot {
    screen: tauri::PhysicalSize<u32>,
    x: f64,
    y: f64,
}

fn button_spot(app: &AppHandle) -> Option<ButtonSpot> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
    Some(ButtonSpot {
        screen: *monitor.size(),
        x: size.width - BUTTON_SIZE - 32.0,
        y: size.height - BUTTON_SIZE - 96.0,
    })
}

/// Puts the help button back in its corner when Windows reports a screen change: the pilot
/// VM's stream resizes the screen after sign-in, and a PC can change screens or zoom.
fn follow_screen(app: AppHandle, button: &tauri::WebviewWindow) {
    let (changed, changes) = std::sync::mpsc::channel();
    let watched =
        button.hwnd().map_err(|e| e.to_string()).and_then(|h| watch_screen(h.0, changed).map_err(|e| e.to_string()));
    if let Err(e) = watched {
        tracing::error!(error = %e, "screen changes are not followed");
        return;
    }
    std::thread::spawn(move || {
        while changes.recv().is_ok() {
            // One change can bring several messages.
            while changes.try_recv().is_ok() {}
            let (Some(spot), Some(button)) = (button_spot(&app), app.get_webview_window(BUTTON)) else { continue };
            match button.set_position(tauri::LogicalPosition::new(spot.x, spot.y)) {
                Ok(()) => tracing::info!(screen = ?spot.screen, x = spot.x, y = spot.y, "help button moved"),
                Err(e) => tracing::error!(error = %e, "the help button cannot be moved"),
            }
        }
    });
}

/// Cuts the button window to the drawn circle, centred as the page's style centres it.
fn clip_button(window: &tauri::WebviewWindow) {
    let (Ok(size), Ok(scale), Ok(hwnd)) = (window.inner_size(), window.scale_factor(), window.hwnd()) else {
        tracing::error!("the help button window cannot be measured");
        return;
    };
    let diameter = (CIRCLE_SIZE * scale).round() as i32;
    let left = (size.width as i32 - diameter) / 2;
    let top = (size.height as i32 - diameter) / 2;
    match clip_to_circle(hwnd.0, left, top, diameter) {
        Ok(()) => tracing::info!(?size, left, top, diameter, "help button cut to a circle"),
        Err(e) => tracing::error!(error = %e, "the help button cannot be cut to a circle"),
    }
}

/// What the help button's page sees, sent at start, on every visibility or size change, and
/// every 5 minutes, so a button that does not show can be explained from the diagnostics.
#[derive(Deserialize)]
struct ViewReport {
    why: String,
    visibility: String,
    width: f64,
    height: f64,
    ratio: f64,
    frames: u32,
    button: String,
}

#[tauri::command]
fn report_view(report: ViewReport) {
    let ViewReport { why, visibility, width, height, ratio, frames, button } = report;
    tracing::info!(why, visibility, width, height, ratio, frames, button, "help button view");
}

/// Brings the panel forward with the M1 answer; the guide answers nothing else yet.
fn show_panel(app: &AppHandle) {
    if let Some(panel) = app.get_webview_window(PANEL) {
        let _ = panel.show();
        let _ = panel.unminimize();
        let _ = panel.set_focus();
    }
    if let Err(e) = app.emit_to(PANEL, "caption", fr(TextKey::HelpNotYet)) {
        tracing::error!(error = %e, "caption not sent");
    }
}

#[tauri::command]
fn press_help(app: AppHandle) {
    show_panel(&app);
}

#[derive(Serialize)]
struct About {
    version: &'static str,
    channel: Channel,
}

fn read_channel() -> Channel {
    read_versioned::<ChannelFile>(&dirs().channel()).ok().flatten().map_or(Channel::Group, |f| f.channel)
}

#[tauri::command]
fn about() -> About {
    About { version: env!("CARGO_PKG_VERSION"), channel: read_channel() }
}

#[tauri::command]
fn set_channel(channel: Channel) -> Result<(), String> {
    write_versioned(&dirs().channel(), &ChannelFile::new(channel)).map_err(|e| {
        tracing::error!(error = %e, "channel not written");
        e.to_string()
    })?;
    tracing::info!(?channel, "channel changed");
    Ok(())
}

/// Reads `update-ready.json` at start and every 10 minutes; a newer version starts the
/// apply task and closes deskhelper once the Updater has noted it, so the Updater reopens it
/// (D42).
fn watch_updates(app: AppHandle) {
    std::thread::spawn(move || loop {
        if let Ok(Some(ready)) = read_versioned::<UpdateReady>(&dirs().ready()) {
            if ready.version > installed() {
                let asked = std::time::SystemTime::now();
                match start_apply_task() {
                    Ok(()) if wait_until_noted(&dirs(), asked, NOTED_WAIT, Duration::from_millis(250)) => {
                        tracing::info!(version = %ready.version, "closing for the update");
                        app.exit(0);
                        return;
                    }
                    Ok(()) => tracing::error!("the update task did not note deskhelper, staying open"),
                    Err(e) => tracing::error!(error = %e, "the update task did not start"),
                }
            }
        }
        std::thread::sleep(READY_POLL);
    });
}
