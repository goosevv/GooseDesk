//! Narrow credential and command model for the app-owned Windows caption.
use serde::Deserialize;
use url::Url;

pub const TOKEN_HEADER: &str = "x-goosedesk-window";

#[derive(Clone)]
pub struct WindowPolicy {
    host: String,
    origin: String,
    token: String,
}

impl WindowPolicy {
    pub fn new(url: &Url, token: String) -> Option<Self> {
        if url.scheme() != "http"
            || url.host_str() != Some("127.0.0.1")
            || !url.username().is_empty()
            || url.password().is_some()
            || token.is_empty()
        {
            return None;
        }
        Some(Self {
            host: format!("127.0.0.1:{}", url.port()?),
            origin: url.origin().ascii_serialization(),
            token,
        })
    }

    pub fn authorizes(
        &self,
        host: Option<&str>,
        origin: Option<&str>,
        token: Option<&str>,
        require_origin: bool,
    ) -> bool {
        host == Some(&self.host)
            && token == Some(&self.token)
            && match origin {
                Some(origin) => origin == self.origin,
                None => !require_origin,
            }
    }

    pub fn initialization_script(&self) -> String {
        self.script_for("__GOOSEDESK_WINDOW_TOKEN")
    }

    pub fn script_for(&self, property: &str) -> String {
        let property = serde_json::to_string(property).expect("serialize fixed property");
        let origin = serde_json::to_string(&self.origin).expect("serialize local origin");
        let token = serde_json::to_string(&self.token).expect("serialize window token");
        // WebView2 may initialize child frames too. Expose the short-lived
        // capability only to our trusted, currently owned top-level origin.
        format!(
            "if (window === window.top && location.origin === {origin}) {{ Object.defineProperty(window, {property}, {{value:{token},writable:false,enumerable:false,configurable:false}}); }}"
        )
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ActionRequest {
    pub action: Action,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Minimize,
    ToggleMaximize,
    Close,
    StartDragging,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_owned_origin_and_window_token_can_operate_caption() {
        let expected = "http://127.0.0.1:4319";
        let policy =
            WindowPolicy::new(&Url::parse(expected).unwrap(), "test_token".into()).unwrap();
        assert!(policy.authorizes(
            Some("127.0.0.1:4319"),
            Some(expected),
            Some("test_token"),
            true
        ));
        assert!(policy.authorizes(Some("127.0.0.1:4319"), None, Some("test_token"), false));
        assert!(!policy.authorizes(Some("127.0.0.1:4319"), None, Some("test_token"), true));
        assert!(!policy.authorizes(Some("127.0.0.1:4319"), Some(expected), None, false));
        assert!(!policy.authorizes(
            Some("localhost:4319"),
            Some(expected),
            Some("test_token"),
            true
        ));
        assert!(!policy.authorizes(
            Some("127.0.0.1:4319"),
            Some("https://elsewhere.test"),
            Some("test_token"),
            true
        ));
        assert!(
            policy
                .initialization_script()
                .contains("window === window.top")
        );
    }

    #[test]
    fn action_protocol_cannot_carry_other_native_operations_or_arguments() {
        for command in ["minimize", "toggle_maximize", "close", "start_dragging"] {
            assert!(
                serde_json::from_str::<ActionRequest>(&format!(r#"{{"action":"{command}"}}"#))
                    .is_ok()
            );
        }
        assert!(serde_json::from_str::<ActionRequest>(r#"{"action":"launch"}"#).is_err());
        assert!(
            serde_json::from_str::<ActionRequest>(r#"{"action":"close","url":"ignored"}"#).is_err()
        );
    }
}
