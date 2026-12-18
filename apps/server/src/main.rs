//! Portable entry point. No account, external connection or remote listener.
use goosedesk_storage::Store;
use std::{
    env,
    error::Error,
    fs,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};
use tokio::net::TcpListener;

fn data_path() -> Result<PathBuf, Box<dyn Error>> {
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
    .ok_or("Local app-data directory unavailable; set GOOSEDESK_DB_PATH.")?;
    Ok(directory.join("GooseDesk").join("workspace.sqlite"))
}

fn has_index(path: &Path) -> bool {
    path.join("index.html").is_file()
}

fn web_dir() -> Result<PathBuf, Box<dyn Error>> {
    let override_dir = env::var_os("GOOSEDESK_WEB_DIR").map(PathBuf::from);
    if let Some(overridden) = override_dir {
        if has_index(&overridden) {
            return Ok(overridden);
        }
        return Err("GOOSEDESK_WEB_DIR does not contain index.html.".into());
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
    Err(
        "UI is not built. Build crates/ui or set GOOSEDESK_WEB_DIR to its exported web directory."
            .into(),
    )
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let port: u16 = env::var("GOOSEDESK_PORT")
        .unwrap_or_else(|_| "4318".into())
        .parse()?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let web = web_dir()?;
    let db = data_path()?;
    let socket = TcpListener::bind(addr).await?;
    let actual = socket.local_addr()?;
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
            .open(&db)?;
    }
    let seed_demo = env::var("GOOSEDESK_SEED_DEMO").map_or(true, |s| s != "0");
    let store = Store::open(&db, seed_demo)?;
    println!("GooseDesk: http://{}", actual);
    axum::serve(socket, goosedesk_server::router(store, web, actual.port())).await?;
    Ok(())
}
