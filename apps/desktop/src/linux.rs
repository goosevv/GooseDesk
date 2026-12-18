//! Linux preview: GTK/WebKitGTK shell with an in-process Rust/SQLite service.
//! No Windows updater or privileged IPC (including agent launch) is registered.
use goosedesk_server::runtime::{self, LocalService};
use std::{error::Error, io, path::PathBuf, process::Command};
use tauri::{
    WebviewUrl, WebviewWindow, WindowEvent, Wry,
    webview::{DownloadEvent, NewWindowResponse, PermissionResponse, WebviewWindowBuilder},
};
use url::Url;

use crate::nav;

// Own origin preserves per-platform preferences and never enables Windows IPC.
const PORT: u16 = 4321;

fn bundled_web() -> io::Result<PathBuf> {
    // /usr/bin/goosedesk in both the .deb and a test extraction of that package.
    // Never select a candidate UI from the current working directory.
    let exe = std::env::current_exe()?;
    exe.parent()
        .filter(|bin| bin.file_name().is_some_and(|name| name == "bin"))
        .and_then(|bin| bin.parent())
        .map(|usr| usr.join("lib/goosedesk/web"))
        .ok_or_else(|| io::Error::other("GooseDesk UI is unavailable; install the Linux package"))
}

fn open_external(page: &str) {
    // Caller accepts only the fixed releases page or a validated repository.
    let _ = Command::new("xdg-open").arg(page).spawn();
}

fn check_native_ui(window: WebviewWindow<Wry>, handle: tauri::AppHandle<Wry>) {
    std::thread::spawn(move || {
        use std::time::Duration;
        // Run a fixed DOM check on the real window. No remote debugging,
        // screenshot service, arbitrary evaluation flag or native web capability.
        for _ in 0..80 {
            let (tx, rx) = std::sync::mpsc::channel();
            let result = window.eval_with_callback(
                "!!document.querySelector('.desk .sidebar') && !!document.querySelector('.desk .project-head') && !!document.querySelector('.desk .canvas-map')",
                move |json| { let _ = tx.send(json); },
            );
            if result.is_ok()
                && rx
                    .recv_timeout(Duration::from_millis(650))
                    .is_ok_and(|value| value.trim() == "true")
            {
                println!("GooseDesk Linux: WebKitGTK rendered the project workspace");
                handle.exit(0);
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        eprintln!("WebKitGTK did not render the seeded GooseDesk map");
        handle.exit(2);
    });
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let smoke = std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--check-ui");
    if smoke && !std::env::var_os("XDG_DATA_HOME").is_some_and(|v| PathBuf::from(v).is_absolute()) {
        return Err("--check-ui requires an explicitly isolated XDG_DATA_HOME".into());
    }
    let service = LocalService::open(
        PORT,
        runtime::app_data_path()?,
        bundled_web()?,
        runtime::seed_demo(),
    )?;
    let app_url = Url::parse(&service.url())?;
    let allowed = app_url.clone();
    let downloads = app_url.clone();

    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let owner = handle.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = service.serve().await {
                    eprintln!("GooseDesk local service: {error}");
                    owner.exit(1);
                }
            });
            let mut builder =
                WebviewWindowBuilder::new(app, "linux-map", WebviewUrl::External(app_url))
                    .title("GooseDesk")
                    .decorations(true)
                    .resizable(true)
                    .inner_size(1360.0, 900.0)
                    .min_inner_size(720.0, 500.0)
                    .devtools(false)
                    .on_permission_request(|_, _| PermissionResponse::Deny)
                    .on_navigation(move |url| {
                        if nav::is_release(url) {
                            open_external(nav::RELEASES);
                            return false;
                        }
                        nav::nav(url, &allowed)
                    })
                    .on_new_window(|url, _| {
                        if nav::is_release(&url) || nav::is_github_repository(&url) {
                            open_external(url.as_str());
                        }
                        NewWindowResponse::Deny
                    })
                    .on_download(move |_, event| match event {
                        DownloadEvent::Requested { url, .. } => nav::download(&url, &downloads),
                        _ => true,
                    });
            if let Some(icon) = app.default_window_icon().cloned() {
                builder = builder.icon(icon)?;
            }
            let window = builder.build()?;
            let lifecycle = handle.clone();
            window.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed) {
                    lifecycle.exit(0);
                }
            });
            if smoke {
                check_native_ui(window, handle);
            }
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
