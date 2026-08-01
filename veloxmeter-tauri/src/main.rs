// VeloxMeter Tauri entry point.
//
// Startup sequence (per spec):
//   1. Start the axum HTTP server on a random localhost port.
//   2. Open the Tauri window; its webview loads http://localhost:{PORT}.
//   3. Show a system tray icon (show window / open browser / quit).
//
// No Tauri `invoke` commands are registered — the frontend talks to the
// backend exclusively over the local HTTP API.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod server;

use server::{AppState, bind_free_addr, load_persisted_credentials, router_with_static, run_server};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

#[tokio::main]
async fn main() {
    // Resolve the WebUI build output path (relative to the executable / project).
    let web_root = resolve_web_root();

    let state = AppState::new(web_root.clone());

    // Load persisted credentials into env + in-memory store before serving.
    load_persisted_credentials(&state).await;

    // Bind a free port, then build the router.
    let addr = match bind_free_addr().await {
        Ok(a) => a,
        Err(e) => {
            eprintln!("failed to bind HTTP server: {e}");
            std::process::exit(1);
        }
    };
    let port = addr.port();
    let url = format!("http://localhost:{port}");

    let router = match web_root {
        Some(root) => router_with_static(state.clone(), root),
        None => server::build_router(state.clone()),
    };

    // Spawn the axum server on a background task.
    tokio::spawn(async move {
        if let Err(e) = run_server(router, addr).await {
            eprintln!("HTTP server error: {e}");
        }
    });

    println!("VeloxMeter HTTP server listening on {url}");

    tauri::Builder::default()
        .setup(move |app| {
            // The window's URL is configured via `devUrl`/`frontendDist` in
            // tauri.conf.json, which already points the webview at the local
            // server. Just confirm the window exists.
            if app.get_webview_window("main").is_none() {
                eprintln!("main window not found");
            }

            // Build the system tray with a context menu.
            let show = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
            let open_browser =
                MenuItem::with_id(app, "open_browser", "打开浏览器", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &open_browser, &quit])?;

            let _tray = TrayIconBuilder::with_id("veloxmeter-tray")
                .tooltip("VeloxMeter")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "open_browser" => {
                        let _ = open::that(&url);
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Resolve the WebUI build directory: `dist/` next to the executable or in the
/// project root (for `cargo run`).
fn resolve_web_root() -> Option<String> {
    let candidates = [
        "dist".to_string(),
        "../veloxmeter-tauri/dist".to_string(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/dist").to_string(),
    ];
    candidates
        .into_iter()
        .find(|p| std::path::Path::new(p).join("index.html").exists())
}

// `open` crate is a convenient cross-platform opener; re-declare a tiny helper
// to avoid an extra dependency. Windows uses `cmd /C start`, etc.
mod open {
    pub fn that(url: &str) -> std::io::Result<()> {
        #[cfg(target_os = "windows")]
        return std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn().map(|_| ());
        #[cfg(target_os = "macos")]
        return std::process::Command::new("open").arg(url).spawn().map(|_| ());
        #[cfg(target_os = "linux")]
        return std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ());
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
