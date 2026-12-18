//! Shared loopback runtime for the portable CLI and the native Windows wrapper.
use goosedesk_storage::{StorageError, Store};
use std::{
    env, fs, io,
    net::{Ipv4Addr, SocketAddr, TcpListener},
    path::{Path, PathBuf},
};
use thiserror::Error;

/// Separate from portable launcher's 4318. Stable so WebView settings persist.
pub const NATIVE_PORT: u16 = 4319;

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error(
        "Cannot start GooseDesk on local port {port}. Close any other GooseDesk window and try again."
    )]
    Listener {
        port: u16,
        #[source]
        source: io::Error,
    },
    #[error("Local app-data directory unavailable. Set GOOSEDESK_DB_PATH.")]
    DataDirectory,
    #[error("GooseDesk UI files are missing. Reinstall GooseDesk or rebuild crates/ui.")]
    WebDirectory,
    #[error("GOOSEDESK_WEB_DIR does not contain index.html.")]
    WebOverride,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// The socket is reserved synchronously before the front end loads its URL.
/// A port in use is an error, never a fallback to an unrelated listener.
pub struct LocalService {
    listener: TcpListener,
    address: SocketAddr,
    store: Store,
    web: PathBuf,
}

impl LocalService {
    pub fn native() -> Result<Self, RuntimeError> {
        Self::open(NATIVE_PORT, app_data_path()?, web_path()?, seed_demo())
    }

    pub fn open(
        port: u16,
        db: PathBuf,
        web: PathBuf,
        seed_demo: bool,
    ) -> Result<Self, RuntimeError> {
        if !has_index(&web) {
            return Err(RuntimeError::WebDirectory);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|source| RuntimeError::Listener { port, source })?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        ensure_private_database(&db)?;
        let store = Store::open(&db, seed_demo)?;
        Ok(Self {
            listener,
            address,
            store,
            web,
        })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    pub async fn serve(self) -> Result<(), RuntimeError> {
        self.serve_with(axum::Router::new()).await
    }

    pub async fn serve_with(self, extra: axum::Router) -> Result<(), RuntimeError> {
        let socket = tokio::net::TcpListener::from_std(self.listener)?;
        axum::serve(
            socket,
            crate::router_with_extra(self.store, self.web, self.address.port(), extra),
        )
        .await?;
        Ok(())
    }
}

pub fn seed_demo() -> bool {
    env::var("GOOSEDESK_SEED_DEMO").map_or(true, |s| s != "0")
}

pub fn app_data_path() -> Result<PathBuf, RuntimeError> {
    if let Some(path) = env::var_os("GOOSEDESK_DB_PATH") {
        return Ok(path.into());
    }
    let directory = if cfg!(windows) {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }
    .ok_or(RuntimeError::DataDirectory)?
    .join("GooseDesk");
    Ok(existing_or_default_db(&directory))
}

fn existing_or_default_db(directory: &Path) -> PathBuf {
    // v0.1.0 Windows used workspace.sqlite via the portable launcher;
    // older developer CLI runners defaulted to workspace.sqlite3.
    let portable = directory.join("workspace.sqlite");
    let prior_cli = directory.join("workspace.sqlite3");
    if !portable.exists() && prior_cli.is_file() {
        prior_cli
    } else {
        portable
    }
}

fn ensure_private_database(db: &Path) -> Result<(), RuntimeError> {
    if let Some(parent) = db.parent().filter(|p| !p.as_os_str().is_empty()) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut dir = fs::DirBuilder::new();
            dir.recursive(true).mode(0o700).create(parent)?;
        }
        #[cfg(not(unix))]
        fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(db)?;
    }
    Ok(())
}

fn has_index(path: &Path) -> bool {
    path.join("index.html").is_file()
}

pub fn web_path() -> Result<PathBuf, RuntimeError> {
    if let Some(overridden) = env::var_os("GOOSEDESK_WEB_DIR").map(PathBuf::from) {
        if has_index(&overridden) {
            return Ok(overridden);
        }
        return Err(RuntimeError::WebOverride);
    }
    if let Some(portable) = env::current_exe()?.parent().map(|p| p.join("web"))
        && has_index(&portable)
    {
        return Ok(portable);
    }
    let relative = PathBuf::from("crates/ui/dist");
    if has_index(&relative) {
        return Ok(relative);
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/ui/dist");
    if has_index(&source) {
        return Ok(source);
    }
    Err(RuntimeError::WebDirectory)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory() -> PathBuf {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("goosedesk-runtime-{now}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn picks_saved_portable_db_and_reuses_old_cli_when_only_one_exists() {
        let dir = test_directory();
        let portable = dir.join("workspace.sqlite");
        let old = dir.join("workspace.sqlite3");
        assert_eq!(existing_or_default_db(&dir), portable);
        fs::write(&old, b"").unwrap();
        assert_eq!(existing_or_default_db(&dir), old);
        fs::write(&portable, b"").unwrap();
        assert_eq!(existing_or_default_db(&dir), portable);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn runtime_owns_loopback_port_before_launch_and_fails_on_collision() {
        let dir = test_directory();
        fs::write(dir.join("index.html"), "<title>GooseDesk</title>").unwrap();
        let service = LocalService::open(0, dir.join("old.sqlite"), dir.clone(), false).unwrap();
        assert!(service.url().starts_with("http://127.0.0.1:"));
        let port = service.address.port();
        let err = LocalService::open(port, dir.join("other.sqlite"), dir.clone(), false);
        assert!(matches!(err, Err(RuntimeError::Listener {port: p, ..}) if p == port));
        assert!(!dir.join("other.sqlite").exists());
        drop(service);
        fs::remove_dir_all(dir).unwrap();
    }
}
