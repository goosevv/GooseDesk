//! macOS/Linux native preview-and-handoff only. The loopback map can nominate
//! one local card by ID; only this bundled window can bind a folder or confirm
//! the exact provider draft. This module never starts an agent.
use crate::{
    codex_job::{self, Card, Confirmation, Prepared, Scope, WorkingFolder},
    desktop_handoff::{DesktopLink, DesktopMode, Opened, Provider},
    unix_desktop_handler::Handler,
};
use goosedesk_storage::Store;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionResponse, WebviewWindowBuilder};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WindowEvent};
use url::Url;

pub(crate) const REVIEW: &str = "unix-provider-review";
pub(crate) const MARKER: &str =
    "Object.defineProperty(window, '__GOOSEDESK_UNIX_PROVIDER_REVIEW', { value: true });";
#[cfg(target_os = "macos")]
const MAP: (&str, &str, &str) = ("mac-map", "http://127.0.0.1:4320/", "macos");
#[cfg(target_os = "linux")]
const MAP: (&str, &str, &str) = ("linux-map", "http://127.0.0.1:4321/", "linux");
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default)]
pub(crate) struct Native {
    session: Mutex<Session>,
    choosing: AtomicBool,
    smoke_only: bool,
}
#[derive(Default)]
struct Session {
    scope: Option<Scope>,
    provider: Provider,
    confirmation: Confirmation,
    // Rotated on opening/closing/rearming/canceling to stop a preflight in flight.
    epoch: uuid::Uuid,
}
impl Native {
    pub(crate) fn for_run(smoke_only: bool) -> Self {
        Self {
            smoke_only,
            ..Self::default()
        }
    }

    fn permit_external_actions(&self) -> Result<()> {
        if self.smoke_only {
            Err("desktop_unavailable")
        } else {
            Ok(())
        }
    }

    pub(crate) fn review_is_closed(&self) -> bool {
        self.lock().is_ok_and(|session| session.scope.is_none())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| "unavailable")
    }
}

fn bundled(url: &Url) -> bool {
    url.as_str() == "tauri://localhost/codex.html"
}
fn in_review(window: &WebviewWindow) -> Result<()> {
    if window.label() == REVIEW && window.url().is_ok_and(|uri| bundled(&uri)) {
        Ok(())
    } else {
        Err("origin_denied")
    }
}

fn app_data_path() -> Result<PathBuf> {
    goosedesk_server::runtime::app_data_path().map_err(|_| "unavailable")
}
fn snapshot(scope: &Scope) -> Result<Card> {
    let ws = Store::read_workspace(app_data_path()?).map_err(|_| "unavailable")?;
    codex_job::scoped_card(&ws, scope)
}
fn bindings_path() -> Result<PathBuf> {
    let file = app_data_path()?;
    Ok(file
        .parent()
        .ok_or("unavailable")?
        .join("desktop-bindings.json"))
}
type Bindings = BTreeMap<String, WorkingFolder>;

fn load_bindings() -> Result<Bindings> {
    let path = bindings_path()?;
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Bindings::new()),
        Ok(meta) if meta.is_file() && meta.len() < 512 * 1024 => {
            serde_json::from_slice(&fs::read(&path).map_err(|_| "unavailable")?)
                .map_err(|_| "unavailable")
        }
        _ => Err("unavailable"),
    }
}
fn save_bindings(bindings: &Bindings) -> Result<()> {
    let path = bindings_path()?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("unavailable")?)
        .map_err(|_| "unavailable")?;
    let encoded = serde_json::to_vec(bindings).map_err(|_| "unavailable")?;
    if encoded.len() >= 512 * 1024 {
        return Err("unavailable");
    }
    temp.write_all(&encoded).map_err(|_| "unavailable")?;
    temp.as_file().sync_data().map_err(|_| "unavailable")?;
    temp.persist(path).map_err(|_| "unavailable")?;
    Ok(())
}

struct FolderLease {
    folder: WorkingFolder,
    _pin: File,
}
fn pin_folder(path: &Path) -> Result<FolderLease> {
    if !path.is_absolute() {
        return Err("unsupported_folder");
    }
    let canonical = fs::canonicalize(path).map_err(|_| "unsupported_folder")?;
    let data_path = app_data_path()?;
    let data =
        fs::canonicalize(data_path.parent().ok_or("unavailable")?).map_err(|_| "unavailable")?;
    if canonical.starts_with(&data)
        || data.starts_with(&canonical)
        || ["/proc", "/sys", "/dev"]
            .iter()
            .any(|prefix| canonical.starts_with(prefix))
    {
        return Err("unsupported_folder");
    }
    if canonical
        .to_str()
        .is_none_or(|s| s.chars().any(char::is_control))
    {
        return Err("unsupported_folder");
    }
    let pin = File::open(&canonical).map_err(|_| "unsupported_folder")?;
    let meta = pin.metadata().map_err(|_| "unsupported_folder")?;
    let named = fs::symlink_metadata(&canonical).map_err(|_| "unsupported_folder")?;
    if !meta.is_dir() || !named.is_dir() || (meta.dev(), meta.ino()) != (named.dev(), named.ino()) {
        return Err("unsupported_folder");
    }
    let mut identity = [0; 16];
    identity[..8].copy_from_slice(&meta.ino().to_le_bytes());
    identity[8..].copy_from_slice(&meta.dev().to_le_bytes());
    Ok(FolderLease {
        folder: WorkingFolder {
            path: canonical,
            volume: meta.dev(),
            identity,
            // The official POSIX Desktop links work with ordinary folders. No
            // git config discovery, repository check, hook, or git execution.
            git_identity: [0; 16],
        },
        _pin: pin,
    })
}
fn bound_folder(scope: &Scope) -> Result<FolderLease> {
    let saved = load_bindings()?
        .remove(&scope.project)
        .ok_or("unsupported_folder")?;
    let lease = pin_folder(&saved.path)?;
    if lease.folder != saved {
        return Err("review_changed");
    }
    Ok(lease)
}

#[tauri::command]
pub(crate) async fn codex_open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
) -> Result<()> {
    open_review(window, app, scope, Provider::Codex)
}
#[tauri::command]
pub(crate) async fn claude_open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
) -> Result<()> {
    open_review(window, app, scope, Provider::Claude)
}
fn open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
    provider: Provider,
) -> Result<()> {
    if window.label() != MAP.0 || !window.url().is_ok_and(|url| url.as_str() == MAP.1) {
        return Err("origin_denied");
    }
    let native = app.state::<Native>();
    let dark = scope.dark;
    {
        let mut session = native.lock()?;
        if let Some(current) = &session.scope {
            if let Some(popup) = app.get_webview_window(REVIEW) {
                let _ = popup.set_focus();
            }
            return if current == &scope && session.provider == provider {
                Ok(())
            } else {
                Err("review_open")
            };
        }
        snapshot(&scope)?;
        *session = Session {
            scope: Some(scope),
            provider,
            confirmation: Confirmation::default(),
            epoch: uuid::Uuid::new_v4(),
        };
    }
    let popup = WebviewWindowBuilder::new(&app, REVIEW, WebviewUrl::App("codex.html".into()))
        .title(match provider {
            Provider::Codex => "GooseDesk · Codex",
            Provider::Claude => "GooseDesk · Claude Code",
        })
        .decorations(true)
        .resizable(true)
        .inner_size(700.0, 690.0)
        .min_inner_size(520.0, 480.0)
        .theme(Some(if dark {
            tauri::Theme::Dark
        } else {
            tauri::Theme::Light
        }))
        .initialization_script(MARKER)
        .devtools(false)
        .on_navigation(bundled)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
        .parent(&window)
        .and_then(|candidate| candidate.build());
    match popup {
        Ok(popup) => {
            let owner = app.clone();
            popup.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed)
                    && let Ok(mut session) = owner.state::<Native>().lock()
                {
                    *session = Session::default();
                }
            });
            Ok(())
        }
        Err(_) => {
            *native.lock()? = Session::default();
            Err("unavailable")
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Review {
    provider: Provider,
    shell: &'static str,
    card: Card,
    folder: Option<String>,
    folder_invalid: bool,
    lang: String,
    dark: bool,
    models: [String; 0],
    run_enabled: bool,
    busy: bool,
}
fn view(session: &Session) -> Result<Review> {
    let scope = session.scope.as_ref().ok_or("missing_card")?;
    let saved = load_bindings()?.remove(&scope.project);
    let folder_invalid = saved
        .as_ref()
        .is_some_and(|saved| !pin_folder(&saved.path).is_ok_and(|lease| &lease.folder == saved));
    Ok(Review {
        provider: session.provider,
        shell: MAP.2,
        card: snapshot(scope)?,
        folder: saved.map(|binding| binding.path.to_string_lossy().into_owned()),
        folder_invalid,
        lang: scope.lang.clone(),
        dark: scope.dark,
        models: [],
        run_enabled: false,
        busy: false,
    })
}

#[tauri::command]
pub(crate) fn codex_review(window: WebviewWindow, native: State<'_, Native>) -> Result<Review> {
    in_review(&window)?;
    let session = native.lock()?;
    view(&session)
}

#[cfg(target_os = "macos")]
async fn pick(_window: &WebviewWindow, lang: &str) -> Result<Option<PathBuf>> {
    use std::process::{Command, Stdio};
    let title = chooser_title(lang);
    tauri::async_runtime::spawn_blocking(move || {
        let output = Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "try",
                "-e",
                "return POSIX path of (choose folder with prompt (item 1 of argv))",
                "-e",
                "on error number -128",
                "-e",
                "return \"\"",
                "-e",
                "end try",
                "-e",
                "end run",
                "--",
                title,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "unavailable")?;
        if !output.status.success() {
            return Err("unavailable");
        }
        let path = String::from_utf8(output.stdout).map_err(|_| "unsupported_folder")?;
        let path = path.trim_end_matches(['\r', '\n']);
        Ok((!path.is_empty()).then(|| PathBuf::from(path)))
    })
    .await
    .map_err(|_| "unavailable")?
}

#[cfg(target_os = "linux")]
async fn pick(window: &WebviewWindow, lang: &str) -> Result<Option<PathBuf>> {
    use gtk::prelude::*;
    let title = chooser_title(lang);
    let owner = window.clone();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let chosen = owner
                .gtk_window()
                .map_err(|_| "unavailable")
                .map(|gtk_window| {
                    let chooser = gtk::FileChooserNative::new(
                        Some(title),
                        Some(&gtk_window),
                        gtk::FileChooserAction::SelectFolder,
                        None,
                        None,
                    );
                    chooser.set_local_only(true);
                    let path = (chooser.run() == gtk::ResponseType::Accept)
                        .then(|| chooser.filename())
                        .flatten();
                    chooser.destroy();
                    path
                });
            let _ = send.send(chosen);
        })
        .map_err(|_| "unavailable")?;
    tauri::async_runtime::spawn_blocking(move || receive.recv().map_err(|_| "unavailable"))
        .await
        .map_err(|_| "unavailable")??
}

fn chooser_title(lang: &str) -> &'static str {
    match lang {
        "uk" => "Виберіть локальну папку проєкту",
        "en" => "Choose the local project folder",
        _ => "Выберите локальную папку проекта",
    }
}

#[tauri::command]
pub(crate) async fn codex_pick_folder(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<Review> {
    in_review(&window)?;
    native.permit_external_actions()?;
    if native.choosing.swap(true, Ordering::AcqRel) {
        return Err("busy");
    }
    struct Reset<'a>(&'a AtomicBool);
    impl Drop for Reset<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let _reset = Reset(&native.choosing);
    let (scope, provider) = {
        let mut session = native.lock()?;
        session.confirmation.invalidate();
        session.epoch = uuid::Uuid::new_v4();
        (
            session.scope.clone().ok_or("missing_card")?,
            session.provider,
        )
    };
    let chosen = pick(&window, &scope.lang).await?;
    let session = native.lock()?;
    if session.scope.as_ref() != Some(&scope) || session.provider != provider {
        return Err("review_changed");
    }
    if let Some(path) = chosen {
        let lease = pin_folder(&path)?;
        snapshot(&scope)?;
        let mut bindings = load_bindings()?;
        if !bindings.contains_key(&scope.project) && bindings.len() >= 100 {
            return Err("unavailable");
        }
        bindings.insert(scope.project, lease.folder);
        save_bindings(&bindings)?;
    }
    view(&session)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    provider: Provider,
    revision: u64,
    prompt: String,
    #[serde(default)]
    folder_only: bool,
}
#[derive(Serialize)]
pub(crate) struct PreparedDesktop {
    ticket: String,
    folder_only: bool,
}

#[tauri::command]
pub(crate) fn codex_prepare_desktop(
    window: WebviewWindow,
    native: State<'_, Native>,
    draft: Draft,
) -> Result<PreparedDesktop> {
    in_review(&window)?;
    native.permit_external_actions()?;
    let mut session = native.lock()?;
    session.confirmation.invalidate();
    session.epoch = uuid::Uuid::new_v4();
    if native.choosing.load(Ordering::Acquire) {
        return Err("busy");
    }
    if draft.provider != session.provider {
        return Err("review_changed");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    if snapshot(&scope)?.revision != draft.revision {
        return Err("review_changed");
    }
    let lease = bound_folder(&scope)?;
    let mode = DesktopMode::for_provider(session.provider, draft.folder_only);
    // Test size before confirming, so the UI can offer a deliberate copy+folder
    // fallback. Do not select that fallback silently.
    DesktopLink::new_unix(&lease.folder.path, &draft.prompt, mode)?;
    let ticket = uuid::Uuid::new_v4().to_string();
    session.confirmation.issue_desktop(
        ticket.clone(),
        Prepared {
            scope,
            revision: draft.revision,
            folder: lease.folder,
            prompt: draft.prompt,
            resume: None,
            model: None,
        },
        Instant::now(),
        mode,
    )?;
    Ok(PreparedDesktop {
        ticket,
        folder_only: draft.folder_only,
    })
}

#[tauri::command]
pub(crate) async fn codex_start_desktop(
    window: WebviewWindow,
    native: State<'_, Native>,
    ticket: String,
) -> Result<Opened> {
    in_review(&window)?;
    native.permit_external_actions()?;
    let (scope, provider, revision, epoch, link, lease) = {
        let mut session = native.lock()?;
        let checked = (|| {
            if native.choosing.load(Ordering::Acquire) {
                return Err("busy");
            }
            let scope = session.scope.clone().ok_or("missing_card")?;
            let revision = snapshot(&scope)?.revision;
            let lease = bound_folder(&scope)?;
            let (approved, mode) = session.confirmation.take_desktop(
                &ticket,
                &scope,
                revision,
                &lease.folder,
                Instant::now(),
            )?;
            if mode.provider() != session.provider {
                return Err("review_changed");
            }
            let link = DesktopLink::new_unix(&lease.folder.path, &approved.prompt, mode)?;
            Ok((
                scope,
                session.provider,
                revision,
                session.epoch,
                link,
                lease,
            ))
        })();
        if checked.is_err() {
            session.confirmation.invalidate();
            session.epoch = uuid::Uuid::new_v4();
        }
        checked?
    };
    // Look up the trusted recipient without keeping the webview/event-loop
    // callback occupied. Re-check card, folder and review while still owning
    // the original pinned directory immediately before dispatch.
    let handler = tauri::async_runtime::spawn_blocking(move || Handler::find(provider))
        .await
        .map_err(|_| "desktop_launch_failed")??;
    let session = native.lock()?;
    if native.choosing.load(Ordering::Acquire)
        || session.epoch != epoch
        || session.scope.as_ref() != Some(&scope)
        || snapshot(&scope)?.revision != revision
        || session.provider != provider
        || bound_folder(&scope)?.folder != lease.folder
    {
        return Err("review_changed");
    }
    handler.open(link)
}

#[tauri::command]
pub(crate) fn codex_cancel(
    window: WebviewWindow,
    native: State<'_, Native>,
    job: bool,
) -> Result<()> {
    in_review(&window)?;
    if job {
        return Err("invalid_input");
    }
    let mut session = native.lock()?;
    session.confirmation.invalidate();
    session.epoch = uuid::Uuid::new_v4();
    Ok(())
}
