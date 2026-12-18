//! Native macOS shell: WKWebView and the Rust/SQLite server share one process.
//! No Windows updater, child agent, keychain credential or shell IPC is exposed.
use goosedesk_server::runtime::{self, LocalService};
use std::{error::Error, io, path::PathBuf, process::Command};
use tauri::{
    WebviewUrl, WindowEvent,
    webview::{DownloadEvent, NewWindowResponse, PermissionResponse, WebviewWindowBuilder},
};
use url::Url;

use crate::nav;

// Fixed origin preserves WKWebView's per-origin preferences between launches.
// Never share an origin with Windows-only app commands.
const PORT: u16 = 4320;

fn bundled_web() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let contents = exe
        .parent()
        .filter(|p| p.file_name().is_some_and(|v| v == "MacOS"))
        .and_then(|p| p.parent())
        .filter(|p| p.file_name().is_some_and(|v| v == "Contents"))
        .ok_or_else(|| io::Error::other("Open GooseDesk.app, not its raw executable"))?;
    Ok(contents.join("Resources/web"))
}

pub fn error_dialog(message: &str) {
    // Never interpolate diagnostic text into AppleScript code.
    let _ = Command::new("/usr/bin/osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "display alert \"GooseDesk\" message (item 1 of argv) as critical",
            "-e",
            "end run",
            "--",
            message,
        ])
        .status();
}

fn open_external(page: &str) {
    let _ = Command::new("/usr/bin/open").arg(page).spawn();
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let smoke = std::env::args_os()
        .nth(1)
        .is_some_and(|v| v == "--check-ui");
    if smoke && std::env::var_os("GOOSEDESK_DB_PATH").is_none() {
        return Err("--check-ui requires an explicitly isolated GOOSEDESK_DB_PATH".into());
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
        .manage(crate::unix_review::Native::for_run(smoke))
        .manage(crate::export_save::ExportSave::for_run(smoke))
        .invoke_handler(tauri::generate_handler![
            crate::export_save::save_export_file,
            crate::unix_review::codex_open_review,
            crate::unix_review::claude_open_review,
            crate::unix_review::codex_review,
            crate::unix_review::codex_pick_folder,
            crate::unix_review::codex_prepare_desktop,
            crate::unix_review::codex_start_desktop,
            crate::unix_review::codex_cancel,
        ])
        .setup(move |app| {
            let owner = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = service.serve().await {
                    eprintln!("GooseDesk local service: {error}");
                    owner.exit(1);
                }
            });
            let window = WebviewWindowBuilder::new(app, "mac-map", WebviewUrl::External(app_url))
                .title("GooseDesk")
                .decorations(true)
                .resizable(true)
                .inner_size(1360.0, 900.0)
                .min_inner_size(720.0, 500.0)
                .initialization_script(crate::unix_review::MARKER)
                .initialization_script(crate::export_save::MARKER)
                .devtools(false)
                .disable_drag_drop_handler()
                .on_permission_request(|_, _| PermissionResponse::Deny)
                .on_navigation(move |url| {
                    if nav::is_release(url) {
                        if !smoke {
                            open_external(nav::RELEASES);
                        }
                        return false;
                    }
                    nav::nav(url, &allowed)
                })
                .on_new_window(move |url, _| {
                    if nav::is_release(&url) || nav::is_github_repository(&url) {
                        if !smoke {
                            open_external(url.as_str());
                        }
                    }
                    NewWindowResponse::Deny
                })
                .on_download(move |_, event| match event {
                    DownloadEvent::Requested { url, .. } => nav::download(&url, &downloads),
                    _ => true,
                })
                .build()?;
            window.center()?;
            // Closing the only document window also releases the loopback
            // listener. Cmd+Q uses Tauri's standard macOS application menu.
            let app_handle = app.handle().clone();
            let lifecycle = app_handle.clone();
            window.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed) {
                    lifecycle.exit(0);
                }
            });
            if smoke {
                crate::unix_ui_smoke::run(window, app_handle, "GooseDesk macOS: WKWebView");
            }
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
