// VeloxMeter Tauri entry point.
//
// Startup sequence (per spec):
//   1. Load persisted config (credentials + execution mode + refresh interval).
//   2. Start the axum HTTP server on a random localhost port, backed by a
//      UsageCache that auto-refreshes in the background.
//   3. Open the Tauri window; its webview loads http://localhost:{PORT}.
//   4. Show a system tray icon (show window / refresh now / open browser / quit).
//
// No Tauri `invoke` commands are registered — the frontend talks to the
// backend exclusively over the local HTTP API.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod server;

use server::{bind_listener, build_router, run_server, AppState};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};
use veloxmeter_core::cache::UsageCache;
use veloxmeter_core::config::AppConfig;

#[tokio::main]
async fn main() {
    // Load config; credentials are applied to the environment.
    let mut config = AppConfig::load();
    config.apply_to_env();
    maybe_apply_env_mode(&mut config);

    let cache: std::sync::Arc<UsageCache> = UsageCache::new(config);

    let state = AppState {
        cache: cache.clone(),
    };

    let listener = match bind_listener().await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("failed to bind HTTP server: {e}");
            std::process::exit(1);
        }
    };
    let addr = listener
        .local_addr()
        .expect("bound listener has an address");
    let port = addr.port();
    let url = format!("http://localhost:{port}");

    let router = build_router(state.clone());

    tokio::spawn(async move {
        if let Err(e) = run_server(router, listener).await {
            eprintln!("HTTP server error: {e}");
        }
    });

    println!("VeloxMeter HTTP server listening on {url}");

    tauri::Builder::default()
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let window_icon =
                tauri::image::Image::from_bytes(include_bytes!("../icons/128x128.png"))?;
            if let Some(w) = app.get_webview_window("main") {
                w.set_icon(window_icon)?;
                // Point the webview at the local HTTP server (which serves both
                // the API and the static WebUI). The config's `frontendDist` is
                // only used as a fallback; we always load over HTTP so the
                // frontend can reach `/api/*` on the same origin.
                let _ = w.navigate(url.parse().expect("valid url"));
            } else {
                eprintln!("main window not found");
            }

            let show = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
            let refresh = MenuItem::with_id(app, "refresh", "立即刷新", true, None::<&str>)?;
            let open_browser =
                MenuItem::with_id(app, "open_browser", "打开浏览器", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &refresh, &open_browser, &quit])?;
            let tray_icon =
                tauri::image::Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;

            let _tray = TrayIconBuilder::with_id("veloxmeter-tray")
                .icon(tray_icon)
                .tooltip("VeloxMeter")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "show" => show_window(app),
                    "refresh" => {
                        cache.trigger_refresh();
                        show_window(app);
                    }
                    "open_browser" => {
                        let _ = open::that(&url);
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
                        show_window(tray.app_handle());
                    }
                })
                .build(app)?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Show + focus the main window if present.
fn show_window(app: &impl Manager<tauri::Wry>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Override the config execution mode from the `VELOMETER_EXECUTION_MODE`
/// environment variable (e.g. "proxy" / "ssh"), for quick local testing.
fn maybe_apply_env_mode(config: &mut AppConfig) {
    if let Ok(mode) = std::env::var("VELOMETER_EXECUTION_MODE") {
        match mode.to_ascii_lowercase().as_str() {
            "local" => config.execution_mode = veloxmeter_core::usage::ExecutionMode::Local,
            "proxy" => {
                config.execution_mode = veloxmeter_core::usage::ExecutionMode::Proxy {
                    url: std::env::var("VELOMETER_PROXY_URL").unwrap_or_default(),
                    auth_type: None,
                    auth_value: None,
                };
            }
            "ssh" => {
                config.execution_mode = veloxmeter_core::usage::ExecutionMode::Ssh {
                    host: std::env::var("VELOMETER_SSH_HOST").unwrap_or_default(),
                    port: std::env::var("VELOMETER_SSH_PORT")
                        .ok()
                        .and_then(|p| p.parse().ok())
                        .unwrap_or(22),
                    user: std::env::var("VELOMETER_SSH_USER").unwrap_or_default(),
                    auth_type: "password".to_string(),
                    auth_value: std::env::var("VELOMETER_SSH_PASSWORD").ok(),
                };
            }
            _ => {}
        }
    }
}

// `open` crate is a convenient cross-platform opener; re-declare a tiny helper
// to avoid an extra dependency.
mod open {
    pub fn that(url: &str) -> std::io::Result<()> {
        #[cfg(target_os = "windows")]
        return std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map(|_| ());
        #[cfg(target_os = "macos")]
        return std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ());
        #[cfg(target_os = "linux")]
        return std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ());
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            let _ = url;
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "open unsupported on this platform",
            ))
        }
    }
}
