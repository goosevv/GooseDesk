//! Guarded local API. Capture from an authoritative source, not a client-supplied tree.
use super::{ApiError, App, store};
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use goosedesk_storage::templates::{TemplateDetail, TemplateSummary};
use serde::Deserialize;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/branch-templates", get(list).post(save))
        .route("/api/branch-templates/{id}", get(detail).delete(remove))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    base_revision: u64,
    project_id: String,
    tree_id: String,
    node_id: String,
    name: String,
}
async fn save(
    State(app): State<App>,
    body: Result<Json<Capture>, JsonRejection>,
) -> Result<Json<TemplateSummary>, ApiError> {
    let Json(a) = body?;
    Ok(Json(store(&app)?.save_template(
        a.base_revision,
        &a.project_id,
        &a.tree_id,
        &a.node_id,
        &a.name,
    )?))
}
async fn list(State(app): State<App>) -> Result<Json<Vec<TemplateSummary>>, ApiError> {
    Ok(Json(store(&app)?.list_templates()?))
}
fn missing() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "This template no longer exists")
}
async fn detail(
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<Json<TemplateDetail>, ApiError> {
    Ok(Json(store(&app)?.get_template(id)?.ok_or_else(missing)?))
}
async fn remove(State(app): State<App>, Path(id): Path<i64>) -> Result<StatusCode, ApiError> {
    if store(&app)?.delete_template(id)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(missing())
    }
}
