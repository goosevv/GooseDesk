//! Native-only Windows titlebar RPCs. No Tauri IPC capability for the webview.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Serialize;
use tauri::{Manager, WebviewWindow};

use crate::window_policy::{Action, ActionRequest, TOKEN_HEADER, WindowPolicy};

#[derive(Clone)]
struct Caption {
    app: tauri::AppHandle,
    policy: WindowPolicy,
}

#[derive(Serialize)]
struct WindowStatus {
    available: bool,
    maximized: bool,
}

struct Rejected(StatusCode, &'static str);

impl IntoResponse for Rejected {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error":self.1}))).into_response()
    }
}

impl From<tauri::Error> for Rejected {
    fn from(_: tauri::Error) -> Self {
        Self(StatusCode::CONFLICT, "The window action is not available")
    }
}

pub fn routes(app: tauri::AppHandle, policy: WindowPolicy) -> Router {
    Router::new()
        .route("/api/window/status", get(status))
        .route("/api/window/action", post(action))
        .layer(DefaultBodyLimit::max(1024))
        .with_state(Caption { app, policy })
}

fn single(headers: &HeaderMap, name: HeaderName) -> Result<Option<&str>, Rejected> {
    let mut entries = headers.get_all(name).iter();
    let first = entries
        .next()
        .map(|v| v.to_str())
        .transpose()
        .map_err(|_| Rejected(StatusCode::FORBIDDEN, "Invalid caption header"))?;
    if entries.next().is_some() {
        return Err(Rejected(StatusCode::FORBIDDEN, "Duplicate caption header"));
    }
    Ok(first)
}

fn owned_window(
    state: &Caption,
    headers: &HeaderMap,
    mutation: bool,
) -> Result<WebviewWindow, Rejected> {
    let host = single(headers, header::HOST)?;
    let origin = single(headers, header::ORIGIN)?;
    let token = single(headers, HeaderName::from_static(TOKEN_HEADER))?;
    if !state.policy.authorizes(host, origin, token, mutation) {
        return Err(Rejected(
            StatusCode::FORBIDDEN,
            "Caption requires the native GooseDesk window",
        ));
    }
    state
        .app
        .get_webview_window("goosedesk")
        .ok_or(Rejected(StatusCode::NOT_FOUND, "The window is unavailable"))
}

async fn status(
    State(state): State<Caption>,
    headers: HeaderMap,
) -> Result<Json<WindowStatus>, Rejected> {
    let window = owned_window(&state, &headers, false)?;
    Ok(Json(WindowStatus {
        available: true,
        maximized: window.is_maximized()?,
    }))
}

async fn action(
    State(state): State<Caption>,
    headers: HeaderMap,
    body: Result<Json<ActionRequest>, JsonRejection>,
) -> Result<Json<WindowStatus>, Rejected> {
    let window = owned_window(&state, &headers, true)?;
    let Json(request) =
        body.map_err(|err| Rejected(err.status(), "Unsupported native window action"))?;
    let previous = window.is_maximized()?;
    let maximized = match request.action {
        Action::Minimize => {
            window.minimize()?;
            previous
        }
        Action::ToggleMaximize => {
            if previous {
                window.unmaximize()?;
            } else {
                window.maximize()?;
            }
            // The command is queued on the native event loop; the resize listener may
            // re-check actual status once Windows has applied the geometry.
            !previous
        }
        Action::Close => {
            window.close()?;
            previous
        }
        Action::StartDragging => {
            window.start_dragging()?;
            previous
        }
    };
    Ok(Json(WindowStatus {
        available: true,
        maximized,
    }))
}
