//! The map can open one review window by ID. Only that bundled window can use
//! the folder/confirmation commands; neither the browser HTTP service nor its
//! caption nonce can request process execution.
use crate::codex_job::{
    self, Card, Confirmation, JobRecord, ModelId, Prepared, Scope, State as JobState, WorkingFolder,
};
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
    time::Instant,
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
const MAP: &str = "http://127.0.0.1:4327/";
type Result<T> = std::result::Result<T, &'static str>;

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
    scope: Option<Scope>,
    confirmation: Confirmation,
}
#[derive(Default)]
pub(crate) struct Native {
    session: Mutex<Session>,
    choosing: AtomicBool,
    active: Mutex<Option<Active>>,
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

fn bundled(url: &Url) -> bool {
    url.scheme() == "http"
        && url.host_str() == Some("tauri.localhost")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/codex.html"
        && url.query().is_none()
}

fn review(window: &WebviewWindow) -> Result<()> {
    if window.label() == REVIEW && window.url().is_ok_and(|uri| bundled(&uri)) {
        Ok(())
    } else {
        Err("origin_denied")
    }
}

fn history_path() -> Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("unavailable")?;
    Ok(PathBuf::from(root)
        .join("GooseDesk Codex Preview")
        .join("codex-local.json"))
}

fn history() -> Result<History> {
    let path = history_path()?;
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
        Ok(meta) if meta.is_file() && !reparse(&meta) && meta.len() < 512 * 1024 => {
            let bytes = fs::read(path).map_err(|_| "unavailable")?;
            serde_json::from_slice(&bytes).map_err(|_| "unavailable")
        }
        _ => Err("unavailable"),
    }
}

fn save_history(data: &History) -> Result<()> {
    let path = history_path()?;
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

fn reparse(meta: &fs::Metadata) -> bool {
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

fn pin_folder(input: &Path) -> Result<FolderLease> {
    // Only canonical local fixed-drive Git roots. Reject any reparse component
    // explicitly instead of chasing junctions/links, including linked Git roots.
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
    let identity = folder_id(pinned.last().ok_or("unsupported_folder")?)?;
    pinned.push(pin_directory(&partial.join(".git"))?);
    let git_identity = folder_id(pinned.last().ok_or("unsupported_folder")?)?;
    if git_identity.VolumeSerialNumber != identity.VolumeSerialNumber {
        return Err("unsupported_folder");
    }
    let head = fs::symlink_metadata(partial.join(".git").join("HEAD"))
        .map_err(|_| "unsupported_folder")?;
    if !head.is_file() || reparse(&head) {
        return Err("unsupported_folder");
    }
    let canonical = fs::canonicalize(&partial).map_err(|_| "unsupported_folder")?;
    let storage = history_path()?;
    let settings_dir = storage.parent().ok_or("unavailable")?;
    let settings = match fs::canonicalize(settings_dir) {
        Ok(path) => path,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::canonicalize(settings_dir.parent().ok_or("unavailable")?)
                .map_err(|_| "unavailable")?
                .join("GooseDesk Codex Preview")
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
            git_identity: git_identity.FileId.Identifier,
        },
        _pinned: pinned,
    })
}

fn picker(parent: HWND, lang: &str) -> Result<Option<WorkingFolder>> {
    let label = match lang {
        "uk" => "Виберіть кореневу папку Git-проєкту",
        "en" => "Choose the root folder of this Git project",
        _ => "Выберите корневую папку Git-проекта",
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
    identify_folder(&PathBuf::from(OsString::from_wide(&path[..end]))).map(Some)
}

#[tauri::command]
pub(crate) async fn codex_open_review(
    window: WebviewWindow,
    app: AppHandle,
    scope: Scope,
) -> Result<()> {
    if window.label() != "goosedesk" || window.url().map_or(true, |url| url.as_str() != MAP) {
        return Err("origin_denied");
    }
    let app_scope = app.state::<Native>();
    {
        let mut session = app_scope.lock()?;
        if let Some(open) = session.scope.as_ref() {
            let _ = app
                .get_webview_window(REVIEW)
                .and_then(|w| w.set_focus().ok());
            return if open == &scope {
                Ok(())
            } else {
                Err("review_open")
            };
        }
        snapshot(&scope)?;
        session.scope = Some(scope);
        session.confirmation.invalidate();
    }
    let candidate = WebviewWindowBuilder::new(&app, REVIEW, WebviewUrl::App("codex.html".into()))
        .title("GooseDesk · Codex")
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
    card: Card,
    lang: String,
    dark: bool,
    folder: Option<String>,
    folder_invalid: bool,
    previous: Vec<ResumeOption>,
    models: Vec<ModelId>,
    default_model: Option<ModelId>,
    run_enabled: bool,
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

fn view_state(scope: &Scope, native: &Native) -> Result<Review> {
    let data = history()?;
    let folder = data.folders.get(&scope.project);
    let current = folder.and_then(|f| identify_folder(&f.path).ok().filter(|checked| checked == f));
    let recent = data
        .records
        .iter()
        .find(|row| {
            row.project == scope.project && row.tree == scope.tree && row.node == scope.node
        })
        .map(|row| row.state.clone());
    let previous = data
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
        card: snapshot(scope)?,
        lang: scope.lang.clone(),
        dark: scope.dark,
        folder: folder.map(|value| value.path.to_string_lossy().to_string()),
        folder_invalid: folder.is_some() && current.is_none(),
        previous,
        models: verified_models(),
        default_model: data.default_model,
        run_enabled: certified_cli().is_some(),
        busy: active.is_some(),
        active_for_card,
        recent,
    })
}

#[tauri::command]
pub(crate) fn codex_review(window: WebviewWindow, native: State<'_, Native>) -> Result<Review> {
    review(&window)?;
    view_state(
        native.lock()?.scope.as_ref().ok_or("missing_card")?,
        &native,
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
    let scope = {
        let mut session = native.lock()?;
        session.confirmation.invalidate();
        session.scope.clone().ok_or("missing_card")?
    };
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    let owner = window.clone();
    let lang = scope.lang.clone();
    window
        .run_on_main_thread(move || {
            let result = owner
                .hwnd()
                .map_err(|_| "unavailable")
                .and_then(|h| picker(h.0, &lang));
            let _ = send.send(result);
        })
        .map_err(|_| "unavailable")?;
    let selected =
        tauri::async_runtime::spawn_blocking(move || receive.recv().map_err(|_| "unavailable"))
            .await
            .map_err(|_| "unavailable")???;
    let session = native.lock()?;
    if session.scope.as_ref() != Some(&scope) {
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
    view_state(&scope, &native)
}

// Preview only: synthetic IDs for the picker. No installed Codex is discovered.
fn verified_models() -> Vec<ModelId> {
    ["demo-sol", "demo-nova"]
        .into_iter()
        .filter_map(|id| ModelId::try_from(id.to_owned()).ok())
        .collect()
}

#[tauri::command]
pub(crate) fn codex_set_default_model(
    window: WebviewWindow,
    native: State<'_, Native>,
    model: Option<ModelId>,
) -> Result<Review> {
    review(&window)?;
    let mut session = native.lock()?;
    if native.active.lock().map_err(|_| "unavailable")?.is_some()
        || native.choosing.load(Ordering::Acquire)
    {
        return Err("busy");
    }
    let scope = session.scope.clone().ok_or("missing_card")?;
    let model = codex_job::select_model(model, None, &verified_models())?;
    session.confirmation.invalidate();
    let mut local = history()?;
    if local.default_model != model {
        local.default_model = model;
        save_history(&local)?;
    }
    view_state(&scope, &native)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Draft {
    revision: u64,
    prompt: String,
    previous_job: Option<String>,
    model: Option<ModelId>,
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
    session.confirmation.invalidate();
    let scope = session.scope.clone().ok_or("missing_card")?;
    if snapshot(&scope)?.revision != draft.revision {
        return Err("review_changed");
    }
    let local = history()?;
    let folder = local
        .folders
        .get(&scope.project)
        .ok_or("unsupported_folder")?;
    if &identify_folder(&folder.path)? != folder {
        return Err("review_changed");
    }
    let previous = draft
        .previous_job
        .map(|id| {
            local
                .records
                .iter()
                .find(|row| row.id == id && row.resumable_for(&scope, folder))
                .ok_or("bad_resume")
        })
        .transpose()?;
    let model = codex_job::select_model(draft.model, previous, &verified_models())?;
    let resume = previous.and_then(|row| row.session.clone());
    let token = uuid::Uuid::new_v4().to_string();
    session.confirmation.issue(
        token.clone(),
        Prepared {
            scope,
            revision: draft.revision,
            folder: folder.clone(),
            prompt: draft.prompt,
            resume,
            model: model.clone(),
        },
        Instant::now(),
    )?;
    Ok(ReviewedTask {
        ticket: token,
        model,
    })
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

#[tauri::command]
pub(crate) fn codex_start(
    window: WebviewWindow,
    native: State<'_, Native>,
    ticket: String,
) -> Result<()> {
    review(&window)?;
    let mut session = native.lock()?;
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

#[tauri::command]
pub(crate) fn codex_cancel(
    window: WebviewWindow,
    native: State<'_, Native>,
    job: bool,
) -> Result<()> {
    review(&window)?;
    let mut session = native.lock()?;
    session.confirmation.invalidate();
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
