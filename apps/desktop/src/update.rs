//! Native-only, user-triggered check/install endpoints. No executable download until install.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{Arc, Mutex, TryLockError},
    time::{Duration, Instant},
};
use uuid::Uuid;

use crate::{
    update_journal::{self, Pending as Journal, ResultNotice, Stage},
    update_verify::{self, Offer, UpdateError},
    window_policy::WindowPolicy,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, VerQueryValueW,
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const TOKEN_AGE: Duration = Duration::from_secs(15 * 60);
const CLEANUP_AGE: Duration = Duration::from_secs(48 * 60 * 60);
const UPDATE_PREFIX: &str = "goosedesk-update-";
const FILE_SHARE_READ: u32 = 0x0000_0001;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HEADER: &str = "x-goosedesk-update-window";
const JOURNAL: &str = "in-app-pending.json";
const RECEIPT: &str = "in-app-result.txt";
const HANDOFF_WAIT: Duration = Duration::from_secs(12);

#[derive(Clone)]
struct Update {
    app: tauri::AppHandle,
    flow: Arc<Mutex<Flow>>,
    policy: WindowPolicy,
}

#[derive(Default)]
struct Flow {
    pending: Option<Pending>,
    opening_installer: bool,
}

struct Pending {
    offer: Offer,
    token: String,
    checked_at: Instant,
}

#[derive(Serialize)]
struct LocalStatus {
    current_version: &'static str,
    previous_result: Option<ResultNotice>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Check {
    Current {
        current_version: &'static str,
    },
    Ready {
        current_version: &'static str,
        version: String,
        token: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Install {
    version: String,
    token: String,
}

struct Failure(StatusCode, String);
impl Failure {
    fn conflict() -> Self {
        Self(
            StatusCode::CONFLICT,
            "Повторите проверку обновлений и попробуйте снова.".into(),
        )
    }
    fn busy() -> Self {
        Self(
            StatusCode::CONFLICT,
            "Уже выполняется проверка или загрузка обновления.".into(),
        )
    }
}
impl From<UpdateError> for Failure {
    fn from(error: UpdateError) -> Self {
        Self(StatusCode::BAD_GATEWAY, error.to_string())
    }
}
impl From<JsonRejection> for Failure {
    fn from(error: JsonRejection) -> Self {
        Self(error.status(), "Некорректный запрос обновления.".into())
    }
}
impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error":self.1}))).into_response()
    }
}

pub fn routes(app: tauri::AppHandle, policy: WindowPolicy) -> Router {
    Router::new()
        .route("/api/update/status", get(status))
        .route("/api/update/check", post(check))
        .route("/api/update/install", post(install))
        .layer(DefaultBodyLimit::max(4096))
        .with_state(Update {
            app,
            flow: Arc::default(),
            policy,
        })
}

fn authorize(state: &Update, headers: &HeaderMap, mutation: bool) -> Result<(), Failure> {
    let one = |name: &str| {
        let all = headers.get_all(name);
        let mut entries = all.iter();
        let first = entries.next().map(|v| v.to_str()).transpose().ok()?;
        if entries.next().is_some() {
            return None;
        }
        Some(first)
    };
    if let (Some(host), Some(origin), Some(token)) = (one("host"), one("origin"), one(HEADER))
        && state.policy.authorizes(host, origin, token, mutation)
    {
        return Ok(());
    }
    Err(Failure(
        StatusCode::NOT_FOUND,
        "Native update is not available.".into(),
    ))
}

async fn status(
    State(state): State<Update>,
    headers: HeaderMap,
) -> Result<Json<LocalStatus>, Failure> {
    authorize(&state, &headers, false)?;
    let dir = update_dir().ok();
    let previous_result = dir.as_deref().and_then(|path| {
        let (physical, _pins) = crate::codex_native::pin_local_directories(path).ok()?;
        read_notice(&physical)
    });
    Ok(Json(LocalStatus {
        current_version: CURRENT,
        previous_result,
    }))
}

async fn check(
    State(state): State<Update>,
    headers: HeaderMap,
    body: Result<Json<Empty>, JsonRejection>,
) -> Result<Json<Check>, Failure> {
    authorize(&state, &headers, true)?;
    let _ = body?;
    let check = tokio::task::spawn_blocking(move || {
        let mut flow = state.flow.try_lock().map_err(lock_error)?;
        if flow.opening_installer {
            return Err(Failure::busy());
        }
        flow.pending = None;
        let Some(offer) = update_verify::check(CURRENT)? else {
            return Ok(Check::Current {
                current_version: CURRENT,
            });
        };
        let token = Uuid::new_v4().to_string();
        let reply = Check::Ready {
            current_version: CURRENT,
            version: offer.version.to_string(),
            token: token.clone(),
        };
        flow.pending = Some(Pending {
            offer,
            token,
            checked_at: Instant::now(),
        });
        Ok(reply)
    })
    .await
    .map_err(|_| Failure::conflict())??;
    Ok(Json(check))
}

async fn install(
    State(state): State<Update>,
    headers: HeaderMap,
    body: Result<Json<Install>, JsonRejection>,
) -> Result<Json<serde_json::Value>, Failure> {
    authorize(&state, &headers, true)?;
    let Json(request) = body?;
    if request.version.len() > 24 || request.token.len() != 36 {
        return Err(Failure::conflict());
    }
    let quiet = tokio::task::spawn_blocking(move || {
        let mut flow = state.flow.try_lock().map_err(lock_error)?;
        if flow.opening_installer {
            return Err(Failure::busy());
        }
        let ready = flow.pending.as_ref().ok_or_else(Failure::conflict)?;
        if ready.checked_at.elapsed() > TOKEN_AGE
            || ready.token != request.token
            || ready.offer.version.to_string() != request.version
        {
            return Err(Failure::conflict());
        }
        let quiet = launch(&ready.offer)?;
        flow.pending = None;
        flow.opening_installer = true;

        // Do not keep the server window open while Setup waits to upgrade it.
        // A short delay permits delivery of the RPC response before closing.
        let app = state.app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(600)).await;
            app.exit(0);
        });
        Ok::<_, Failure>(quiet)
    })
    .await
    .map_err(|_| Failure::conflict())??;
    Ok(Json(
        serde_json::json!({"status":if quiet{"committing"}else{"starting"}}),
    ))
}

fn lock_error<T>(error: TryLockError<T>) -> Failure {
    match error {
        TryLockError::WouldBlock => Failure::busy(),
        TryLockError::Poisoned(_) => Failure::conflict(),
    }
}

fn update_dir() -> Result<PathBuf, UpdateError> {
    let home = std::env::var_os("LOCALAPPDATA").ok_or(UpdateError::Install)?;
    Ok(PathBuf::from(home).join("GooseDesk").join("updates"))
}

fn pin_update_dir() -> Result<(PathBuf, Vec<File>), UpdateError> {
    let path = update_dir()?;
    let container = path.parent().ok_or(UpdateError::Install)?;
    let home = container.parent().ok_or(UpdateError::Install)?;
    let (_, mut pins) =
        crate::codex_native::pin_local_directories(home).map_err(|_| UpdateError::Install)?;
    // Create only one child beneath a directory already pinned by handles.
    for stage in [container, path.as_path()] {
        if let Err(err) = fs::create_dir(stage)
            && err.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(UpdateError::Install);
        }
        let (_, mut lease) =
            crate::codex_native::pin_local_directories(stage).map_err(|_| UpdateError::Install)?;
        pins.append(&mut lease);
    }
    Ok((path, pins))
}

fn clean_old_installers(dir: &Path) {
    let Ok(entries) = dir.read_dir() else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let recognized = name
            .strip_prefix(UPDATE_PREFIX)
            .and_then(|x| x.strip_suffix(".exe"))
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()));
        if recognized
            && entry.file_type().is_ok_and(|kind| kind.is_file())
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= CLEANUP_AGE)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn launch(offer: &Offer) -> Result<bool, UpdateError> {
    let (dir, _pins) = pin_update_dir()?;
    clean_old_installers(&dir);
    let mut temporary = tempfile::Builder::new()
        .prefix(UPDATE_PREFIX)
        .suffix(".exe")
        .rand_bytes(16)
        .tempfile_in(&dir)
        .map_err(|_| UpdateError::Install)?;
    update_verify::download(offer, temporary.as_file_mut())?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|_| UpdateError::Install)?;

    let (writer, path) = temporary.keep().map_err(|_| UpdateError::Install)?;
    drop(writer);
    let result = (|| {
        // Hold a read-only handle which denies write/delete access throughout
        // verification and CreateProcess. The exact local path is generated by us.
        let locked = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
            .map_err(|_| UpdateError::Install)?;
        let kind = locked.metadata().map_err(|_| UpdateError::Install)?;
        if !kind.is_file() || kind.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(UpdateError::Install);
        }
        update_verify::verify_bytes(&locked, std::io::sink(), offer)?;
        let mut command = Command::new(&path);
        command
            .arg(format!("/GOOSEDESK_WAIT_PID={}", std::process::id()))
            .current_dir(&dir)
            .creation_flags(CREATE_NO_WINDOW);
        let quiet = installed() && signed_protocol_v1(&path);
        if quiet {
            let pending = Journal {
                nonce: Uuid::new_v4().to_string(),
                target: offer.version.to_string(),
            };
            create_journal(&dir, &pending)?;
            command
                .arg("/GOOSEDESK_INAPP=1")
                .arg(format!("/GOOSEDESK_RECEIPT={}", pending.nonce));
            let result = command
                .spawn()
                .map_err(|_| UpdateError::Install)
                .and_then(|mut child| wait_for_receipt(&dir, &pending, &mut child));
            if result.is_err() {
                let _ = fs::remove_file(dir.join(JOURNAL));
            }
            result?;
        } else {
            drop(command.spawn().map_err(|_| UpdateError::Install)?);
        }
        drop(locked);
        Ok(quiet)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&path);
    }
    result
}

fn installed() -> bool {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
    };
    let wide = |v: &str| {
        v.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GooseDesk");
    let property = wide("InstallLocation");
    let mut location = [0u16; 1024];
    let mut len = 2048u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            property.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            location.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if result != 0 || len < 4 || len > 2048 || len % 2 != 0 {
        return false;
    }
    let root = PathBuf::from(std::ffi::OsString::from_wide(
        &location[..(len / 2 - 1) as usize],
    ));
    // Validate every directory component using the existing fixed-drive,
    // no-reparse-point verifier rather than following an arbitrary registry path.
    let Ok((physical, _pins)) = crate::codex_native::pin_local_directories(&root.join("app"))
    else {
        return false;
    };
    if !root.join("Uninstall.exe").is_file() {
        return false;
    }
    let current = std::env::current_exe()
        .ok()
        .and_then(|p| fs::canonicalize(p).ok());
    let expected = fs::canonicalize(physical.join("GooseDesk.exe")).ok();
    current.is_some() && current == expected
}

fn signed_protocol_v1(path: &Path) -> bool {
    let file: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut unused = 0;
    let length = unsafe { GetFileVersionInfoSizeW(file.as_ptr(), &mut unused) };
    if length == 0 || length > 256 * 1024 {
        return false;
    }
    let mut bytes = vec![0u16; (length as usize).div_ceil(2)];
    if unsafe { GetFileVersionInfoW(file.as_ptr(), 0, length, bytes.as_mut_ptr().cast()) } == 0 {
        return false;
    }
    let query: Vec<u16> = r"\StringFileInfo\040904b0\GooseDeskUpdateProtocol"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut value = std::ptr::null_mut();
    let mut len = 0;
    let found =
        unsafe { VerQueryValueW(bytes.as_ptr().cast(), query.as_ptr(), &mut value, &mut len) };
    if found == 0 || value.is_null() || len != 2 {
        return false;
    }
    // The committed value is exactly the null-terminated UTF-16 string "1".
    let start = bytes.as_ptr() as usize;
    let addr = value as usize;
    if addr < start || addr.saturating_add(4) > start + length as usize || addr % 2 != 0 {
        return false;
    }
    unsafe { std::slice::from_raw_parts(value.cast::<u16>(), 2) == [b'1' as u16, 0] }
}

fn bounded_text(dir: &Path, name: &str, max: u64) -> Option<String> {
    let path = dir.join(name);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || meta.len() > max
    {
        return None;
    }
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn create_journal(dir: &Path, pending: &Journal) -> Result<(), UpdateError> {
    let temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| UpdateError::Install)?;
    serde_json::to_writer(temp.as_file(), pending).map_err(|_| UpdateError::Install)?;
    temp.as_file()
        .sync_all()
        .map_err(|_| UpdateError::Install)?;
    temp.persist(dir.join(JOURNAL))
        .map_err(|_| UpdateError::Install)?;
    Ok(())
}

fn wait_for_receipt(dir: &Path, pending: &Journal, child: &mut Child) -> Result<(), UpdateError> {
    let start = Instant::now();
    loop {
        if let Some(stage) = bounded_text(dir, RECEIPT, 128)
            .as_deref()
            .and_then(|text| update_journal::receipt(text, pending))
        {
            return if stage == Stage::Ready
                && child
                    .try_wait()
                    .map_err(|_| UpdateError::Install)?
                    .is_none()
            {
                Ok(())
            } else {
                Err(UpdateError::Install)
            };
        }
        if child
            .try_wait()
            .map_err(|_| UpdateError::Install)?
            .is_some()
        {
            return Err(UpdateError::Install);
        }
        if start.elapsed() >= HANDOFF_WAIT {
            // Still before the old instance has exited. Never kill a committing installer.
            let _ = child.kill();
            let _ = child.wait();
            return Err(UpdateError::Install);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn read_notice(dir: &Path) -> Option<ResultNotice> {
    let pending: Journal = serde_json::from_str(&bounded_text(dir, JOURNAL, 512)?).ok()?;
    let text = bounded_text(dir, RECEIPT, 128)?;
    let result = update_journal::report(&text, &pending, CURRENT)?;
    // Read exactly once across restarts. Other receipts/tokens are ignored.
    if fs::remove_file(dir.join(JOURNAL)).is_err() {
        return None;
    }
    let _ = fs::remove_file(dir.join(RECEIPT));
    Some(result)
}
