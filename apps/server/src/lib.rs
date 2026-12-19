//! Same-origin API and static UI for the loopback-only GooseDesk service.
mod branch_recipe;
pub mod runtime;
mod templates;
mod transfer;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, Request, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use goosedesk_core::{ModelError, Workspace};
use goosedesk_exchange::{Patch, Preview};
use goosedesk_storage::{Checkpoint, StorageError, Store};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tower_http::services::ServeDir;

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone)]
struct App {
    store: Arc<Mutex<Store>>,
    port: u16,
}

pub fn router(store: Store, web_dir: PathBuf, port: u16) -> Router {
    router_with_extra(store, web_dir, port, Router::new())
}

pub fn router_with_extra(store: Store, web_dir: PathBuf, port: u16, extra: Router) -> Router {
    let state = App {
        store: Arc::new(Mutex::new(store)),
        port,
    };
    Router::new()
        .route("/api/workspace", get(workspace).put(replace))
        .route("/api/export", get(export))
        .route("/api/patch/preview", post(preview))
        .route("/api/patch/apply", post(apply))
        .route("/api/branch-recipe/insert", post(branch_recipe::insert))
        .route("/api/baseline", post(baseline))
        .route("/api/checkpoints", get(checkpoints))
        .route("/api/checkpoints/preview", post(preview_checkpoint))
        .route("/api/checkpoints/restore", post(restore_checkpoint))
        .route("/api/undo", post(undo))
        .merge(templates::routes())
        .route("/api/workspace/undo-state", get(undo_state))
        .merge(transfer::routes())
        .fallback_service(ServeDir::new(web_dir))
        .with_state(state.clone())
        .merge(extra)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn_with_state(state, guard))
}

#[derive(Debug)]
struct ApiError {
    code: StatusCode,
    message: String,
}
impl ApiError {
    fn new(code: StatusCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.code,
            Json(serde_json::json!({ "error": self.message })),
        )
            .into_response()
    }
}
impl From<JsonRejection> for ApiError {
    fn from(err: JsonRejection) -> Self {
        Self::new(err.status(), err.body_text())
    }
}
impl From<StorageError> for ApiError {
    fn from(err: StorageError) -> Self {
        match err {
            StorageError::Conflict | StorageError::NoUndo | StorageError::CheckpointAttachment => {
                Self::new(StatusCode::CONFLICT, err.to_string())
            }
            StorageError::CheckpointNotFound | StorageError::NoTransferRecovery => {
                Self::new(StatusCode::NOT_FOUND, err.to_string())
            }
            StorageError::Model(err) => err.into(),
            _ => {
                eprintln!("GooseDesk storage error: {err}");
                Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not access local storage",
                )
            }
        }
    }
}
impl From<ModelError> for ApiError {
    fn from(err: ModelError) -> Self {
        let code = match err {
            ModelError::ScopeNotFound | ModelError::NodeNotFound => StatusCode::NOT_FOUND,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        Self::new(code, err.to_string())
    }
}
fn store(state: &App) -> Result<MutexGuard<'_, Store>, ApiError> {
    state.store.lock().map_err(|_| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Local storage is busy or unavailable",
        )
    })
}

async fn guard(State(state): State<App>, req: Request, next: Next) -> Response {
    let guard_response = can_access(&state, &req);
    let mut response = match guard_response {
        Ok(()) => next.run(req).await,
        Err(error) => error.into_response(),
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

fn single_header(headers: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>, ApiError> {
    let all = headers.get_all(name);
    let mut entries = all.iter();
    let value = entries
        .next()
        .map(|h| h.to_str())
        .transpose()
        .map_err(|_| ApiError::new(StatusCode::FORBIDDEN, "Invalid request header"))?;
    if entries.next().is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Duplicate request header",
        ));
    }
    Ok(value)
}

fn can_access(state: &App, req: &Request) -> Result<(), ApiError> {
    let forbidden = || ApiError::new(StatusCode::FORBIDDEN, "GooseDesk is for local use only");
    let headers = req.headers();
    let header_host = single_header(headers, header::HOST)?;
    let uri_host = req.uri().authority().map(|a| a.as_str());
    if let (Some(a), Some(b)) = (header_host, uri_host)
        && !a.eq_ignore_ascii_case(b)
    {
        return Err(forbidden());
    }
    let authority = header_host.or(uri_host).ok_or_else(forbidden)?;
    let loopback = if state.port == 80 {
        "127.0.0.1".into()
    } else {
        format!("127.0.0.1:{}", state.port)
    };
    let localhost = if state.port == 80 {
        "localhost".into()
    } else {
        format!("localhost:{}", state.port)
    };
    if authority != loopback && !authority.eq_ignore_ascii_case(&localhost) {
        return Err(forbidden());
    }
    if let Some(origin) = single_header(headers, header::ORIGIN)?
        && !origin.eq_ignore_ascii_case(&format!("http://{authority}"))
    {
        return Err(forbidden());
    }
    if req.uri().path().starts_with("/api/")
        && matches!(
            headers.get("sec-fetch-site").and_then(|h| h.to_str().ok()),
            Some("cross-site" | "same-site")
        )
    {
        return Err(forbidden());
    }
    if req.method() == Method::OPTIONS {
        return Err(forbidden());
    }
    Ok(())
}

async fn workspace(State(state): State<App>) -> Result<Json<Workspace>, ApiError> {
    Ok(Json(store(&state)?.workspace()?))
}

async fn replace(
    State(state): State<App>,
    body: Result<Json<Workspace>, JsonRejection>,
) -> Result<Json<Workspace>, ApiError> {
    let Json(ws) = body?;
    Ok(Json(store(&state)?.replace(ws)?))
}

#[derive(Deserialize)]
struct Scope {
    project_id: String,
    tree_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Markdown,
    TreeMarkdown,
    Prompt,
    Changes,
}

#[derive(Deserialize)]
struct Export {
    project_id: String,
    tree_id: String,
    format: Format,
    scope_node_id: Option<String>,
    include_tree_title: Option<bool>,
    include_statuses: Option<bool>,
}

async fn export(State(state): State<App>, Query(args): Query<Export>) -> Result<String, ApiError> {
    let (ws, baseline) = store(&state)?.export_data(&args.project_id, &args.tree_id)?;
    let root = args.scope_node_id.as_deref();
    Ok(match args.format {
        Format::Markdown => {
            goosedesk_exchange::markdown_scope(&ws, &args.project_id, &args.tree_id, root)?
        }
        Format::TreeMarkdown => goosedesk_exchange::markdown_file(
            &ws,
            &args.project_id,
            &args.tree_id,
            root,
            args.include_tree_title.unwrap_or(true),
            args.include_statuses.unwrap_or(true),
        )?,
        Format::Prompt => {
            goosedesk_exchange::prompt_scope(&ws, &args.project_id, &args.tree_id, root)?
        }
        Format::Changes => {
            let current = ws.tree(&args.project_id, &args.tree_id)?.1;
            goosedesk_exchange::changes_markdown_scope(baseline.as_ref(), current, root)?
        }
    })
}

async fn preview(
    State(state): State<App>,
    body: Result<Json<Patch>, JsonRejection>,
) -> Result<Json<Preview>, ApiError> {
    let Json(patch) = body?;
    let ws = store(&state)?.workspace()?;
    if ws.revision != patch.base_revision {
        return Err(StorageError::Conflict.into());
    }
    Ok(Json(goosedesk_exchange::preview(ws, &patch)?))
}

async fn apply(
    State(state): State<App>,
    body: Result<Json<Patch>, JsonRejection>,
) -> Result<Json<Workspace>, ApiError> {
    let Json(patch) = body?;
    let ws = store(&state)?.mutate_with_checkpoint(
        patch.base_revision,
        &patch.project_id,
        &patch.tree_id,
        patch.scope_node_id.as_deref(),
        |before| Ok(goosedesk_exchange::preview(before, &patch)?.workspace),
    )?;
    Ok(Json(ws))
}

#[derive(Serialize)]
struct SavedBaseline {
    revision: u64,
}

async fn baseline(
    State(state): State<App>,
    Query(scope): Query<Scope>,
) -> Result<Json<SavedBaseline>, ApiError> {
    Ok(Json(SavedBaseline {
        revision: store(&state)?.set_baseline(&scope.project_id, &scope.tree_id)?,
    }))
}

#[derive(Serialize)]
struct CheckpointList {
    checkpoints: Vec<Checkpoint>,
}

async fn checkpoints(
    State(state): State<App>,
    Query(scope): Query<Scope>,
) -> Result<Json<CheckpointList>, ApiError> {
    Ok(Json(CheckpointList {
        checkpoints: store(&state)?.checkpoints(&scope.project_id, &scope.tree_id)?,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckpointRequest {
    checkpoint_id: String,
    base_revision: u64,
}

async fn preview_checkpoint(
    State(state): State<App>,
    body: Result<Json<CheckpointRequest>, JsonRejection>,
) -> Result<Json<Preview>, ApiError> {
    let Json(args) = body?;
    let (before, next, project, tree) =
        store(&state)?.preview_checkpoint(&args.checkpoint_id, args.base_revision)?;
    Ok(Json(goosedesk_exchange::describe(
        before, next, &project, &tree,
    )?))
}

async fn restore_checkpoint(
    State(state): State<App>,
    body: Result<Json<CheckpointRequest>, JsonRejection>,
) -> Result<Json<Workspace>, ApiError> {
    let Json(args) = body?;
    Ok(Json(store(&state)?.restore_checkpoint(
        &args.checkpoint_id,
        args.base_revision,
    )?))
}

#[derive(Serialize)]
struct UndoState {
    revision: u64,
    available: bool,
}

async fn undo_state(State(state): State<App>) -> Result<Json<UndoState>, ApiError> {
    let (revision, available) = store(&state)?.undo_state()?;
    Ok(Json(UndoState {
        revision,
        available,
    }))
}

#[derive(Deserialize)]
struct UndoRevision {
    base_revision: u64,
}

async fn undo(
    State(state): State<App>,
    Query(args): Query<UndoRevision>,
) -> Result<Json<Workspace>, ApiError> {
    Ok(Json(store(&state)?.undo(args.base_revision)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    fn app() -> Router {
        router(
            Store::in_memory(true).unwrap(),
            "does-not-exist".into(),
            8787,
        )
    }
    async fn send(app: &Router, method: Method, uri: &str, body: Option<Value>) -> Response {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header("Host", "127.0.0.1:8787")
            .header("Content-Type", "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .unwrap();
        app.clone().oneshot(req).await.unwrap()
    }
    async fn body(response: Response) -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn browser_cross_origin_and_dns_rebinding_are_rejected() {
        for (host, origin, site) in [
            ("example.invalid:8787", None, None),
            ("127.0.0.1:8787", Some("https://example.invalid"), None),
            ("localhost:8787", Some("null"), None),
            ("127.0.0.1:8787", None, Some("same-site")),
        ] {
            let mut b = Request::builder()
                .uri("/api/workspace")
                .header("Host", host);
            if let Some(o) = origin {
                b = b.header("Origin", o);
            }
            if let Some(s) = site {
                b = b.header("Sec-Fetch-Site", s);
            }
            let response = app().oneshot(b.body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
    }

    #[tokio::test]
    async fn recipe_insert_is_fenced_atomic_and_single_undo() {
        let app = app();
        let read_workspace =
            || async { body(send(&app, Method::GET, "/api/workspace", None).await).await };
        let original = read_workspace().await;
        let project = &original["projects"][0];
        let tree = &project["trees"][0];
        let mut request = json!({
            "base_revision": original["revision"], "project_id": project["id"], "tree_id": tree["id"],
            "parent_id": tree["nodes"][0]["id"], "recipe": { "nodes": [
                {"title":"Сборка","parent":null}, {"title":"Перевірити","parent":0}, {"title":"Release","parent":null}
            ] }
        });
        let endpoint = "/api/branch-recipe/insert";
        request["recipe"]["nodes"][2]["parent"] = json!(2);
        assert_eq!(
            send(&app, Method::POST, endpoint, Some(request.clone()))
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(read_workspace().await, original);
        request["recipe"]["nodes"][2]["parent"] = Value::Null;
        let response = send(&app, Method::POST, endpoint, Some(request.clone())).await;
        assert_eq!(response.status(), StatusCode::OK);
        let result = body(response).await;
        let ids = result["inserted_ids"].as_array().unwrap();
        assert_eq!(ids.len(), 3);
        let saved = result["workspace"].clone();
        let after = &saved["projects"][0]["trees"][0]["nodes"];
        let new = &after.as_array().unwrap()[tree["nodes"].as_array().unwrap().len()..];
        assert_eq!(new[1]["parent_id"], ids[0]);
        assert_eq!(new[1]["status"], "todo");
        assert_eq!(
            send(&app, Method::POST, endpoint, Some(request))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(read_workspace().await, saved);
        let revision = saved["revision"].as_u64().unwrap();
        let undo = body(
            send(
                &app,
                Method::POST,
                &format!("/api/undo?base_revision={revision}"),
                None,
            )
            .await,
        )
        .await;
        assert_eq!(undo["projects"], original["projects"]);
        assert_eq!(undo["revision"], revision + 1);
    }

    #[tokio::test]
    async fn preview_is_non_mutating_and_uses_same_ids_as_apply() {
        let app = app();
        let patch = json!({"base_revision":0,"project_id":"demo-launch","tree_id":"demo-launch-plan",
            "operations":[{"op":"add","parent_id":"demo-launch-root","title":"Check"}]});
        let result = send(
            &app,
            Method::POST,
            "/api/patch/preview",
            Some(patch.clone()),
        )
        .await;
        assert_eq!(result.status(), StatusCode::OK);
        let result = body(result).await;
        assert!(!result["changes"][0].as_str().unwrap().is_empty());
        assert!(
            result["changes_uk"][0]
                .as_str()
                .unwrap()
                .starts_with("Додати")
        );
        assert!(result["changes_en"][0].as_str().unwrap().starts_with("Add"));
        let pending_id = result["affected_node_ids"][0].clone();
        assert_eq!(
            body(send(&app, Method::GET, "/api/workspace", None).await).await["revision"],
            0
        );
        assert_eq!(
            result["workspace"]["projects"][0]["trees"][0]["nodes"][4]["id"],
            pending_id
        );
        let applied =
            body(send(&app, Method::POST, "/api/patch/apply", Some(patch.clone())).await).await;
        assert_eq!(
            applied["projects"][0]["trees"][0]["nodes"][4]["id"],
            pending_id
        );
        assert_eq!(applied["revision"], 1);
        assert_eq!(
            send(&app, Method::POST, "/api/patch/apply", Some(patch))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            send(&app, Method::POST, "/api/undo?base_revision=0", None)
                .await
                .status(),
            StatusCode::CONFLICT
        );
        let undo = body(send(&app, Method::POST, "/api/undo?base_revision=1", None).await).await;
        assert_eq!(undo["revision"], 2);
        assert_eq!(
            undo["projects"][0]["trees"][0]["nodes"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }

    #[tokio::test]
    async fn cycle_and_foreign_node_cannot_be_applied() {
        let app = app();
        let make_patch = |id| {
            json!({"base_revision":0,"project_id":"demo-launch","tree_id":"demo-launch-plan",
            "operations":[{"op":"move","id":id,"parent_id":"demo-landing"}]})
        };
        assert_eq!(
            send(
                &app,
                Method::POST,
                "/api/patch/apply",
                Some(make_patch("demo-launch-root"))
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            send(
                &app,
                Method::POST,
                "/api/patch/apply",
                Some(make_patch("foreign-id"))
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            body(send(&app, Method::GET, "/api/workspace", None).await).await["revision"],
            0
        );
    }

    const CHECKPOINTS: &str = "/api/checkpoints?project_id=demo-launch&tree_id=demo-launch-plan";

    fn node<'a>(ws: &'a Value, id: &str) -> &'a Value {
        ws["projects"][0]["trees"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["id"] == id)
            .unwrap()
    }

    #[tokio::test]
    async fn scoped_patches_cannot_escape_branch_and_export_redacts_siblings() {
        let app = app();
        for rejected in [
            json!({"op":"move","id":"demo-landing","parent_id":"demo-launch-root"}),
            json!({"op":"move","id":"demo-landing","parent_id":"demo-photos"}),
            json!({"op":"add","parent_id":null,"title":"Another root"}),
            json!({"op":"update","id":"demo-photos","title":"Wrong branch"}),
            json!({"op":"add","parent_id":"new:future","title":"Unknown alias"}),
        ] {
            let patch = json!({"base_revision":0,"project_id":"demo-launch","tree_id":"demo-launch-plan",
                "scope_node_id":"demo-landing","operations":[rejected]});
            let response = send(&app, Method::POST, "/api/patch/apply", Some(patch)).await;
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        }
        let result = send(&app, Method::GET, "/api/export?project_id=demo-launch&tree_id=demo-launch-plan&format=prompt&scope_node_id=demo-landing", None).await;
        let prompt = String::from_utf8(
            to_bytes(result.into_body(), 100_000)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(prompt.contains(r#""scope_node_id":"demo-landing""#));
        assert!(
            !prompt.contains("demo-launch-root")
                && !prompt.contains("demo-photos")
                && !prompt.contains("demo-copy")
        );
        assert!(
            body(send(&app, Method::GET, CHECKPOINTS, None).await).await["checkpoints"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn nested_ai_patch_branch_checkpoint_and_restore_are_transactional() {
        let app = app();
        let patch = json!({"base_revision":0,"project_id":"demo-launch","tree_id":"demo-launch-plan",
        "scope_node_id":"demo-landing","operations":[
            {"op":"add","client_id":"new:plan","parent_id":"demo-landing","title":"Перевірка"},
            {"op":"add","parent_id":"new:plan","title":"До запуску"},
            {"op":"update","id":"demo-landing","status":"done"}
        ]});
        let pending = body(
            send(
                &app,
                Method::POST,
                "/api/patch/preview",
                Some(patch.clone()),
            )
            .await,
        )
        .await;
        assert!(pending["changes_uk"][0].is_string() && pending["changes_en"][0].is_string());
        assert!(
            body(send(&app, Method::GET, CHECKPOINTS, None).await).await["checkpoints"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let affected = pending["affected_node_ids"].as_array().unwrap();
        let previewed = &pending["workspace"];
        let parent = &affected[1];
        let child = &affected[2];
        assert_eq!(
            node(previewed, child.as_str().unwrap())["parent_id"],
            *parent
        );
        let mut applied =
            body(send(&app, Method::POST, "/api/patch/apply", Some(patch)).await).await;
        assert_eq!(
            node(&applied, child.as_str().unwrap())["parent_id"],
            *parent
        );
        let history = body(send(&app, Method::GET, CHECKPOINTS, None).await).await;
        let record = &history["checkpoints"][0];
        assert_eq!(record["node_id"], "demo-landing");
        assert_eq!(record["revision"], 0);
        assert!(record["created_at"].as_str().unwrap().ends_with('Z'));

        applied["projects"][0]["trees"][0]["nodes"][3]["title"] = json!("Keep outside branch");
        assert_eq!(
            send(&app, Method::PUT, "/api/workspace", Some(applied))
                .await
                .status(),
            StatusCode::OK
        );
        let stale = json!({"checkpoint_id":record["id"],"base_revision":1});
        assert_eq!(
            send(&app, Method::POST, "/api/checkpoints/restore", Some(stale))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        let req = json!({"checkpoint_id":record["id"],"base_revision":2});
        let preview = body(
            send(
                &app,
                Method::POST,
                "/api/checkpoints/preview",
                Some(req.clone()),
            )
            .await,
        )
        .await;
        assert_eq!(
            node(&preview["workspace"], "demo-photos")["title"],
            "Keep outside branch"
        );
        assert_eq!(
            node(&preview["workspace"], "demo-landing")["status"],
            "doing"
        );
        let actual = body(send(&app, Method::GET, "/api/workspace", None).await).await;
        assert_eq!(node(&actual, "demo-landing")["status"], "done");
        let restored =
            body(send(&app, Method::POST, "/api/checkpoints/restore", Some(req)).await).await;
        assert_eq!(
            node(&restored, "demo-photos")["title"],
            "Keep outside branch"
        );
        assert_eq!(node(&restored, "demo-landing")["status"], "doing");
        assert_eq!(restored["revision"], 3);
        assert_eq!(
            restored["projects"][0]["trees"][0]["nodes"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        let undone = body(send(&app, Method::POST, "/api/undo?base_revision=3", None).await).await;
        assert_eq!(node(&undone, "demo-landing")["status"], "done");
    }
}
