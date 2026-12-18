//! Transfer over the guarded loopback JSON API, not a filesystem or network API.
use super::{ApiError, App, store};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use goosedesk_core::transfer::{Bundle, MAX_BUNDLE_BYTES, Offset};
use goosedesk_storage::transfer::{Applied, Preview, Recovery};
use serde::Deserialize;

// A file is capped at 8 MiB. The import envelope additionally holds up to
// 10,000 current card offsets for the destination's local recovery copy.
const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/transfer/export", post(export))
        .route("/api/transfer/preview", post(preview))
        .route(
            "/api/transfer/import",
            post(import).layer(DefaultBodyLimit::max(MAX_IMPORT_BYTES)),
        )
        .route("/api/transfer/recovery", get(recovery))
        .route("/api/transfer/recover", post(recover))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    base_revision: u64,
    #[serde(default)]
    positions: Vec<Offset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    base_revision: u64,
    bundle: Bundle,
    #[serde(default)]
    current_positions: Vec<Offset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recover {
    base_revision: u64,
    #[serde(default)]
    current_positions: Vec<Offset>,
}

fn portable_json(bundle: &Bundle) -> Result<Vec<u8>, ApiError> {
    let bytes = serde_json::to_vec(bundle).map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not encode workspace transfer",
        )
    })?;
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Workspace bundle exceeds the 8 MiB limit",
        ));
    }
    Ok(bytes)
}

async fn export(
    State(app): State<App>,
    body: Result<Json<Export>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(args) = body?;
    let bundle = store(&app)?.export_transfer(args.base_revision, args.positions)?;
    let bytes = portable_json(&bundle)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response())
}

async fn preview(
    State(app): State<App>,
    body: Result<Json<Bundle>, JsonRejection>,
) -> Result<Json<Preview>, ApiError> {
    let Json(bundle) = body?;
    Ok(Json(store(&app)?.preview_transfer(bundle)?))
}

async fn import(
    State(app): State<App>,
    body: Result<Json<Import>, JsonRejection>,
) -> Result<Json<Applied>, ApiError> {
    let Json(args) = body?;
    portable_json(&args.bundle)?;
    Ok(Json(store(&app)?.import_transfer(
        args.base_revision,
        args.bundle,
        args.current_positions,
    )?))
}

async fn recovery(State(app): State<App>) -> Result<Json<Recovery>, ApiError> {
    Ok(Json(store(&app)?.transfer_recovery()?))
}

async fn recover(
    State(app): State<App>,
    body: Result<Json<Recover>, JsonRejection>,
) -> Result<Json<Applied>, ApiError> {
    let Json(args) = body?;
    Ok(Json(store(&app)?.recover_transfer(
        args.base_revision,
        args.current_positions,
    )?))
}
