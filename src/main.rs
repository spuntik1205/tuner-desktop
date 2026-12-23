// Release builds on Windows must not open a console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
mod auth_window;
mod desktop;
mod discord_rpc;
mod downloads;
mod instance;
mod lastfm;
mod lyrics;
mod media_keys;
mod model;
mod session;
mod storage;
mod translate;
mod tray;
mod ui;
mod updater;
mod ytm;

use app::TunerApp;
use iced::{window, Size};

fn load_app_icon() -> Option<window::Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    let resized = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    window::icon::from_rgba(rgba.into_raw(), 256, 256).ok()
}

pub fn main_window_settings() -> window::Settings {
    #[allow(unused_mut)]
    let mut win_settings = window::Settings {
        size: Size::new(1260.0, 820.0),
        min_size: Some(Size::new(780.0, 520.0)),
        resizable: true,
        position: window::Position::Centered,
        decorations: !cfg!(target_os = "linux"),
        transparent: cfg!(target_os = "linux"),
        icon: load_app_icon(),
        // Closing the window may only hide it; see `close_main_window`.
        exit_on_close_request: false,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        win_settings.platform_specific.application_id = "tuner".to_string();
    }
    win_settings
}

pub fn popup_window_settings() -> window::Settings {
    #[allow(unused_mut)]
    let mut win_settings = window::Settings {
        size: Size::new(400.0, 168.0),
        min_size: Some(Size::new(340.0, 148.0)),
        max_size: Some(Size::new(560.0, 220.0)),
        resizable: true,
        position: window::Position::Centered,
        decorations: false,
        transparent: cfg!(target_os = "linux"),
        level: window::Level::AlwaysOnTop,
        icon: load_app_icon(),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        win_settings.platform_specific.application_id = "tuner-mini".to_string();
    }
    win_settings
}

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_auth_window = args
        .iter()
        .any(|a| a == "--auth-window" || a == "--auth-window-fresh");
    if is_auth_window {
        let fresh = args.iter().any(|a| a == "--auth-window-fresh");
        let paths = storage::AppPaths::detect();
        if let Err(err) = auth_window::run_auth_window(paths.webview_profile_dir(), fresh) {
            eprintln!("TUNER_AUTH_ERROR:{err:#}");
            std::process::exit(1);
        }
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("tuner=info,warn")),
        )
        .init();

    let paths = storage::AppPaths::detect();
    if !instance::acquire(&paths.cache_dir) {
        // Another copy is running and now shows its window.
        return Ok(());
    }

    let initial_settings = storage::load_settings(&paths);
    let initial_font = ui::theme::resolve_ui_font(&initial_settings.ui_font);

    iced::daemon(TunerApp::boot, TunerApp::update, TunerApp::view)
        .title(TunerApp::title)
        .theme(TunerApp::theme)
        .style(TunerApp::style)
        .subscription(TunerApp::subscription)
        .default_font(initial_font)
        .antialiasing(true)
        .run()
}
