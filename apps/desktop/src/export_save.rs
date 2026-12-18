//! Native map only. The webview can supply a typed payload and a suggested
//! basename, never the destination. No file is created until Save is chosen.
use crate::export_format::{self, ExportFormat, Language};
use serde::Serialize;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{
    State, WebviewWindow,
    ipc::{InvokeBody, Request},
};

pub(crate) const MARKER: &str =
    "Object.defineProperty(window, '__GOOSEDESK_NATIVE_EXPORT_SAVE_AS', { value: true });";
#[cfg(windows)]
const OWNER: (&str, &str) = ("goosedesk", "http://127.0.0.1:4319/");
#[cfg(target_os = "macos")]
const OWNER: (&str, &str) = ("mac-map", "http://127.0.0.1:4320/");
#[cfg(target_os = "linux")]
const OWNER: (&str, &str) = ("linux-map", "http://127.0.0.1:4321/");

type Result<T> = std::result::Result<T, &'static str>;

pub(crate) struct ExportSave {
    choosing: AtomicBool,
    disabled: bool,
}
impl ExportSave {
    pub(crate) fn for_run(disabled: bool) -> Self {
        Self {
            choosing: AtomicBool::new(false),
            disabled,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Saved {
    Saved,
    Cancelled,
}

#[tauri::command]
pub(crate) async fn save_export_file(
    window: WebviewWindow,
    state: State<'_, ExportSave>,
    request: Request<'_>,
) -> Result<Saved> {
    owner(&window)?;
    if state.disabled {
        return Err("unavailable");
    }
    if state.choosing.swap(true, Ordering::AcqRel) {
        return Err("busy");
    }
    struct Reset<'a>(&'a AtomicBool);
    impl Drop for Reset<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let _reset = Reset(&state.choosing);
    let InvokeBody::Json(json) = request.body() else {
        return Err("invalid_export");
    };
    let export_format::Request {
        name,
        lang,
        format,
        data,
    } = export_format::Request::decode(json).ok_or("invalid_export")?;
    let Some(selected) = choose(&window, title(lang), name.to_owned(), format).await? else {
        return Ok(Saved::Cancelled);
    };
    owner(&window)?;
    let selected = destination(selected, format)?;
    tauri::async_runtime::spawn_blocking(move || persist(&selected, &data))
        .await
        .map_err(|_| "save_failed")??;
    Ok(Saved::Saved)
}

fn owner(window: &WebviewWindow) -> Result<()> {
    if window.label() != OWNER.0 || !window.url().is_ok_and(|url| url.as_str() == OWNER.1) {
        return Err("origin_denied");
    }
    Ok(())
}
fn title(lang: Language) -> &'static str {
    match lang {
        Language::Uk => "Зберегти файл GooseDesk",
        Language::En => "Save GooseDesk export",
        Language::Ru => "Сохранить файл GooseDesk",
    }
}
fn destination(mut path: PathBuf, format: ExportFormat) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid_destination")?;
    if !path.is_absolute() || name.chars().any(char::is_control) {
        return Err("invalid_destination");
    }
    match path.extension().and_then(|s| s.to_str()) {
        None => {
            path.set_extension(format.extension());
        }
        Some(ext) if ext.eq_ignore_ascii_case(format.extension()) => {}
        _ => return Err("invalid_destination"),
    }
    Ok(path)
}
fn persist(path: &Path, data: &[u8]) -> Result<()> {
    // No implicit overwrite (including symlinks). The atomic commit protects a
    // file created by another process while the export is being prepared.
    match fs::symlink_metadata(path) {
        Ok(_) => return Err("file_exists"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err("save_failed"),
    }
    let parent = path.parent().ok_or("invalid_destination")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| "save_failed")?;
    temp.write_all(data).map_err(|_| "save_failed")?;
    temp.as_file().sync_all().map_err(|_| "save_failed")?;
    temp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == io::ErrorKind::AlreadyExists {
            "file_exists"
        } else {
            "save_failed"
        }
    })?;
    Ok(())
}

#[cfg(windows)]
async fn choose(
    window: &WebviewWindow,
    title: &'static str,
    suggestion: String,
    format: ExportFormat,
) -> Result<Option<PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, GetSaveFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_NOCHANGEDIR,
        OFN_NOREADONLYRETURN, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let owner = window.clone();
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let selected = (|| {
                let handle = owner.hwnd().map_err(|_| "unavailable")?.0;
                let mut file = vec![0u16; 32768];
                for (slot, unit) in file.iter_mut().zip(suggestion.encode_utf16()) {
                    *slot = unit;
                }
                let text = |s: &str| {
                    s.encode_utf16()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>()
                };
                let title = text(title);
                let ext = text(format.extension());
                let spec = format!("GooseDesk (*.{0})\0*.{0}\0", format.extension());
                let filter = text(&spec);
                let mut dialog = OPENFILENAMEW::default();
                dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
                dialog.hwndOwner = handle;
                dialog.lpstrFile = file.as_mut_ptr();
                dialog.nMaxFile = file.len() as u32;
                dialog.lpstrTitle = title.as_ptr();
                dialog.lpstrFilter = filter.as_ptr();
                dialog.lpstrDefExt = ext.as_ptr();
                dialog.nFilterIndex = 1;
                dialog.Flags = OFN_DONTADDTORECENT
                    | OFN_EXPLORER
                    | OFN_NOCHANGEDIR
                    | OFN_NOREADONLYRETURN
                    | OFN_PATHMUSTEXIST;
                if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
                    return if unsafe { CommDlgExtendedError() } == 0 {
                        Ok(None)
                    } else {
                        Err("unavailable")
                    };
                }
                let end = file
                    .iter()
                    .position(|x| *x == 0)
                    .ok_or("invalid_destination")?;
                Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
                    &file[..end],
                ))))
            })();
            let _ = send.send(selected);
        })
        .map_err(|_| "unavailable")?;
    tauri::async_runtime::spawn_blocking(move || recv.recv().map_err(|_| "unavailable"))
        .await
        .map_err(|_| "unavailable")??
}

#[cfg(target_os = "linux")]
async fn choose(
    window: &WebviewWindow,
    title: &'static str,
    suggestion: String,
    format: ExportFormat,
) -> Result<Option<PathBuf>> {
    use gtk::prelude::*;
    let owner = window.clone();
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let selected = owner.gtk_window().map_err(|_| "unavailable").map(|parent| {
                let chooser = gtk::FileChooserNative::new(
                    Some(title),
                    Some(&parent),
                    gtk::FileChooserAction::Save,
                    None,
                    None,
                );
                chooser.set_local_only(true);
                chooser.set_current_name(&suggestion);
                let filter = gtk::FileFilter::new();
                filter.set_name(Some(&format!("GooseDesk (*.{})", format.extension())));
                filter.add_pattern(&format!("*.{}", format.extension()));
                chooser.add_filter(&filter);
                let picked = (chooser.run() == gtk::ResponseType::Accept)
                    .then(|| chooser.filename())
                    .flatten();
                chooser.destroy();
                picked
            });
            let _ = send.send(selected);
        })
        .map_err(|_| "unavailable")?;
    tauri::async_runtime::spawn_blocking(move || recv.recv().map_err(|_| "unavailable"))
        .await
        .map_err(|_| "unavailable")??
}

#[cfg(target_os = "macos")]
async fn choose(
    _window: &WebviewWindow,
    title: &'static str,
    suggestion: String,
    _format: ExportFormat,
) -> Result<Option<PathBuf>> {
    use std::process::{Command, Stdio};
    tauri::async_runtime::spawn_blocking(move||{
        // Fixed AppleScript; localized title and plain filename are argv, not code.
        let output=Command::new("/usr/bin/osascript")
            .args(["-e","on run argv","-e","try","-e",
                "return POSIX path of (choose file name with prompt (item 1 of argv) default name (item 2 of argv))",
                "-e","on error number -128","-e","return \"\"","-e","end try","-e","end run","--",title,&suggestion])
            .stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|_|"unavailable")?;
        if !output.status.success(){return Err("unavailable");}
        let path=String::from_utf8(output.stdout).map_err(|_|"invalid_destination")?;
        let path=path.strip_suffix('\n').unwrap_or(&path);
        Ok((!path.is_empty()).then(||PathBuf::from(path)))
    }).await.map_err(|_|"unavailable")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_names_have_only_the_chosen_type_and_do_not_overwrite() {
        let folder = tempfile::tempdir().unwrap();
        let path = destination(
            folder.path().join("Авторские заметки"),
            ExportFormat::Markdown,
        )
        .unwrap();
        assert_eq!(path.file_name().unwrap(), "Авторские заметки.md");
        assert!(!path.exists());
        assert!(destination(folder.path().join("report.exe"), ExportFormat::Markdown).is_err());
        persist(&path, b"# confirmed output").unwrap();
        assert_eq!(persist(&path, b"other"), Err("file_exists"));
        assert_eq!(fs::read(&path).unwrap(), b"# confirmed output");
    }
}
