use crate::model::Workspace;
use gloo_net::http::{Request, Response};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Error {
    pub status: Option<u16>,
    pub detail: String,
}
pub(super) fn net(error: impl std::fmt::Display) -> Error {
    Error {
        status: None,
        detail: error.to_string(),
    }
}
pub(super) async fn checked(response: Response) -> Result<Response, Error> {
    if response.ok() {
        return Ok(response);
    }
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let msg: String = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("error")
                .or_else(|| v.get("message"))
                .and_then(|x| x.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| {
            if body.trim_start().starts_with('<') {
                String::new()
            } else {
                body
            }
        });
    Err(Error {
        status: Some(status),
        detail: msg.chars().take(450).collect(),
    })
}
fn loc(project: &str, tree: &str) -> String {
    format!(
        "project_id={}&tree_id={}",
        js_sys::encode_uri_component(project),
        js_sys::encode_uri_component(tree)
    )
}
pub(super) async fn decode<T: for<'de> Deserialize<'de>>(response: Response) -> Result<T, Error> {
    checked(response).await?.json().await.map_err(net)
}
pub async fn load() -> Result<Workspace, Error> {
    decode(Request::get("/api/workspace").send().await.map_err(net)?).await
}
pub async fn save(workspace: Workspace) -> Result<Workspace, Error> {
    decode(
        Request::put("/api/workspace")
            .json(&workspace)
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn export(
    project: &str,
    tree: &str,
    format: &str,
    scope: Option<&str>,
) -> Result<String, Error> {
    let mut url = format!("/api/export?{}&format={format}", loc(project, tree));
    if let Some(scope) = scope {
        url.push_str(&format!(
            "&scope_node_id={}",
            js_sys::encode_uri_component(scope)
        ));
    }
    checked(Request::get(&url).send().await.map_err(net)?)
        .await?
        .text()
        .await
        .map_err(net)
}
pub async fn tree_markdown(
    project: &str,
    tree: &str,
    include_title: bool,
    include_statuses: bool,
) -> Result<String, Error> {
    if include_title && include_statuses {
        return export(project, tree, "markdown", None).await;
    }
    let url = format!(
        "/api/export?{}&format=tree_markdown&include_tree_title={include_title}&include_statuses={include_statuses}",
        loc(project, tree)
    );
    checked(Request::get(&url).send().await.map_err(net)?)
        .await?
        .text()
        .await
        .map_err(net)
}
pub async fn baseline(project: &str, tree: &str) -> Result<(), Error> {
    checked(
        Request::post(&format!("/api/baseline?{}", loc(project, tree)))
            .send()
            .await
            .map_err(net)?,
    )
    .await
    .map(|_| ())
}
#[derive(Clone, Deserialize)]
pub struct Preview {
    pub changes: Vec<String>,
    #[serde(default)]
    pub changes_en: Vec<String>,
    #[serde(default)]
    pub changes_uk: Vec<String>,
    pub workspace: Workspace,
    #[serde(default)]
    pub affected_node_ids: Vec<String>,
}
pub async fn preview(patch: &Value) -> Result<Preview, Error> {
    decode(
        Request::post("/api/patch/preview")
            .json(patch)
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn apply(patch: &Value) -> Result<Workspace, Error> {
    decode(
        Request::post("/api/patch/apply")
            .json(patch)
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
#[derive(Clone, Copy, Deserialize)]
pub(crate) struct UndoState {
    pub(crate) revision: u64,
    pub(crate) available: bool,
}
pub(crate) async fn undo_state() -> Result<UndoState, Error> {
    decode(
        Request::get("/api/workspace/undo-state")
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn undo(revision: u64) -> Result<Workspace, Error> {
    decode(
        Request::post(&format!("/api/undo?base_revision={revision}"))
            .send()
            .await
            .map_err(net)?,
    )
    .await
}

#[derive(Clone, Deserialize)]
pub struct Checkpoint {
    pub id: String,
    pub title: String,
    pub revision: u64,
    pub created_at: String,
    pub node_id: Option<String>,
}
#[derive(Deserialize)]
struct Checkpoints {
    checkpoints: Vec<Checkpoint>,
}

pub async fn checkpoints(project: &str, tree: &str) -> Result<Vec<Checkpoint>, Error> {
    let url = format!("/api/checkpoints?{}", loc(project, tree));
    decode::<Checkpoints>(Request::get(&url).send().await.map_err(net)?)
        .await
        .map(|reply| reply.checkpoints)
}
pub async fn checkpoint_preview(checkpoint_id: &str, base_revision: u64) -> Result<Preview, Error> {
    let body =
        serde_json::json!({ "checkpoint_id": checkpoint_id, "base_revision": base_revision });
    decode(
        Request::post("/api/checkpoints/preview")
            .json(&body)
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn checkpoint_restore(
    checkpoint_id: &str,
    base_revision: u64,
) -> Result<Workspace, Error> {
    let body =
        serde_json::json!({ "checkpoint_id": checkpoint_id, "base_revision": base_revision });
    decode(
        Request::post("/api/checkpoints/restore")
            .json(&body)
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}

#[derive(Deserialize)]
pub struct UpdateStatus {
    pub current_version: String,
    #[serde(default)]
    pub previous_result: Option<UpdateNotice>,
}
#[derive(Deserialize)]
#[serde(tag = "status", content = "version", rename_all = "snake_case")]
pub enum UpdateNotice {
    Updated(String),
    Failed(String),
}
#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateCheck {
    Current { current_version: String },
    Ready { version: String, token: String },
}
#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateHandoff {
    Starting,
    Committing,
}

const UPDATE_HEADER: &str = "x-goosedesk-update-window";
pub(crate) fn update_token() -> Option<String> {
    let w = web_sys::window()?;
    js_sys::Reflect::get(
        &w,
        &wasm_bindgen::JsValue::from_str("__GOOSEDESK_UPDATE_TOKEN"),
    )
    .ok()
    .and_then(|token| token.as_string())
}
pub async fn update_status() -> Result<UpdateStatus, Error> {
    let request = Request::get("/api/update/status");
    let request = if let Some(token) = update_token() {
        request.header(UPDATE_HEADER, &token)
    } else {
        request
    };
    decode(request.send().await.map_err(net)?).await
}
pub async fn update_check() -> Result<UpdateCheck, Error> {
    let request = Request::post("/api/update/check");
    let request = if let Some(token) = update_token() {
        request.header(UPDATE_HEADER, &token)
    } else {
        request
    };
    decode(
        request
            .json(&serde_json::json!({}))
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn update_install(version: &str, token: &str) -> Result<UpdateHandoff, Error> {
    let request = Request::post("/api/update/install");
    let request = if let Some(token) = update_token() {
        request.header(UPDATE_HEADER, &token)
    } else {
        request
    };
    decode(
        request
            .json(&serde_json::json!({"version":version,"token":token}))
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}

#[derive(Deserialize)]
pub struct WindowStatus {
    pub available: bool,
    pub maximized: bool,
}
pub async fn window_status(token: &str) -> Result<WindowStatus, Error> {
    decode(
        Request::get("/api/window/status")
            .header("X-GooseDesk-Window", token)
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
pub async fn window_action(token: &str, action: &str) -> Result<WindowStatus, Error> {
    decode(
        Request::post("/api/window/action")
            .header("X-GooseDesk-Window", token)
            .json(&serde_json::json!({"action":action}))
            .map_err(net)?
            .send()
            .await
            .map_err(net)?,
    )
    .await
}
