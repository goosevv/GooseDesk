//! Portable CLI and development entry point.
use goosedesk_server::runtime::{self, LocalService};
use std::{env, error::Error};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let port: u16 = env::var("GOOSEDESK_PORT")
        .unwrap_or_else(|_| "8787".into())
        .parse()?;
    let service = LocalService::open(
        port,
        runtime::app_data_path()?,
        runtime::web_path()?,
        runtime::seed_demo(),
    )?;
    println!("GooseDesk: {}", service.url());
    service.serve().await?;
    Ok(())
}
