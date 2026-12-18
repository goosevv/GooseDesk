//! Prototype of the read-only Codex connection handshake. No process, login,
//! tokens, workspace data, approval replies or task requests in this module.
//! The future native owner must supply trusted stdio and enforce an overall timeout.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    io::{BufRead, Write},
};

const MAX_FRAME: usize = 512 * 1024;
const MAX_FRAMES_PER_REPLY: usize = 64;
const PAGE_LIMIT: usize = 20;
const MAX_PAGES: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Io,
    Malformed,
    OutOfSequence,
    ServerRequest,
    Rejected,
    Limit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum Connection {
    #[default]
    Unchecked,
    SignedOut,
    #[serde(rename = "unsupported")]
    UnsupportedProvider,
    Ready {
        auth: Auth,
        models: Vec<Model>,
        truncated: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Auth {
    ChatGpt,
    ApiKey,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Model {
    pub(crate) id: String,
    display_name: String,
    hidden: bool,
    is_default: bool,
    default_reasoning_effort: String,
    supported_reasoning_efforts: Vec<Effort>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Effort {
    reasoning_effort: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountInfo {
    account: Option<Identity>,
    requires_openai_auth: bool,
}

#[derive(Deserialize)]
struct Identity {
    #[serde(rename = "type")]
    method: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelPage {
    data: Vec<Model>,
    next_cursor: Option<String>,
}

fn frame(reader: &mut impl BufRead) -> Result<Value, Error> {
    let mut bytes = Vec::new();
    loop {
        let buf = reader.fill_buf().map_err(|_| Error::Io)?;
        if buf.is_empty() {
            return Err(Error::Io);
        }
        let newline = buf.iter().position(|&b| b == b'\n');
        let take = newline.map_or(buf.len(), |i| i + 1);
        if take > MAX_FRAME.saturating_sub(bytes.len()) {
            return Err(Error::Limit);
        }
        bytes.extend_from_slice(&buf[..take]);
        reader.consume(take);
        if newline.is_some() {
            return serde_json::from_slice(&bytes).map_err(|_| Error::Malformed);
        }
    }
}

fn send(writer: &mut impl Write, value: Value) -> Result<(), Error> {
    serde_json::to_writer(&mut *writer, &value).map_err(|_| Error::Io)?;
    writer
        .write_all(b"\n")
        .and_then(|_| writer.flush())
        .map_err(|_| Error::Io)
}

fn reply(reader: &mut impl BufRead, id: u64) -> Result<Value, Error> {
    for _ in 0..MAX_FRAMES_PER_REPLY {
        let msg = frame(reader)?;
        let mut obj = match msg {
            Value::Object(obj) => obj,
            _ => return Err(Error::Malformed),
        };
        if let Some(method) = obj.get("method") {
            // Never answer server requests, including approvals or token refresh requests.
            if obj.contains_key("id") {
                return Err(Error::ServerRequest);
            }
            let method = method.as_str().ok_or(Error::Malformed)?;
            if method == "error" {
                return Err(Error::Rejected);
            }
            continue;
        }
        if obj.get("id").and_then(Value::as_u64) != Some(id) {
            return Err(Error::OutOfSequence);
        }
        if obj.contains_key("error") {
            return Err(Error::Rejected);
        }
        return obj.remove("result").ok_or(Error::Malformed);
    }
    Err(Error::Limit)
}

fn limited_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

/// Only initialize, initialized, account/read and model/list are possible on this wire.
/// IDs are internal and monotonic. The existing CLI credential store belongs to Codex.
pub(crate) fn probe(
    reader: &mut impl BufRead,
    writer: &mut impl Write,
    version: &str,
) -> Result<Connection, Error> {
    if !limited_text(version, 48) {
        return Err(Error::Malformed);
    }

    send(
        writer,
        json!({"method":"initialize","id":1,
        "params":{"clientInfo":{"name":"goosedesk","title":"GooseDesk","version":version}}}),
    )?;
    if !reply(reader, 1)?.is_object() {
        return Err(Error::Malformed);
    }
    send(writer, json!({"method":"initialized","params":{}}))?;
    send(
        writer,
        json!({"method":"account/read","id":2,"params":{"refreshToken":false}}),
    )?;
    let account: AccountInfo =
        serde_json::from_value(reply(reader, 2)?).map_err(|_| Error::Malformed)?;
    let auth = match account.account {
        Some(Identity { method }) if method == "chatgpt" => Auth::ChatGpt,
        Some(Identity { method }) if method == "apiKey" => Auth::ApiKey,
        Some(_) => return Ok(Connection::UnsupportedProvider),
        None if !account.requires_openai_auth => return Ok(Connection::UnsupportedProvider),
        None => return Ok(Connection::SignedOut),
    };
    let mut models = Vec::new();
    let mut cursor = None::<String>;
    let mut seen_cursors = BTreeSet::new();
    let mut seen_models = BTreeSet::new();
    for count in 0..MAX_PAGES {
        let id = (count + 3) as u64;
        let mut params = json!({"limit":PAGE_LIMIT,"includeHidden":false});
        if let Some(cursor) = cursor.take() {
            params["cursor"] = json!(cursor);
        }
        send(
            writer,
            json!({"method":"model/list","id":id,"params":params}),
        )?;
        let page: ModelPage =
            serde_json::from_value(reply(reader, id)?).map_err(|_| Error::Malformed)?;
        if page.data.len() > PAGE_LIMIT {
            return Err(Error::Limit);
        }
        for model in page.data.into_iter().filter(|model| !model.hidden) {
            if !limited_text(&model.id, 160)
                || !limited_text(&model.display_name, 256)
                || !limited_text(&model.default_reasoning_effort, 32)
                || model.supported_reasoning_efforts.len() > 24
                || model
                    .supported_reasoning_efforts
                    .iter()
                    .any(|e| !limited_text(&e.reasoning_effort, 32))
            {
                return Err(Error::Malformed);
            }
            if seen_models.insert(model.id.clone()) {
                models.push(model);
            }
        }
        match page.next_cursor {
            None => {
                return Ok(Connection::Ready {
                    auth,
                    models,
                    truncated: false,
                });
            }
            Some(next) if limited_text(&next, 1024) && seen_cursors.insert(next.clone()) => {
                cursor = Some(next)
            }
            Some(_) => return Err(Error::Malformed),
        }
    }
    Ok(Connection::Ready {
        auth,
        models,
        truncated: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn run(messages: &[Value]) -> (Result<Connection, Error>, Vec<Value>) {
        let input = messages
            .iter()
            .map(|value| format!("{value}\n"))
            .collect::<String>();
        let mut out = Vec::new();
        let result = probe(&mut Cursor::new(input), &mut out, "0.6.5");
        let sent = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        (result, sent)
    }

    fn model(id: &str, hidden: bool) -> Value {
        json!({"id":id,"hidden":hidden,"displayName":id,"isDefault":false,
            "defaultReasoningEffort":"medium","supportedReasoningEfforts":[{"reasoningEffort":"medium"}]})
    }

    #[test]
    fn reads_the_returned_model_catalog_without_storing_account_fields() {
        let (result, sent) = run(&[
            json!({"id":1,"result":{"userAgent":"Fixture"}}),
            json!({"method":"account/updated","params":{}}),
            json!({"id":2,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid","userId":"private-fixture"},
                "requiresOpenaiAuth":true}}),
            json!({"id":3,"result":{"data":[model("t-visible",false),model("t-hidden",true)],"nextCursor":"page-two"}}),
            json!({"id":4,"result":{"data":[model("t-visible",false),model("t-second",false)],"nextCursor":null}}),
        ]);
        let result = result.unwrap();
        let debug = format!("{result:?}");
        assert!(!debug.contains("example.invalid") && !debug.contains("private-fixture"));
        let Connection::Ready {
            auth,
            models,
            truncated,
        } = result
        else {
            panic!("expected catalog");
        };
        assert_eq!(auth, Auth::ChatGpt);
        assert!(!truncated);
        assert_eq!(
            models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["t-visible", "t-second"]
        );
        let methods = sent
            .iter()
            .map(|msg| msg["method"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            methods,
            [
                "initialize",
                "initialized",
                "account/read",
                "model/list",
                "model/list"
            ]
        );
        assert_eq!(sent[2]["params"], json!({"refreshToken":false}));
        assert_eq!(
            sent[4]["params"],
            json!({"limit":20,"includeHidden":false,"cursor":"page-two"})
        );
        assert_eq!(sent[1].get("id"), None);
    }

    #[test]
    fn never_logs_in_probes_other_providers_or_answers_an_approval() {
        for (info, expected) in [
            (
                json!({"account":null,"requiresOpenaiAuth":true}),
                Connection::SignedOut,
            ),
            (
                json!({"account":null,"requiresOpenaiAuth":false}),
                Connection::UnsupportedProvider,
            ),
            (
                json!({"account":{"type":"example-provider"},"requiresOpenaiAuth":false}),
                Connection::UnsupportedProvider,
            ),
        ] {
            let (result, sent) = run(&[json!({"id":1,"result":{}}), json!({"id":2,"result":info})]);
            assert_eq!(result, Ok(expected));
            assert_eq!(sent.len(), 3);
        }
        let (result, sent) = run(&[
            json!({"id":1,"result":{}}),
            json!({"id":8,"method":"item/commandExecution/requestApproval","params":{}}),
        ]);
        assert_eq!(result, Err(Error::ServerRequest));
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn rejects_late_or_oversized_and_limits_notifications() {
        assert_eq!(
            run(&[json!({"id":2,"result":{}})]).0,
            Err(Error::OutOfSequence)
        );
        assert_eq!(
            run(&[json!({"id":1,"error":{"code":-32600,"message":"do not forward this"}})]).0,
            Err(Error::Rejected)
        );
        let mut reader = Cursor::new(vec![b'a'; MAX_FRAME + 1]);
        assert_eq!(
            probe(&mut reader, &mut Vec::new(), "0.6.5"),
            Err(Error::Limit)
        );
        assert_eq!(
            run(&vec![json!({"method":"ignored"}); MAX_FRAMES_PER_REPLY]).0,
            Err(Error::Limit)
        );
        assert_eq!(
            probe(&mut Cursor::new(b"{bad json}\n"), &mut Vec::new(), "0.6.5"),
            Err(Error::Malformed)
        );
    }
}
