//! The map can open one review window by ID. Only that bundled window can use
//! the folder/confirmation commands; neither the browser HTTP service nor its
//! caption nonce can request process execution.
use crate::codex_connect::{self, Connection};
use crate::codex_job::{
    self, Card, ChildControl, ChildIo, Confirmation, JobRecord, ModelId, Prepared, Scope,
    State as JobState, WorkingFolder,
};
use crate::codex_terminal::{self, VerifiedPackage};
use crate::desktop_handoff::{DesktopLink, DesktopMode, Opened, Provider};
use goosedesk_storage::Store;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
    ptr::null_mut,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::webview::{DownloadEvent, NewWindowResponse, PermissionResponse, WebviewWindowBuilder};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WindowEvent};
use url::Url;
use windows_sys::Win32::{
    Foundation::HWND,
    Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo,
        GetDriveTypeW, GetFileInformationByHandleEx,
    },
    System::{Com::CoTaskMemFree, WindowsProgramming::DRIVE_FIXED},
    UI::Shell::{
        BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
        SHGetPathFromIDListEx,
    },
};

const REVIEW: &str = "codex-review";
const SETTINGS: &str = "codex-settings";
const FOLDER_SETTINGS: &str = "project-folder-settings";
const FOLDER_PAGE: &str = "project-folder-settings.html";
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const MAP: &str = "http://127.0.0.1:4319/";
pub(crate) type Result<T> = std::result::Result<T, &'static str>;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct History {
    folders: BTreeMap<String, WorkingFolder>,
    records: Vec<JobRecord>,
    #[serde(default)]
    default_model: Option<ModelId>,
}
#[derive(Default)]
struct Session {
    provider: Provider,
    scope: Option<Scope>,
    confirmation: Confirmation,
}
#[derive(Default)]
pub(crate) struct Native {
    session: Mutex<Session>,
    choosing: AtomicBool,
    active: Mutex<Option<Active>>,
    package: Mutex<Option<Arc<VerifiedPackage>>>,
    connection: Mutex<Connection>,
    checking: Mutex<Option<Arc<AtomicBool>>>,
    settings: Mutex<SettingsAppearance>,
    project_folder: Mutex<Option<ProjectFolderScope>>,
}
struct Active {
    id: String,
    scope: Scope,
    cancelled: Arc<AtomicBool>,
}
impl Native {
    fn lock(&self) -> Result<MutexGuard<'_, Session>> {
        self.session.lock().map_err(|_| "unavailable")
    }
}

fn bundled_path(url: &Url, path: &str) -> bool {
    url.scheme() == "http"
        && url.host_str() == Some("tauri.localhost")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == path
        && url.query().is_none()
        && url.fragment().is_none()
}

fn bundled(url: &Url) -> bool {
    bundled_path(url, "/codex.html")
}

fn settings_origin(window: &WebviewWindow) -> Result<()> {
    if window.label() == SETTINGS
        && window
            .url()
            .is_ok_and(|uri| bundled_path(&uri, "/codex-settings.html"))
    {
        Ok(())
    } else {
        Err("origin_denied")
    }
}

fn connection_ready(native: &Native) -> Result<bool> {
    Ok(matches!(
        *native.connection.lock().map_err(|_| "unavailable")?,
        Connection::Ready { .. }
    ))
}

fn review(window: &WebviewWindow) -> Result<()> {
    if window.label() == REVIEW && window.url().is_ok_and(|uri| bundled(&uri)) {
        Ok(())
    } else {
        Err("origin_denied")
    }
}

/// Window controls are scoped to the invoking trusted popup (never a supplied label).
/// No `core:window:*` capabilities, shell access, or map caption token are granted.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PopupAction {
    Status,
    StartDragging,
    Minimize,
    ToggleMaximize,
    Close,
}

#[tauri::command]
pub(crate) async fn codex_popup_caption(
    window: WebviewWindow,
    action: PopupAction,
) -> Result<bool> {
    match window.label() {
        REVIEW => review(&window)?,
        SETTINGS => settings_origin(&window)?,
        FOLDER_SETTINGS => project_folder_origin(&window)?,
        _ => return Err("origin_denied"),
    }
    let max = window.is_maximized().map_err(|_| "unavailable")?;
    match action {
        PopupAction::Status => Ok(max),
        PopupAction::StartDragging => window.start_dragging().map(|_| max),
        PopupAction::Minimize => window.minimize().map(|_| max),
        PopupAction::ToggleMaximize if max => window.unmaximize().map(|_| false),
        PopupAction::ToggleMaximize => window.maximize().map(|_| true),
        PopupAction::Close => window.close().map(|_| max),
    }
    .map_err(|_| "unavailable")
}

fn popup_theme(dark: bool) -> tauri::Theme {
    if dark {
        tauri::Theme::Dark
    } else {
        tauri::Theme::Light
    }
}

// Match the bundled document while WebView2 paints its first frame.
fn popup_background(dark: bool, settings: bool) -> tauri::window::Color {
    use tauri::window::Color;
    match (dark, settings) {
        (true, true) => Color(27, 29, 32, 255),
        (true, false) => Color(30, 32, 36, 255),
        (false, true) => Color(247, 247, 245, 255),
        (false, false) => Color(245, 246, 248, 255),
    }
}

fn history_path() -> Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("unavailable")?;
    Ok(PathBuf::from(root)
        .join("GooseDesk")
        .join("codex-local.json"))
}

fn history() -> Result<History> {
    load_history(&history_path()?)
}

fn load_history(path: &Path) -> Result<History> {
    match fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
        Ok(meta) if meta.is_file() && !reparse(&meta) && meta.len() < 512 * 1024 => {
            let bytes = fs::read(path).map_err(|_| "unavailable")?;
            serde_json::from_slice(&bytes).map_err(|_| "unavailable")
        }
        _ => Err("unavailable"),
    }
}

fn save_history(data: &History) -> Result<()> {
    persist_history(&history_path()?, data)
}

fn persist_history(path: &Path, data: &History) -> Result<()> {
    let parent = path.parent().ok_or("unavailable")?;
    fs::create_dir_all(parent).map_err(|_| "unavailable")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| "unavailable")?;
    let encoded = serde_json::to_vec(data).map_err(|_| "unavailable")?;
    if encoded.len() >= 512 * 1024 {
        return Err("unavailable");
    }
    std::io::Write::write_all(temp.as_file_mut(), &encoded).map_err(|_| "unavailable")?;
    temp.as_file().sync_data().map_err(|_| "unavailable")?;
    temp.persist(path).map_err(|_| "unavailable")?;
    Ok(())
}

fn snapshot(scope: &Scope) -> Result<Card> {
    let path = goosedesk_server::runtime::app_data_path().map_err(|_| "unavailable")?;
    let ws = Store::read_workspace(path).map_err(|_| "unavailable")?;
    codex_job::scoped_card(&ws, scope)
}

pub(crate) fn reparse(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn identify_folder(input: &Path) -> Result<WorkingFolder> {
    Ok(pin_folder(input)?.binding)
}

struct FolderLease {
    binding: WorkingFolder,
    _pinned: Vec<File>,
}

fn pin_directory(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE) // No rename/delete while pinned.
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| "unsupported_folder")?;
    let meta = file.metadata().map_err(|_| "unsupported_folder")?;
    if !meta.is_dir() || reparse(&meta) {
        return Err("unsupported_folder");
    }
    Ok(file)
}

fn folder_id(dir: &File) -> Result<FILE_ID_INFO> {
    use std::mem::{size_of, zeroed};
    let mut identity: FILE_ID_INFO = unsafe { zeroed() };
    let ok = unsafe {
        GetFileInformationByHandleEx(
            dir.as_raw_handle(),
            FileIdInfo,
            (&mut identity as *mut FILE_ID_INFO).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok == 0 || identity.FileId.Identifier == [0; 16] {
        return Err("unsupported_folder");
    }
    Ok(identity)
}

pub(crate) fn pin_local_directories(input: &Path) -> Result<(PathBuf, Vec<File>)> {
    // Only canonical paths on local fixed drives; never follow reparse points.
    let mut components = input.components();
    let first = match components.next() {
        Some(Component::Prefix(p)) => p.kind(),
        _ => return Err("unsupported_folder"),
    };
    let letter = match first {
        Prefix::Disk(l) | Prefix::VerbatimDisk(l) => l,
        _ => return Err("unsupported_folder"),
    };
    if !matches!(components.next(), Some(Component::RootDir)) {
        return Err("unsupported_folder");
    }
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0u16];
    // Windows classifies network, removable, RAM and CD drives separately.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return Err("unsupported_folder");
    }
    let mut partial = PathBuf::from(format!("{}:\\", letter as char));
    let mut pinned = vec![pin_directory(&partial)?];
    for component in components {
        let Component::Normal(name) = component else {
            return Err("unsupported_folder");
        };
        // Refuse special NTFS streams and ambiguous trailing dots/spaces on the picker path.
        let name = name.to_str().ok_or("unsupported_folder")?;
        if name.contains(':') || name.ends_with(['.', ' ']) {
            return Err("unsupported_folder");
        }
        partial.push(name);
        pinned.push(pin_directory(&partial)?);
    }
    if pinned.len() == 1 {
        return Err("unsupported_folder");
    }
    Ok((partial, pinned))
}

fn pin_folder(input: &Path) -> Result<FolderLease> {
    pin_project_folder(input, true)
}

fn pin_project_folder(input: &Path, require_git: bool) -> Result<FolderLease> {
    let (partial, mut pinned) = pin_local_directories(input)?;
    let identity = folder_id(pinned.last().ok_or("unsupported_folder")?)?;
    let checked_git = || {
        let directory = pin_directory(&partial.join(".git"))?;
        let git_identity = folder_id(&directory)?;
        if git_identity.VolumeSerialNumber != identity.VolumeSerialNumber {
            return Err("unsupported_folder");
        }
        let head = fs::symlink_metadata(partial.join(".git").join("HEAD"))
            .map_err(|_| "unsupported_folder")?;
        if !head.is_file() || reparse(&head) {
            return Err("unsupported_folder");
        }
        Ok((git_identity.FileId.Identifier, directory))
    };
    let git_identity = match checked_git() {
        Ok((id, git)) => {
            pinned.push(git);
            id
        }
        Err(error) if require_git => return Err(error),
        // Zero is never a real folder identity. Ordinary folders are display-only
        // for project settings and cannot pass the provider's strict Git recheck.
        Err(_) => [0; 16],
    };
    let canonical = fs::canonicalize(&partial).map_err(|_| "unsupported_folder")?;
    let storage = history_path()?;
    let settings_dir = storage.parent().ok_or("unavailable")?;
    let settings = match fs::canonicalize(settings_dir) {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::canonicalize(settings_dir.parent().ok_or("unavailable")?)
                .map_err(|_| "unavailable")?
                .join("GooseDesk")
        }
        Err(_) => return Err("unavailable"),
    };
    // Path comparisons are case-insensitive on a typical Windows fixed drive.
    let candidate = canonical.to_string_lossy().to_lowercase();
    let settings = settings.to_string_lossy().to_lowercase();
    let overlap = |prefix: &str, other: &str| {
        other == prefix
            || other
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('\\'))
    };
    if overlap(&candidate, &settings) || overlap(&settings, &candidate) {
        return Err("unsupported_folder");
    }
    Ok(FolderLease {
        binding: WorkingFolder {
            path: canonical,
            volume: identity.VolumeSerialNumber,
            identity: identity.FileId.Identifier,
            git_identity,
        },
        _pinned: pinned,
    })
}

#[derive(Clone, Copy)]
enum Picker {
    CodexCli,
    GitRoot,
    Local,
}
fn picker(parent: HWND, lang: &str, mode: Picker) -> Result<Option<PathBuf>> {
    let label = match mode {
        Picker::CodexCli => match lang {
            "uk" => "Виберіть папку офіційного Codex CLI 0.179.0 (x64)",
            "en" => "Choose the official Codex CLI 0.179.0 (x64) folder",
            _ => "Выберите папку официального Codex CLI 0.179.0 (x64)",
        },
        Picker::GitRoot => match lang {
            "uk" => "Виберіть кореневу папку Git-проєкту",
            "en" => "Choose the root folder of this Git project",
            _ => "Выберите корневую папку Git-проекта",
        },
        Picker::Local => match lang {
            "uk" => "Виберіть локальну папку проєкту",
            "en" => "Choose the local project folder",
            _ => "Выберите локальную папку проекта",
        },
    };
    let wide: Vec<u16> = OsString::from(label)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut display = [0u16; 260];
    let info = BROWSEINFOW {
        hwndOwner: parent,
        pidlRoot: null_mut(),
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: wide.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        lpfn: None,
        lParam: 0,
        iImage: 0,
    };
    // This runs on Tauri's Windows UI thread (STA).
    let item = unsafe { SHBrowseForFolderW(&info) };
    if item.is_null() {
        return Ok(None);
    }
    let mut path = vec![0u16; 32_768];
    let ok = unsafe { SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0) };
    unsafe {
        CoTaskMemFree(item.cast());
    }
    if ok == 0 {
        return Err("unsupported_folder");
    }
    let end = path
        .iter()
        .position(|v| *v == 0)
        .ok_or("unsupported_folder")?;
    Ok(Some(PathBuf::from(OsString::from_wide(&path[..end]))))
}

#[tauri::command]
pub(crate) async fn codex_open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
) -> Result<()> {
    open_task_review(window, app, scope, Provider::Codex)
}

#[tauri::command]
pub(crate) async fn claude_open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
) -> Result<()> {
    open_task_review(window, app, scope, Provider::Claude)
}

fn open_task_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
    provider: Provider,
) -> Result<()> {
    if window.label() != "goosedesk" || window.url().map_or(true, |url| url.as_str() != MAP) {
        return Err("origin_denied");
    }
    let app_scope = app.state::<Native>();
    let dark = scope.dark;
    {
        let mut session = app_scope.lock()?;
        if let Some(open) = session.scope.as_ref() {
            let _ = app
                .get_webview_window(REVIEW)
                .and_then(|w| w.set_focus().ok());
            return if open == &scope && session.provider == provider {
                Ok(())
            } else {
                Err("review_open")
            };
        }
        snapshot(&scope)?;
        session.provider = provider;
        session.scope = Some(scope);
        session.confirmation.invalidate();
    }
    let candidate = WebviewWindowBuilder::new(&app, REVIEW, WebviewUrl::App("codex.html".into()))
        .title(match provider {
            Provider::Codex => "GooseDesk · Codex",
            Provider::Claude => "GooseDesk · Claude Code",
        })
        .decorations(false)
        .shadow(true)
        .theme(Some(popup_theme(dark)))
        .background_color(popup_background(dark, false))
        .resizable(true)
        .inner_size(700.0, 690.0)
        .min_inner_size(520.0, 480.0)
        .devtools(false)
        .browser_accelerator_keys(false)
        .browser_extensions_enabled(false)
        .general_autofill_enabled(false)
        .disable_drag_drop_handler()
        .on_navigation(bundled)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .parent(&window)
        .and_then(|builder| builder.build());
    match candidate {
        Ok(native) => {
            let handle = app.clone();
            native.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed) {
                    if let Ok(mut session) = handle.state::<Native>().lock() {
                        *session = Session::default();
                    }
                }
            });
            Ok(())
        }
        Err(_) => {
            *app_scope.lock()? = Session::default();
            Err("unavailable")
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Review {
    provider: Provider,
    card: Card,
    lang: String,
    dark: bool,
    folder: Option<String>,
    folder_invalid: bool,
    previous: Vec<ResumeOption>,
    models: Vec<ModelId>,
    default_model: Option<ModelId>,
    run_enabled: bool,
    cli: Option<String>,
    cli_version: &'static str,
    busy: bool,
    recent: Option<JobState>,
    active_for_card: bool,
}

#[derive(Serialize)]
struct ResumeOption {
    id: String,
    session: String,
    model: Option<ModelId>,
}

fn view_state(scope: &Scope, native: &Native, provider: Provider) -> Result<Review> {
    let data = history()?;
    let folder = data.folders.get(&scope.project);
    let current = folder.and_then(|f| identify_folder(&f.path).ok().filter(|checked| checked == f));
    if provider == Provider::Claude {
        return Ok(Review {
            provider,
            card: snapshot(scope)?,
            lang: scope.lang.clone(),
            dark: scope.dark,
            folder: folder.map(|f| f.path.to_string_lossy().into_owned()),
            folder_invalid: folder.is_some() && current.is_none(),
            previous: Vec::new(),
            models: Vec::new(),
            default_model: None,
            run_enabled: false,
            cli: None,
            cli_version: "",
            busy: native.active.lock().map_err(|_| "unavailable")?.is_some(),
            recent: None,
            active_for_card: false,
        });
    }
    let recent = data
        .records
        .iter()
        .find(|row| {
            row.project == scope.project && row.tree == scope.tree && row.node == scope.node
        })
        .map(|row| row.state.clone());
    let _previous: Vec<ResumeOption> = data
        .records
        .into_iter()
        .filter(|row| {
            current
                .as_ref()
                .is_some_and(|binding| row.resumable_for(scope, binding))
        })
        .take(10)
        .filter_map(|row| {
            Some(ResumeOption {
                id: row.id,
                session: row.session?,
                model: row.model,
            })
        })
        .collect();
    let active = native.active.lock().map_err(|_| "unavailable")?;
    let cli = native
        .package
        .lock()
        .map_err(|_| "unavailable")?
        .as_ref()
        .map(|verified| verified.executable.display().to_string());
    let active_for_card = active
        .as_ref()
        .is_some_and(|job| same_card(&job.scope, scope));
    let recent = recent.map(|value| {
        if !active_for_card && !value.finished() {
            JobState::Failed
        } else {
            value
        }
    });
    Ok(Review {
        provider,
        card: snapshot(scope)?,
        lang: scope.lang.clone(),
        dark: scope.dark,
        folder: folder.map(|value| value.path.to_string_lossy().to_string()),
        folder_invalid: folder.is_some() && current.is_none(),
        previous: Vec::new(),
        models: verified_models(native)?,
        default_model: data.default_model,
        run_enabled: cli.is_some() && connection_ready(native)?,
        cli,
        cli_version: codex_terminal::VERSION,
        busy: active.is_some(),
        active_for_card,
        recent,
    })
}

#[tauri::command]
pub(crate) fn codex_review(window: WebviewWindow, native: State<'_, Native>) -> Result<Review> {
    review(&window)?;
    let session = native.lock()?;
    view_state(
        session.scope.as_ref().ok_or("missing_card")?,
        &native,
        session.provider,
    )
}

#[tauri::command]
pub(crate) async fn codex_pick_folder(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<Review> {
    review(&window)?;
    if native.active.lock().map_err(|_| "unavailable")?.is_some() {
        return Err("busy");
    }
    if native.choosing.swap(true, Ordering::AcqRel) {
        return Err("review_open");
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
        (
            session.scope.clone().ok_or("missing_card")?,
            session.provider,
        )
    };
    let selected = pick(&window, &scope.lang, Picker::GitRoot)
        .await?
        .map(|folder| identify_folder(&folder))
        .transpose()?;
    let session = native.lock()?;
    if session.scope.as_ref() != Some(&scope) || session.provider != provider {
        return Err("review_changed");
    }
    if let Some(folder) = selected {
        let mut local = history()?;
        if !local.folders.contains_key(&scope.project) && local.folders.len() >= 100 {
            return Err("unavailable");
        }
        local.folders.insert(scope.project.clone(), folder);
        save_history(&local)?;
    }
    view_state(&scope, &native, session.provider)
}

async fn pick(window: &WebviewWindow, lang: &str, mode: Picker) -> Result<Option<PathBuf>> {
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let owner = window.clone();
    let lang = lang.to_owned();
    window
        .run_on_main_thread(move || {
            let result = owner
                .hwnd()
                .map_err(|_| "unavailable")
                .and_then(|h| picker(h.0, &lang, mode));
            let _ = send.send(result);
        })
        .map_err(|_| "unavailable")?;
    tauri::async_runtime::spawn_blocking(move || receive.recv().map_err(|_| "unavailable"))
        .await
        .map_err(|_| "unavailable")??
}

struct Checking<'a>(&'a AtomicBool);
impl Drop for Checking<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

// The native chooser is the only source for the CLI path, never the loaded
// project, HTTP map, environment override or an executable search.
#[tauri::command]
pub(crate) async fn codex_pick_cli(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<Review> {
    review(&window)?;
    if native.lock()?.provider != Provider::Codex {
        return Err("origin_denied");
    }
    if native.checking.lock().map_err(|_| "unavailable")?.is_some()
        || native.choosing.swap(true, Ordering::AcqRel)
    {
        return Err("busy");
    }
    let _checking = Checking(&native.choosing);
    let scope = {
        let mut session = native.lock()?;
        session.confirmation.invalidate();
        session.scope.clone().ok_or("missing_card")?
    };
    let selected = pick(&window, &scope.lang, Picker::CodexCli).await?;
    if let Some(dir) = selected {
        // Clear an old selection before verification, including when verification fails.
        *native.package.lock().map_err(|_| "unavailable")? = None;
        *native.connection.lock().map_err(|_| "unavailable")? = Connection::Unchecked;
        let package = tauri::async_runtime::spawn_blocking(move || codex_terminal::check(&dir))
            .await
            .map_err(|_| "unavailable")??;
        if native.lock()?.scope.as_ref() != Some(&scope) {
            return Err("review_changed");
        }
        *native.package.lock().map_err(|_| "unavailable")? = Some(Arc::new(package));
    }
    view_state(&scope, &native, Provider::Codex)
}

// Only IDs in this invocation's verified catalog may reach the CLI argv.
fn verified_models(native: &Native) -> Result<Vec<ModelId>> {
    let catalog = native.connection.lock().map_err(|_| "unavailable")?;
    Ok(match &*catalog {
        Connection::Ready { models, .. } => models
            .iter()
            .filter_map(|model| ModelId::try_from(model.id.clone()).ok())
            .collect(),
        _ => Vec::new(),
    })
}

#[tauri::command]
pub(crate) fn codex_set_default_model(
    window: WebviewWindow,
    native: State<'_, Native>,
    model: Option<ModelId>,
) -> Result<Review> {
    review(&window)?;
    let mut session = native.lock()?;
    if session.provider != Provider::Codex {
        return Err("origin_denied");
    }
    if native.active.lock().map_err(|_| "unavailable")?.is_some()
        || native.choosing.load(Ordering::Acquire)
    {
        return Err("busy");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    let model = codex_job::select_model(model, None, &verified_models(&native)?)?;
    session.confirmation.invalidate();
    let mut local = history()?;
    if local.default_model != model {
        local.default_model = model;
        save_history(&local)?;
    }
    view_state(&scope, &native, Provider::Codex)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    revision: u64,
    prompt: String,
    previous_job: Option<String>,
    model: Option<ModelId>,
    #[serde(default)]
    use_cli_model: bool,
}

#[derive(Serialize)]
pub(crate) struct ReviewedTask {
    ticket: String,
    model: Option<ModelId>,
}

#[tauri::command]
pub(crate) fn codex_prepare(
    window: WebviewWindow,
    native: State<'_, Native>,
    draft: Draft,
) -> Result<ReviewedTask> {
    review(&window)?;
    let mut session = native.lock()?;
    if session.provider != Provider::Codex {
        return Err("origin_denied");
    }
    session.confirmation.invalidate();
    let scope = session.scope.clone().ok_or("missing_card")?;
    if snapshot(&scope)?.revision != draft.revision {
        return Err("review_changed");
    }
    if !connection_ready(&native)?
        || native.choosing.load(Ordering::Acquire)
        || native.package.lock().map_err(|_| "unavailable")?.is_none()
    {
        return Err("runner_unavailable");
    }
    // A foreground launch opens a fresh terminal only. Its live session
    // remains owned by the native CLI, not by a guessed/copied session ID.
    if draft.previous_job.is_some() {
        return Err("unsupported_launch");
    }
    if draft.use_cli_model && draft.model.is_some() {
        return Err("invalid_model");
    }
    let local = history()?;
    let folder = local
        .folders
        .get(&scope.project)
        .ok_or("unsupported_folder")?;
    if &identify_folder(&folder.path)? != folder {
        return Err("review_changed");
    }
    let inventory = verified_models(&native)?;
    let requested = if draft.use_cli_model {
        None
    } else {
        draft.model.or_else(|| {
            local
                .default_model
                .filter(|model| inventory.contains(model))
        })
    };
    let model = codex_job::select_model(requested, None, &inventory)?;
    let token = uuid::Uuid::new_v4().to_string();
    session.confirmation.issue(
        token.clone(),
        Prepared {
            scope,
            revision: draft.revision,
            folder: folder.clone(),
            prompt: draft.prompt,
            resume: None,
            model: model.clone(),
        },
        Instant::now(),
    )?;
    Ok(ReviewedTask {
        ticket: token,
        model,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DesktopDraft {
    provider: Provider, // Assert what was displayed; never select the destination from IPC.
    revision: u64,
    prompt: String,
    #[serde(default)]
    folder_only: bool,
}

#[derive(Serialize)]
pub(crate) struct ReviewedDesktop {
    ticket: String,
    folder_only: bool,
}

/// Arm the reviewed Desktop action. This command does not open another app.
#[tauri::command]
pub(crate) fn codex_prepare_desktop(
    window: WebviewWindow,
    native: State<'_, Native>,
    draft: DesktopDraft,
) -> Result<ReviewedDesktop> {
    review(&window)?;
    let mut session = native.lock()?;
    session.confirmation.invalidate();
    if draft.provider != session.provider {
        return Err("review_changed");
    }
    if native.choosing.load(Ordering::Acquire) {
        return Err("busy");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    if snapshot(&scope)?.revision != draft.revision {
        return Err("review_changed");
    }
    let local = history()?;
    let folder = local
        .folders
        .get(&scope.project)
        .ok_or("unsupported_folder")?;
    let lease = pin_folder(&folder.path)?;
    if &lease.binding != folder {
        return Err("review_changed");
    }
    let mode = DesktopMode::for_provider(session.provider, draft.folder_only);
    // Check the full encoded length before asking to authorize this exact action.
    DesktopLink::new(&lease.binding.path, &draft.prompt, mode)?;
    let ticket = uuid::Uuid::new_v4().to_string();
    session.confirmation.issue_desktop(
        ticket.clone(),
        Prepared {
            scope,
            revision: draft.revision,
            folder: lease.binding.clone(),
            prompt: draft.prompt,
            resume: None,
            model: None,
        },
        Instant::now(),
        mode,
    )?;
    Ok(ReviewedDesktop {
        ticket,
        folder_only: draft.folder_only,
    })
}

/// Windows dispatch of the approved new-composer link. No CLI, account probe,
/// background turn, existing thread, folder/model override, log, or persistence.
#[tauri::command]
pub(crate) fn codex_start_desktop(
    window: WebviewWindow,
    native: State<'_, Native>,
    ticket: String,
) -> Result<Opened> {
    review(&window)?;
    let mut session = native.lock()?;
    let result = (|| {
        if native.choosing.load(Ordering::Acquire) {
            return Err("busy");
        }
        let scope = session.scope.clone().ok_or("missing_card")?;
        let card = snapshot(&scope)?;
        let local = history()?;
        let folder = local
            .folders
            .get(&scope.project)
            .ok_or("unsupported_folder")?;
        let lease = pin_folder(&folder.path)?;
        if &lease.binding != folder {
            return Err("review_changed");
        }
        let provider = session.provider;
        let link = DesktopLink::take_approved(
            &mut session.confirmation,
            &ticket,
            &scope,
            card.revision,
            &lease.binding,
            Instant::now(),
            provider,
        )?;
        let owner = window.hwnd().map_err(|_| "desktop_launch_failed")?.0;
        // The opened directory stays pinned during OS dispatch.
        link.open(owner)
    })();
    if result.is_err() {
        session.confirmation.invalidate();
    }
    result
}

// No environment or project flag can select a binary or enable execution.
// Enable only after approval of trusted Windows CLI discovery, configuration,
// Windows sandbox and signed build tests including process-tree termination.
struct CertifiedCli {
    executable: PathBuf,
    models: Vec<ModelId>,
}

fn certified_cli() -> Option<CertifiedCli> {
    None
}

fn same_card(left: &Scope, right: &Scope) -> bool {
    left.project == right.project && left.tree == right.tree && left.node == right.node
}

fn mark(native: &Native, id: &str, state: JobState, thread_id: Option<String>, finished: bool) {
    if let Ok(_review) = native.lock() {
        if let Ok(mut local) = history() {
            if let Some(job) = local.records.iter_mut().find(|job| job.id == id) {
                job.state = state;
                job.session = thread_id;
                let _ = save_history(&local);
            }
        }
        if finished {
            if let Ok(mut slot) = native.active.lock() {
                if slot.as_ref().is_some_and(|job| job.id == id) {
                    *slot = None;
                }
            }
        }
    }
}

#[allow(dead_code)]
fn codex_start_background(
    window: WebviewWindow,
    native: State<'_, Native>,
    ticket: String,
) -> Result<()> {
    review(&window)?;
    let mut session = native.lock()?;
    if session.provider != Provider::Codex {
        return Err("origin_denied");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    let card = snapshot(&scope)?;
    let mut local = history()?;
    let folder = local
        .folders
        .get(&scope.project)
        .ok_or("unsupported_folder")?;
    let rechecked = identify_folder(&folder.path)?;
    if &rechecked != folder {
        session.confirmation.invalidate();
        return Err("review_changed");
    }
    let approved =
        session
            .confirmation
            .take(&ticket, &scope, card.revision, &rechecked, Instant::now())?;
    let CertifiedCli { executable, models } = certified_cli().ok_or("runner_unavailable")?;
    codex_job::select_model(approved.model.clone(), None, &models)?;
    let mut active = native.active.lock().map_err(|_| "unavailable")?;
    if active.is_some() || native.choosing.load(Ordering::Acquire) {
        return Err("busy");
    }
    let id = uuid::Uuid::new_v4().to_string();
    local.records.insert(
        0,
        JobRecord {
            id: id.clone(),
            project: scope.project.clone(),
            tree: scope.tree.clone(),
            node: scope.node.clone(),
            folder: rechecked,
            state: JobState::Starting,
            session: None,
            model: approved.model.clone(),
        },
    );
    local.records.truncate(32);
    save_history(&local)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    *active = Some(Active {
        id: id.clone(),
        scope,
        cancelled: cancelled.clone(),
    });
    let app = window.app_handle().clone();
    let job_id = id.clone();
    let worker = std::thread::Builder::new()
        .name("goosedesk-codex".into())
        .spawn(move || {
            let native = app.state::<Native>();
            let result = if cancelled.load(Ordering::Acquire) {
                (JobState::Cancelled, None)
            } else if let Ok(lease) = pin_folder(&approved.folder.path)
                && lease.binding == approved.folder
            {
                match crate::codex_job_windows::spawn(&executable, &approved) {
                    Ok(child) => {
                        mark(&native, &job_id, JobState::Running, None, false);
                        codex_job::monitor(child, approved, &cancelled, codex_job::MAX_TIME)
                    }
                    Err(_) => (JobState::Failed, None),
                }
            } else {
                (JobState::Failed, None)
            };
            mark(&native, &job_id, result.0, result.1, true);
        });
    if worker.is_err() {
        *active = None;
        local.records[0].state = JobState::Failed;
        save_history(&local)?;
        return Err("unavailable");
    }
    Ok(())
}

/// Open an official interactive Codex terminal with no task auto-submitted.
#[tauri::command]
pub(crate) fn codex_start(
    window: WebviewWindow,
    native: State<'_, Native>,
    ticket: String,
) -> Result<String> {
    review(&window)?;
    if !connection_ready(&native)? {
        return Err("runner_unavailable");
    }
    let mut session = native.lock()?;
    if session.provider != Provider::Codex {
        return Err("origin_denied");
    }
    if native.choosing.load(Ordering::Acquire) {
        return Err("busy");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    let card = snapshot(&scope)?;
    let local = history()?;
    let folder = local
        .folders
        .get(&scope.project)
        .ok_or("unsupported_folder")?;
    let lease = pin_folder(&folder.path)?;
    if &lease.binding != folder {
        session.confirmation.invalidate();
        return Err("review_changed");
    }
    let approved = session.confirmation.take(
        &ticket,
        &scope,
        card.revision,
        &lease.binding,
        Instant::now(),
    )?;
    let package = native
        .package
        .lock()
        .map_err(|_| "unavailable")?
        .clone()
        .ok_or("runner_unavailable")?;
    let project = lease.binding.path.to_string_lossy().to_lowercase();
    let package_root = package
        .executable
        .parent()
        .and_then(Path::parent)
        .ok_or("cli_invalid")?
        .to_string_lossy()
        .to_lowercase();
    let under = |path: &str, base: &str| {
        path == base
            || path
                .strip_prefix(base)
                .is_some_and(|suffix| suffix.starts_with(std::path::MAIN_SEPARATOR))
    };
    if under(&project, &package_root) || under(&package_root, &project) {
        return Err("cli_inside_project");
    }
    let (send, receive) =
        std::sync::mpsc::sync_channel::<(std::process::Child, Arc<VerifiedPackage>, FolderLease)>(
            1,
        );
    std::thread::Builder::new()
        .name("goosedesk-codex-terminal".into())
        .spawn(move || {
            if let Ok((mut child, _package, _lease)) = receive.recv() {
                let _ = child.wait();
            }
        })
        .map_err(|_| "cli_launch_failed")?;
    let model = codex_job::select_model(approved.model, None, &verified_models(&native)?)?
        .map(String::from);
    let child = codex_terminal::foreground(&package, &lease.binding.path, model.as_deref())?;
    if let Err(err) = send.send((child, package, lease)) {
        let (mut child, _package, _lease) = err.0;
        let _ = child.kill();
        let _ = child.wait();
        return Err("cli_launch_failed");
    }
    Ok(approved.prompt)
}

#[tauri::command]
pub(crate) fn codex_cancel(
    window: WebviewWindow,
    native: State<'_, Native>,
    job: bool,
) -> Result<()> {
    review(&window)?;
    let mut session = native.lock()?;
    session.confirmation.invalidate();
    if job && session.provider != Provider::Codex {
        return Err("origin_denied");
    }
    if job {
        let slot = native.active.lock().map_err(|_| "unavailable")?;
        if let Some(running) = slot.as_ref().filter(|a| {
            session
                .scope
                .as_ref()
                .is_some_and(|scope| same_card(scope, &a.scope))
        }) {
            running.cancelled.store(true, Ordering::Release);
        }
    }
    Ok(())
}

#[derive(Clone)]
struct SettingsAppearance {
    lang: String,
    dark: bool,
}
impl Default for SettingsAppearance {
    fn default() -> Self {
        Self {
            lang: "ru".into(),
            dark: false,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct SettingsView {
    lang: String,
    dark: bool,
    cli: Option<String>,
    cli_version: &'static str,
    connection: Connection,
    default_model: Option<ModelId>,
}

fn settings_view(native: &Native) -> Result<SettingsView> {
    let Appearance { lang, dark } = native.settings.lock().map_err(|_| "unavailable")?.clone();
    let cli = native
        .package
        .lock()
        .map_err(|_| "unavailable")?
        .as_ref()
        .map(|package| package.executable.display().to_string());
    let connection = native.connection.lock().map_err(|_| "unavailable")?.clone();
    Ok(SettingsView {
        lang,
        dark,
        cli,
        cli_version: codex_terminal::VERSION,
        connection,
        default_model: history()?.default_model,
    })
}
use SettingsAppearance as Appearance;

#[tauri::command]
pub(crate) async fn codex_open_settings(
    window: WebviewWindow,
    app: AppHandle,
    lang: String,
    dark: bool,
) -> Result<()> {
    if window.label() != "goosedesk" || window.url().map_or(true, |url| url.as_str() != MAP) {
        return Err("origin_denied");
    }
    if !matches!(lang.as_str(), "ru" | "uk" | "en") {
        return Err("unavailable");
    }
    if let Some(open) = app.get_webview_window(SETTINGS) {
        return open.set_focus().map_err(|_| "unavailable");
    }
    *app.state::<Native>()
        .settings
        .lock()
        .map_err(|_| "unavailable")? = Appearance { lang, dark };
    let settings = WebviewWindowBuilder::new(
        &app,
        SETTINGS,
        WebviewUrl::App("codex-settings.html".into()),
    )
    .title("GooseDesk · Codex")
    .decorations(false)
    .shadow(true)
    .theme(Some(popup_theme(dark)))
    .background_color(popup_background(dark, true))
    .resizable(true)
    .inner_size(690.0, 640.0)
    .min_inner_size(500.0, 460.0)
    .devtools(false)
    .browser_accelerator_keys(false)
    .browser_extensions_enabled(false)
    .general_autofill_enabled(false)
    .disable_drag_drop_handler()
    .on_navigation(|url| bundled_path(url, "/codex-settings.html"))
    .on_new_window(|_, _| NewWindowResponse::Deny)
    .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
    .on_permission_request(|_, _| PermissionResponse::Deny)
    .parent(&window)
    .and_then(|builder| builder.build())
    .map_err(|_| "unavailable")?;
    let handle = app.clone();
    settings.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Ok(checking) = handle.state::<Native>().checking.lock()
            && let Some(cancel) = checking.as_ref()
        {
            cancel.store(true, Ordering::Release);
        }
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn codex_settings(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<SettingsView> {
    settings_origin(&window)?;
    settings_view(&native)
}

#[derive(Clone)]
struct ProjectFolderScope {
    project_id: String,
    lang: String,
    dark: bool,
    generation: uuid::Uuid,
}

fn project_title(project_id: &str) -> Result<String> {
    if project_id.is_empty()
        || project_id.len() > 80
        || !project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err("missing_project");
    }
    let path = goosedesk_server::runtime::app_data_path().map_err(|_| "unavailable")?;
    let ws = Store::read_workspace(path).map_err(|_| "unavailable")?;
    ws.projects
        .into_iter()
        .find(|p| p.id == project_id)
        .map(|p| p.title)
        .ok_or("missing_project")
}

fn project_folder_origin(window: &WebviewWindow) -> Result<()> {
    if window.label() == FOLDER_SETTINGS
        && window
            .url()
            .is_ok_and(|uri| bundled_path(&uri, "/project-folder-settings.html"))
    {
        Ok(())
    } else {
        Err("origin_denied")
    }
}

#[tauri::command]
pub(crate) async fn project_folder_open_settings(
    window: WebviewWindow,
    app: AppHandle,
    project_id: String,
    lang: String,
    dark: bool,
) -> Result<()> {
    if window.label() != "goosedesk" || window.url().map_or(true, |url| url.as_str() != MAP) {
        return Err("origin_denied");
    }
    if !matches!(lang.as_str(), "ru" | "uk" | "en") {
        return Err("unavailable");
    }
    project_title(&project_id)?;
    let state = app.state::<Native>();
    let generation = uuid::Uuid::new_v4();
    {
        let mut slot = state.project_folder.lock().map_err(|_| "unavailable")?;
        if let Some(scope) = slot.as_ref() {
            let _ = app
                .get_webview_window(FOLDER_SETTINGS)
                .and_then(|w| w.set_focus().ok());
            return if scope.project_id == project_id {
                Ok(())
            } else {
                Err("settings_open")
            };
        }
        *slot = Some(ProjectFolderScope {
            project_id,
            lang,
            dark,
            generation,
        });
    }
    let clear = move |native: &Native| {
        if let Ok(mut slot) = native.project_folder.lock()
            && slot
                .as_ref()
                .is_some_and(|scope| scope.generation == generation)
        {
            *slot = None;
        }
    };
    match WebviewWindowBuilder::new(&app, FOLDER_SETTINGS, WebviewUrl::App(FOLDER_PAGE.into()))
        .title("GooseDesk · Project folder")
        .decorations(false)
        .shadow(true)
        .theme(Some(popup_theme(dark)))
        .background_color(popup_background(dark, true))
        .resizable(true)
        .inner_size(635.0, 460.0)
        .min_inner_size(465.0, 350.0)
        .devtools(false)
        .browser_accelerator_keys(false)
        .browser_extensions_enabled(false)
        .general_autofill_enabled(false)
        .disable_drag_drop_handler()
        .on_navigation(|url| bundled_path(url, "/project-folder-settings.html"))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, event| !matches!(event, DownloadEvent::Requested { .. }))
        .on_permission_request(|_, _| PermissionResponse::Deny)
        .parent(&window)
        .and_then(|builder| builder.build())
    {
        Ok(popup) => {
            let handle = app.clone();
            popup.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed) {
                    clear(&handle.state::<Native>());
                }
            });
            Ok(())
        }
        Err(_) => {
            clear(&state);
            Err("unavailable")
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ProjectFolderStatus {
    Unlinked,
    Local,
    Git,
    Changed,
}

#[derive(Serialize)]
pub(crate) struct ProjectFolderView {
    title: String,
    lang: String,
    dark: bool,
    folder: Option<String>,
    status: ProjectFolderStatus,
}

fn project_folder_view(scope: &ProjectFolderScope, history: &History) -> Result<ProjectFolderView> {
    let title = project_title(&scope.project_id)?;
    let folder = history.folders.get(&scope.project_id);
    let status = match folder {
        None => ProjectFolderStatus::Unlinked,
        Some(binding) => match pin_project_folder(&binding.path, false) {
            Ok(lease) if lease.binding == *binding && binding.git_identity != [0; 16] => {
                ProjectFolderStatus::Git
            }
            Ok(lease)
                if binding.git_identity == [0; 16]
                    && lease.binding.path == binding.path
                    && lease.binding.identity == binding.identity
                    && lease.binding.volume == binding.volume =>
            {
                ProjectFolderStatus::Local
            }
            _ => ProjectFolderStatus::Changed,
        },
    };
    Ok(ProjectFolderView {
        title,
        lang: scope.lang.clone(),
        dark: scope.dark,
        folder: folder.map(|folder| {
            let path = folder.path.to_string_lossy();
            path.strip_prefix(r"\\?").unwrap_or(&path).to_owned()
        }),
        status,
    })
}

fn project_folder_scope(native: &Native) -> Result<MutexGuard<'_, Option<ProjectFolderScope>>> {
    native.project_folder.lock().map_err(|_| "unavailable")
}

#[tauri::command]
pub(crate) fn project_folder_settings(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<ProjectFolderView> {
    project_folder_origin(&window)?;
    let _review = native.lock()?;
    let scope = project_folder_scope(&native)?;
    project_folder_view(scope.as_ref().ok_or("missing_project")?, &history()?)
}

#[tauri::command]
pub(crate) async fn project_folder_pick(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<ProjectFolderView> {
    project_folder_origin(&window)?;
    if native.choosing.swap(true, Ordering::AcqRel) {
        return Err("busy");
    }
    let _picker = Checking(&native.choosing);
    let scope = project_folder_scope(&native)?
        .as_ref()
        .cloned()
        .ok_or("missing_project")?;
    project_title(&scope.project_id)?;
    let selected = pick(&window, &scope.lang, Picker::Local).await?;
    project_folder_origin(&window)?;
    let mut review = native.lock()?;
    let current = project_folder_scope(&native)?;
    if current
        .as_ref()
        .is_none_or(|candidate| candidate.generation != scope.generation)
    {
        return Err("settings_closed");
    }
    project_title(&scope.project_id)?;
    let mut data = history()?;
    if let Some(path) = selected {
        let lease = pin_project_folder(&path, false)?;
        if !data.folders.contains_key(&scope.project_id) && data.folders.len() >= 100 {
            return Err("unavailable");
        }
        review.confirmation.invalidate();
        data.folders.insert(scope.project_id.clone(), lease.binding);
        save_history(&data)?;
    }
    project_folder_view(&scope, &data)
}

#[tauri::command]
pub(crate) fn project_folder_clear(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<ProjectFolderView> {
    project_folder_origin(&window)?;
    if native.choosing.swap(true, Ordering::AcqRel) {
        return Err("busy");
    }
    let _picker = Checking(&native.choosing);
    let mut review = native.lock()?;
    let scope = project_folder_scope(&native)?;
    let scope = scope.as_ref().ok_or("missing_project")?;
    project_title(&scope.project_id)?;
    let mut data = history()?;
    if data.folders.remove(&scope.project_id).is_some() {
        review.confirmation.invalidate();
        save_history(&data)?;
    }
    project_folder_view(scope, &data)
}

struct Probe<'a> {
    native: &'a Native,
    cancelled: Arc<AtomicBool>,
}
impl<'a> Probe<'a> {
    fn begin(native: &'a Native) -> Result<Self> {
        let mut running = native.checking.lock().map_err(|_| "unavailable")?;
        if running.is_some() || native.choosing.load(Ordering::Acquire) {
            return Err("busy");
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *running = Some(cancelled.clone());
        Ok(Self { native, cancelled })
    }
}
impl Drop for Probe<'_> {
    fn drop(&mut self) {
        if let Ok(mut running) = self.native.checking.lock() {
            *running = None;
        }
    }
}

fn probe_codex(package: &VerifiedPackage, cancelled: Arc<AtomicBool>) -> Result<Connection> {
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};
    if cancelled.load(Ordering::Acquire) {
        return Err("probe_cancelled");
    }
    codex_terminal::recheck(package)?;
    let ChildIo {
        mut process,
        mut stdin,
        stdout,
    } = crate::codex_job_windows::spawn_probe(&package.executable).map_err(|_| "probe_failed")?;
    let (tx, rx) = sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("goosedesk-codex-stdio".into())
        .spawn(move || {
            let reply = codex_connect::probe(
                &mut std::io::BufReader::new(stdout),
                &mut stdin,
                env!("CARGO_PKG_VERSION"),
            );
            drop(stdin);
            let _ = tx.send(reply);
        })
        .map_err(|_| "probe_failed")?;
    let started = Instant::now();
    let result = loop {
        if cancelled.load(Ordering::Acquire) {
            break Err("probe_cancelled");
        }
        if started.elapsed() >= PROBE_TIMEOUT {
            break Err("probe_timeout");
        }
        match rx.recv_timeout(Duration::from_millis(75)) {
            Ok(data) => break data.map_err(|_| "probe_failed"),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break Err("probe_failed"),
        }
    };
    if result.is_ok() {
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline && matches!(process.poll_success(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    process.terminate_tree();
    drop(process);
    // Terminating the job closes all its inherited pipe writers. Don't hold the UI
    // request hostage if an OS failure delayed the reader thread from unwinding.
    if worker.is_finished() {
        let _ = worker.join();
    }
    result
}

fn invalidate_connection(native: &Native) -> Result<()> {
    native.lock()?.confirmation.invalidate();
    *native.connection.lock().map_err(|_| "unavailable")? = Connection::Unchecked;
    Ok(())
}

#[tauri::command]
pub(crate) async fn codex_pick_cli_settings(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<SettingsView> {
    settings_origin(&window)?;
    if native.checking.lock().map_err(|_| "unavailable")?.is_some()
        || native.choosing.swap(true, Ordering::AcqRel)
    {
        return Err("busy");
    }
    let _checking = Checking(&native.choosing);
    let lang = native
        .settings
        .lock()
        .map_err(|_| "unavailable")?
        .lang
        .clone();
    if let Some(path) = pick(&window, &lang, Picker::CodexCli).await? {
        invalidate_connection(&native)?;
        *native.package.lock().map_err(|_| "unavailable")? = None;
        let verified = tauri::async_runtime::spawn_blocking(move || codex_terminal::check(&path))
            .await
            .map_err(|_| "unavailable")??;
        settings_origin(&window)?;
        *native.package.lock().map_err(|_| "unavailable")? = Some(Arc::new(verified));
    }
    settings_view(&native)
}

#[tauri::command]
pub(crate) async fn codex_connect(
    window: WebviewWindow,
    native: State<'_, Native>,
) -> Result<SettingsView> {
    settings_origin(&window)?;
    let operation = Probe::begin(&native)?;
    invalidate_connection(&native)?;
    let cached = native.package.lock().map_err(|_| "unavailable")?.clone();
    let package = match cached {
        Some(package) => package,
        None => {
            let found = tauri::async_runtime::spawn_blocking(codex_terminal::discover)
                .await
                .map_err(|_| "unavailable")??;
            settings_origin(&window)?;
            let package = Arc::new(found);
            *native.package.lock().map_err(|_| "unavailable")? = Some(package.clone());
            package
        }
    };
    let cancelled = operation.cancelled.clone();
    let result = tauri::async_runtime::spawn_blocking(move || probe_codex(&package, cancelled))
        .await
        .map_err(|_| "probe_failed")??;
    if operation.cancelled.load(Ordering::Acquire) {
        return Err("probe_cancelled");
    }
    settings_origin(&window)?;
    *native.connection.lock().map_err(|_| "unavailable")? = result;
    settings_view(&native)
}

/// Persist only a non-secret model identifier verified by the current local CLI.
#[tauri::command]
pub(crate) fn codex_set_default_model_settings(
    window: WebviewWindow,
    native: State<'_, Native>,
    model: Option<ModelId>,
) -> Result<SettingsView> {
    settings_origin(&window)?;
    if native.choosing.load(Ordering::Acquire)
        || native.checking.lock().map_err(|_| "unavailable")?.is_some()
    {
        return Err("busy");
    }
    let mut session = native.lock()?;
    let selected = codex_job::select_model(model, None, &verified_models(&native)?)?;
    let mut local = history()?;
    if selected != local.default_model {
        session.confirmation.invalidate();
        local.default_model = selected;
        save_history(&local)?;
    }
    drop(session);
    settings_view(&native)
}

#[cfg(test)]
mod project_folder_tests {
    use super::*;

    #[test]
    fn only_the_exact_bundled_folder_document_can_receive_private_controls() {
        let valid = Url::parse("http://tauri.localhost/project-folder-settings.html").unwrap();
        assert!(bundled_path(&valid, "/project-folder-settings.html"));
        for raw in [
            "http://127.0.0.1:4319/project-folder-settings.html",
            "https://tauri.localhost/project-folder-settings.html",
            "http://tauri.localhost:4321/project-folder-settings.html",
            "http://tauri.localhost/project-folder-settings.html?project=other",
            "http://tauri.localhost/project-folder-settings.html#root",
            "http://tauri.localhost/codex.html",
        ] {
            assert!(!bundled_path(
                &Url::parse(raw).unwrap(),
                "/project-folder-settings.html"
            ));
        }
    }

    #[test]
    fn plain_folder_and_git_binding_are_distinct_and_persist_without_touching_project_data() {
        let base = tempfile::tempdir().unwrap();
        let plain = base.path().join("local work");
        let git = base.path().join("git work");
        fs::create_dir_all(&plain).unwrap();
        fs::create_dir_all(git.join(".git")).unwrap();
        fs::write(git.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
        fs::write(plain.join("keep.txt"), b"ordinary local file").unwrap();

        let ordinary = pin_project_folder(&plain, false).unwrap().binding;
        let verified = pin_folder(&git).unwrap().binding;
        assert_eq!(ordinary.git_identity, [0; 16]);
        assert!(matches!(pin_folder(&plain), Err("unsupported_folder")));
        assert_ne!(verified.git_identity, [0; 16]);
        assert_eq!(pin_project_folder(&git, false).unwrap().binding, verified);
        assert!(matches!(
            pin_project_folder(Path::new(r"\\server\share\place"), false),
            Err("unsupported_folder")
        ));

        let private_file = base.path().join("isolated-history.json");
        let mut local = load_history(&private_file).unwrap();
        local.folders.insert("p-1".into(), ordinary.clone());
        local.folders.insert("p-2".into(), verified.clone());
        persist_history(&private_file, &local).unwrap();
        let mut loaded = load_history(&private_file).unwrap();
        assert_eq!(loaded.folders["p-1"], ordinary);
        assert_eq!(loaded.folders["p-2"], verified);

        loaded.folders.remove("p-1").unwrap();
        persist_history(&private_file, &loaded).unwrap();
        let loaded = load_history(&private_file).unwrap();
        assert!(!loaded.folders.contains_key("p-1"));
        assert_eq!(loaded.folders["p-2"], verified);
        assert_eq!(
            fs::read(plain.join("keep.txt")).unwrap(),
            b"ordinary local file"
        );
        assert!(git.join(".git/HEAD").is_file());
    }
}
