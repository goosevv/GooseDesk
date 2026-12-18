use std::error::Error;
use std::ptr::{null, null_mut};

use goosedesk_server::runtime::LocalService;
use tauri::WebviewUrl;
use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionResponse, WebviewWindowBuilder};
use url::Url;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL,
};

use crate::{nav, window_policy::WindowPolicy};

pub fn run() -> Result<(), Box<dyn Error>> {
    if tauri::webview_version()
        .as_deref()
        .map_or(true, str::is_empty)
    {
        return Err("Установите Microsoft Edge WebView2 Evergreen Runtime (x64) и запустите GooseDesk снова.".into());
    }
    // Do not connect to a pre-existing service on an occupied port.
    let service = LocalService::native()?;
    let app_url = Url::parse(&service.url())?;
    let policy = WindowPolicy::new(&app_url, uuid::Uuid::new_v4().to_string())
        .ok_or("Недопустимый локальный адрес GooseDesk.")?;
    let update_policy = WindowPolicy::new(&app_url, uuid::Uuid::new_v4().to_string())
        .ok_or("Недопустимый локальный адрес GooseDesk.")?;
    let initialization = format!(
        "{}\n{}",
        policy.initialization_script(),
        update_policy.script_for("__GOOSEDESK_UPDATE_TOKEN")
    );
    let main_uri = app_url.clone();
    let download_uri = app_url.clone();

    tauri::Builder::default()
        // Explicit capabilities; no shell or opener plugin. The map may only open
        // our separate bundled Codex review window; its URL cannot start jobs.
        .manage(crate::codex_native::Native::default())
        .manage(crate::export_save::ExportSave::for_run(false))
        .invoke_handler(tauri::generate_handler![
            crate::export_save::save_export_file,
            crate::codex_native::codex_popup_caption,
            crate::codex_native::codex_open_review,
            crate::codex_native::claude_open_review,
            crate::codex_native::codex_open_settings,
            crate::codex_native::project_folder_open_settings,
            crate::codex_native::project_folder_settings,
            crate::codex_native::project_folder_pick,
            crate::codex_native::project_folder_clear,
            crate::codex_native::codex_settings,
            crate::codex_native::codex_set_default_model_settings,
            crate::codex_native::codex_connect,
            crate::codex_native::codex_pick_cli_settings,
            crate::codex_native::codex_review,
            crate::codex_native::codex_pick_folder,
            crate::codex_native::codex_prepare,
            crate::codex_native::codex_start,
            crate::codex_native::codex_prepare_desktop,
            crate::codex_native::codex_start_desktop,
            crate::codex_native::codex_cancel,
        ])
        .setup(move |app| {
            let owner = app.handle().clone();
            let commands = crate::update::routes(owner.clone(), update_policy)
                .merge(crate::caption::routes(owner.clone(), policy));
            tauri::async_runtime::spawn(async move {
                if let Err(error) = service.serve_with(commands).await {
                    error_dialog(&format!(
                        "Локальное хранилище GooseDesk недоступно.\n\n{error}"
                    ));
                    owner.exit(1);
                }
            });

            let mut builder =
                WebviewWindowBuilder::new(app, "goosedesk", WebviewUrl::External(app_url))
                    .title("GooseDesk")
                    .decorations(false)
                    .resizable(true)
                    .maximizable(true)
                    .minimizable(true)
                    .closable(true)
                    .shadow(true)
                    .initialization_script(initialization)
                    .initialization_script(crate::export_save::MARKER)
                    .window_classname("GooseDeskNativeWindow")
                    .inner_size(1360.0, 900.0)
                    .min_inner_size(720.0, 500.0)
                    .devtools(false)
                    .browser_accelerator_keys(false)
                    .browser_extensions_enabled(false)
                    .general_autofill_enabled(false)
                    .disable_drag_drop_handler()
                    .on_permission_request(|_, _| PermissionResponse::Deny)
                    .on_navigation(move |url| {
                        if nav::is_release(url) {
                            open_external(nav::RELEASES);
                            return false;
                        }
                        nav::nav(url, &main_uri)
                    })
                    .on_new_window(|url, _features| {
                        if nav::is_release(&url) || nav::is_github_repository(&url) {
                            open_external(url.as_str());
                        }
                        NewWindowResponse::Deny
                    })
                    .on_download(move |_webview, event| match event {
                        DownloadEvent::Requested { url, .. } => nav::download(&url, &download_uri),
                        _ => true,
                    });
            if let Some(icon) = app.default_window_icon().cloned() {
                builder = builder.icon(icon)?;
            }
            let window = builder.build()?;
            window.center()?;
            Ok(())
        })
        .run(tauri::generate_context!())?;
    // Closing the last window exits Tauri, then the process closes the owned server.
    Ok(())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn error_dialog(message: &str) {
    let caption = wide("GooseDesk");
    let content = wide(message);
    // Windows consumes both buffers during this synchronous call.
    unsafe {
        MessageBoxW(
            null_mut(),
            content.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn open_external(page: &str) {
    let action = wide("open");
    let url = wide(page);
    // The caller permits only the fixed release page or a validated repository URL.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            action.as_ptr(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        error_dialog("Не удалось открыть ссылку в браузере.");
    }
}
