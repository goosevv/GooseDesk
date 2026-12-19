use crate::{ApiError, App, store};
use axum::{Json, extract::State};
use goosedesk_core::{
    Workspace,
    branch_recipe::{InsertRecipe, apply_recipe},
};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct InsertedRecipe {
    workspace: Workspace,
    inserted_ids: Vec<String>,
}

pub(super) async fn insert(
    State(state): State<App>,
    Json(request): Json<InsertRecipe>,
) -> Result<Json<InsertedRecipe>, ApiError> {
    let mut inserted_ids = Vec::new();
    let workspace = store(&state)?.mutate(request.base_revision, |mut workspace| {
        inserted_ids = apply_recipe(&mut workspace, &request)?;
        Ok(workspace)
    })?;
    Ok(Json(InsertedRecipe {
        workspace,
        inserted_ids,
    }))
}
