//! Local handoff receipt. Never treats a detached process start as success.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pending {
    pub nonce: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "version", rename_all = "snake_case")]
pub(crate) enum ResultNotice {
    Updated(String),
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Ready,
    Applied,
    Failed,
}

pub(crate) fn receipt(bytes: &str, pending: &Pending) -> Option<Stage> {
    if bytes.len() > 128 || pending.nonce.len() != 36 || pending.target.len() > 24 {
        return None;
    }
    let mut parts = bytes.split('|');
    if parts.next()? != pending.nonce || parts.next()? != pending.target {
        return None;
    }
    let result = match parts.next()? {
        "ready" => Stage::Ready,
        "applied" => Stage::Applied,
        "failed" => Stage::Failed,
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(result)
}

pub(crate) fn report(bytes: &str, pending: &Pending, current: &str) -> Option<ResultNotice> {
    match receipt(bytes, pending)? {
        Stage::Applied if pending.target == current => Some(ResultNotice::Updated(current.into())),
        Stage::Applied | Stage::Failed => Some(ResultNotice::Failed(pending.target.clone())),
        Stage::Ready => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_matching_terminal_result_and_real_running_version() {
        let nonce = "aaaaaaaa-1111-2222-3333-bbbbbbbbbbbb";
        let info = Pending {
            nonce: nonce.into(),
            target: "0.6.6".into(),
        };
        let ready = format!("{nonce}|0.6.6|ready");
        let success = format!("{nonce}|0.6.6|applied");
        let failed = format!("{nonce}|0.6.6|failed");
        assert_eq!(receipt(&ready, &info), Some(Stage::Ready));
        assert_eq!(report(&ready, &info, "0.6.5"), None);
        assert_eq!(
            report(&success, &info, "0.6.5"),
            Some(ResultNotice::Failed("0.6.6".into()))
        );
        assert_eq!(
            report(&success, &info, "0.6.6"),
            Some(ResultNotice::Updated("0.6.6".into()))
        );
        assert_eq!(
            report(&failed, &info, "0.6.5"),
            Some(ResultNotice::Failed("0.6.6".into()))
        );
        assert_eq!(report("fake|0.6.6|applied", &info, "0.6.6"), None);
        assert_eq!(
            report(&format!("{nonce}|0.6.7|applied"), &info, "0.6.6"),
            None
        );
        assert_eq!(report(&format!("{success}|extra"), &info, "0.6.6"), None);
    }
}
