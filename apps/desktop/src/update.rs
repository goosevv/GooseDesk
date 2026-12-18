//! Native-only, user-triggered check/install endpoints. No executable download until install.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, TryLockError},
    time::{Duration, Instant},
};
use uuid::Uuid;

use crate::update_verify::{self, Offer, UpdateError};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const TOKEN_AGE: Duration = Duration::from_secs(15 * 60);
const CLEANUP_AGE: Duration = Duration::from_secs(48 * 60 * 60);
const UPDATE_PREFIX: &str = "goosedesk-update-";
const FILE_SHARE_READ: u32 = 0x0000_0001;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
struct Update {
    app: tauri::AppHandle,
    flow: Arc<Mutex<Flow>>,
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

pub fn routes(app: tauri::AppHandle) -> Router {
    Router::new()
        .route("/api/update/status", get(status))
        .route("/api/update/check", post(check))
        .route("/api/update/install", post(install))
        .layer(DefaultBodyLimit::max(4096))
        .with_state(Update {
            app,
            flow: Arc::default(),
        })
}

async fn status() -> Json<LocalStatus> {
    Json(LocalStatus {
        current_version: CURRENT,
    })
}

async fn check(
    State(state): State<Update>,
    body: Result<Json<Empty>, JsonRejection>,
) -> Result<Json<Check>, Failure> {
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
    body: Result<Json<Install>, JsonRejection>,
) -> Result<Json<serde_json::Value>, Failure> {
    let Json(request) = body?;
    if request.version.len() > 24 || request.token.len() != 36 {
        return Err(Failure::conflict());
    }
    tokio::task::spawn_blocking(move || {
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
        launch(&ready.offer)?;
        flow.pending = None;
        flow.opening_installer = true;

        // Do not keep the server window open while Setup waits to upgrade it.
        // A short delay permits delivery of the RPC response before closing.
        let app = state.app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(450)).await;
            app.exit(0);
        });
        Ok::<_, Failure>(())
    })
    .await
    .map_err(|_| Failure::conflict())??;
    Ok(Json(serde_json::json!({"status":"starting"})))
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

fn launch(offer: &Offer) -> Result<(), UpdateError> {
    let dir = update_dir()?;
    fs::create_dir_all(&dir).map_err(|_| UpdateError::Install)?;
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
            .open(&path)
            .map_err(|_| UpdateError::Install)?;
        update_verify::verify_bytes(&locked, std::io::sink(), offer)?;
        let child = Command::new(&path)
            .arg(format!("/GOOSEDESK_WAIT_PID={}", std::process::id()))
            .current_dir(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|_| UpdateError::Install)?;
        drop(child);
        drop(locked);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&path);
    }
    result
}
