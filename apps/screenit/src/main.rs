#![windows_subsystem = "windows"]
//! screenIt desktop app: egui UI + global hotkeys + tray icon + control channel.

mod diag;

use screenit_engine::Session;
use screenit_ui_egui::{UiEvent, Waker};
use std::sync::mpsc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder};

fn data_dir() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("screenIt")
}

/// A small camera-ish glyph so the tray entry is recognisable without shipping an asset.
fn tray_icon_image() -> Option<Icon> {
    let n = 32u32;
    let mut rgba = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let r = (dx * dx + dy * dy).sqrt();
            let px = if r < 7.0 {
                [255, 255, 255, 255]
            } else if r < 14.0 {
                [0, 120, 215, 255]
            } else {
                [0, 0, 0, 0]
            };
            rgba.extend_from_slice(&px);
        }
    }
    Icon::from_rgba(rgba, n, n).ok()
}

fn main() {
    // Helper mode: a temporary copy of this exe that installs a downloaded update after the
    // real app has exited, then starts the new version.
    let args: Vec<String> = std::env::args().collect();
    let dir = data_dir();
    diag::init(&dir, &args);
    if let Some((msi, pid)) = screenit_platform::update::apply_request(&args) {
        log::info!("installing update {}", msi.display());
        std::process::exit(screenit_platform::update::apply_update(&msi, pid));
    }
    screenit_platform::window::set_app_user_model_id();
    use screenit_platform::instance::{Instance, acquire};
    let activation = match acquire() {
        Instance::First(a) => a,
        Instance::Existing => {
            log::info!("screenIt is already running; asked it to come forward");
            return;
        }
    };
    let services = screenit_platform::services();
    let mut session = Session::new(services);
    if let Ok(lib) = screenit_library::Library::open(&dir.join("library")) {
        session.library = lib;
    }
    session.default_save_dir = Some(screenit_platform::shell::output_dir());
    session.use_settings_file(dir.join("settings.json"));
    // The Run key is the truth for start-with-Windows (the installer can set it too).
    let on = screenit_platform::autostart::is_enabled_as(screenit_platform::autostart::APP_VALUE);
    if on != session.settings.general.start_with_windows {
        session.settings.general.start_with_windows = on;
    }
    screenit_platform::autostart::refresh(on, session.settings.general.start_minimized);
    session.on_autostart = Some(std::sync::Arc::new(screenit_platform::autostart::set));
    let mut locale_dirs = Vec::new();
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("locales")))
    {
        locale_dirs.push(d);
    }
    locale_dirs.push(dir.join("locales"));
    screenit_i18n::set_dirs(locale_dirs);
    if let Err(e) = screenit_i18n::set_locale(&session.settings.general.language) {
        diag::write("WARN", &format!("translations: {e}"));
    }
    let start_hidden = std::env::args().any(|a| a == screenit_platform::autostart::MINIMIZED_ARG);
    let presets = session.presets.clone();
    log::info!(
        "data in {}, starting the window (hidden: {start_hidden})",
        dir.display()
    );

    let result = screenit_ui_egui::run(session, start_hidden, move |waker: Waker| {
        log::info!("window created");
        let (tx, rx) = mpsc::channel::<UiEvent>();
        let (t, w) = (tx.clone(), waker.clone());
        activation.on_activate(move || {
            let _ = t.send(UiEvent::Show);
            w.wake();
        });

        // Global hotkeys from the presets. Plain Print Screen goes through a low-level keyboard
        // hook instead, so it works even while another capture tool has registered the key.
        let mut keys = Vec::new();
        let mut names = Vec::new();
        let mut print_preset = None;
        for p in &presets {
            let Some(h) = p.hotkey.as_deref() else {
                continue;
            };
            if h.eq_ignore_ascii_case("PrintScreen") {
                print_preset.get_or_insert_with(|| p.name.clone());
            } else if let Ok(hk) = screenit_capture::parse_hotkey(h) {
                keys.push(hk);
                names.push(p.name.clone());
            }
        }
        if let Some(name) = print_preset {
            screenit_platform::window::release_print_screen_from_snipping();
            let (t, w) = (tx.clone(), waker.clone());
            let t = std::sync::Mutex::new(t);
            let hooked = screenit_platform::keyhook::spawn_print_screen_hook(move || {
                if let Ok(t) = t.lock() {
                    let _ = t.send(UiEvent::RunPreset(name.clone()));
                }
                w.wake();
            });
            if !hooked {
                diag::write("WARN", "Print Screen keyboard hook failed");
                let _ = tx.send(UiEvent::Notice(
                    "Print Screen could not be hooked; use the Capture button or tray menu".into(),
                ));
            }
        }
        let (hk_tx, hk_rx) = mpsc::channel::<usize>();
        let w = waker.clone();
        let failed = screenit_platform::hotkeys::spawn(keys, hk_tx, move || w.wake());
        if !failed.is_empty() {
            let taken: Vec<&String> = failed.iter().filter_map(|i| names.get(*i)).collect();
            diag::write("WARN", &format!("hotkeys in use elsewhere: {taken:?}"));
            let _ = tx.send(UiEvent::Notice(format!(
                "Hotkeys in use by another application: {taken:?}"
            )));
        }
        let (t, w) = (tx.clone(), waker.clone());
        std::thread::spawn(move || {
            for id in hk_rx {
                if let Some(name) = names.get(id) {
                    let _ = t.send(UiEvent::RunPreset(name.clone()));
                    w.wake();
                }
            }
        });
        // Control channel.
        let (t, w) = (tx.clone(), waker.clone());
        let server = screenit_automation::start(&dir, move |line| {
            let (rtx, rrx) = mpsc::channel();
            if t.send(UiEvent::Control(line, rtx)).is_err() {
                return r#"{"ok":false,"error":{"code":"closed","message":"app is shutting down"}}"#.into();
            }
            w.wake();
            rrx.recv_timeout(std::time::Duration::from_secs(60))
                .unwrap_or_else(|_| {
                    r#"{"ok":false,"error":{"code":"timeout","message":"UI did not answer"}}"#
                        .into()
                })
        });
        if let Err(e) = &server {
            diag::write("WARN", &format!("control channel disabled: {e}"));
        }

        // Update timer: first look 30 s after start, then hourly. The engine decides whether a
        // check is due (once a day, and only when automatic checks are on).
        let (t, w) = (tx.clone(), waker.clone());
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(30));
            loop {
                if t.send(UiEvent::UpdateTick).is_err() {
                    break;
                }
                w.wake();
                std::thread::sleep(std::time::Duration::from_secs(60 * 60));
            }
        });

        // Tray icon: keep it alive for the life of the process.
        let menu = Menu::new();
        let open = MenuItem::new(screenit_i18n::t("tray.open"), true, None);
        let capture = MenuItem::new(screenit_i18n::t("tray.capture"), true, None);
        let quit = MenuItem::new(screenit_i18n::t("tray.quit"), true, None);
        let _ = menu.append_items(&[&open, &capture, &quit]);
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("screenIt");
        if let Some(icon) = tray_icon_image() {
            builder = builder.with_icon(icon);
        }
        if let Ok(tray) = builder.build() {
            std::mem::forget(tray);
        }
        let (open_id, capture_id, quit_id) =
            (open.id().clone(), capture.id().clone(), quit.id().clone());
        let (t, w) = (tx, waker);
        std::thread::spawn(move || {
            for ev in MenuEvent::receiver() {
                let msg = if ev.id == open_id {
                    UiEvent::Show
                } else if ev.id == capture_id {
                    UiEvent::RunPreset("All-in-One".into())
                } else if ev.id == quit_id {
                    UiEvent::Quit
                } else {
                    continue;
                };
                let _ = t.send(msg);
                w.wake();
            }
        });
        rx
    });
    if let Err(e) = result {
        diag::write("ERROR", &format!("screenIt failed to start: {e}"));
        let details = diag::path().map_or(String::new(), |p| {
            format!("\n\nDetails are in {}", p.display())
        });
        screenit_platform::window::error_box(
            "screenIt",
            &format!("screenIt could not start.\n\n{e}{details}"),
        );
        std::process::exit(1);
    }
    log::info!("exited normally");
}
