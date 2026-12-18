//! Native task protocol. Never register these operations as HTTP routes.
use crate::desktop_handoff::DesktopMode;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

// A selected card can contain up to 32 KiB of task text. Escaped JSON
// control characters can take six bytes each.
pub(crate) const MAX_PROMPT: usize = 256 * 1024;
pub(crate) const MAX_JSONL: usize = 4 * 1024 * 1024;
pub(crate) const MAX_TIME: Duration = Duration::from_secs(10 * 60);
const TICKET_TTL: Duration = Duration::from_secs(90);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub project: String,
    pub tree: String,
    pub node: String,
    pub lang: String,
    pub dark: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkingFolder {
    pub path: PathBuf,
    pub volume: u64,
    pub identity: [u8; 16],
    pub git_identity: [u8; 16],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Starting,
    Running,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
    OutputLimit,
}

impl State {
    pub fn finished(&self) -> bool {
        !matches!(self, Self::Starting | Self::Running)
    }
}

/// One literal CLI model identifier from the native verified inventory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct ModelId(String);

impl TryFrom<String> for ModelId {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let bytes = value.as_bytes();
        if bytes.len() <= 128
            && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b))
        {
            Ok(Self(value))
        } else {
            Err("invalid_model")
        }
    }
}

impl From<ModelId> for String {
    fn from(value: ModelId) -> Self {
        value.0
    }
}

pub(crate) fn select_model(
    requested: Option<ModelId>,
    resumed: Option<&JobRecord>,
    inventory: &[ModelId],
) -> Result<Option<ModelId>, &'static str> {
    let model = if let Some(job) = resumed {
        if requested.is_some() {
            return Err("invalid_model");
        }
        job.model.clone()
    } else {
        requested
    };
    if model.as_ref().is_some_and(|id| !inventory.contains(id)) {
        return Err("model_unavailable");
    }
    Ok(model)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JobRecord {
    pub id: String,
    pub project: String,
    pub tree: String,
    pub node: String,
    pub folder: WorkingFolder,
    pub state: State,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub model: Option<ModelId>,
}

impl JobRecord {
    pub fn resumable_for(&self, scope: &Scope, folder: &WorkingFolder) -> bool {
        self.state.finished()
            && self.project == scope.project
            && self.tree == scope.tree
            && self.node == scope.node
            && self.folder == *folder
            && self.session.as_deref().is_some_and(session_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prepared {
    pub scope: Scope,
    pub revision: u64,
    pub folder: WorkingFolder,
    pub prompt: String,
    /// Exact ID resolved from a scoped local record, not arbitrary UI input.
    pub resume: Option<String>,
    pub model: Option<ModelId>,
}

#[derive(Clone, Copy)]
enum Purpose {
    Cli,
    Desktop(DesktopMode),
}
#[derive(Default)]
pub(crate) struct Confirmation(Option<(String, Instant, Prepared, Purpose)>);

impl Confirmation {
    pub fn invalidate(&mut self) {
        self.0 = None;
    }

    pub fn issue(
        &mut self,
        token: String,
        request: Prepared,
        now: Instant,
    ) -> Result<(), &'static str> {
        self.issue_for(token, request, now, Purpose::Cli)
    }

    pub fn issue_desktop(
        &mut self,
        token: String,
        request: Prepared,
        now: Instant,
        mode: DesktopMode,
    ) -> Result<(), &'static str> {
        self.issue_for(token, request, now, Purpose::Desktop(mode))
    }

    fn issue_for(
        &mut self,
        token: String,
        request: Prepared,
        now: Instant,
        purpose: Purpose,
    ) -> Result<(), &'static str> {
        self.invalidate();
        if !safe_prompt(&request.prompt)
            || request.resume.as_deref().is_some_and(|id| !session_id(id))
            || (matches!(purpose, Purpose::Desktop(_))
                && (request.resume.is_some() || request.model.is_some()))
        {
            return Err("invalid_input");
        }
        self.0 = Some((token, now, request, purpose));
        Ok(())
    }

    pub fn take(
        &mut self,
        token: &str,
        scope: &Scope,
        revision: u64,
        folder: &WorkingFolder,
        now: Instant,
    ) -> Result<Prepared, &'static str> {
        match self.consume(token, scope, revision, folder, now)? {
            (request, Purpose::Cli) => Ok(request),
            _ => Err("review_changed"),
        }
    }

    pub fn take_desktop(
        &mut self,
        token: &str,
        scope: &Scope,
        revision: u64,
        folder: &WorkingFolder,
        now: Instant,
    ) -> Result<(Prepared, DesktopMode), &'static str> {
        match self.consume(token, scope, revision, folder, now)? {
            (request, Purpose::Desktop(mode)) => Ok((request, mode)),
            _ => Err("review_changed"),
        }
    }

    fn consume(
        &mut self,
        token: &str,
        scope: &Scope,
        revision: u64,
        folder: &WorkingFolder,
        now: Instant,
    ) -> Result<(Prepared, Purpose), &'static str> {
        let (expected, armed_at, request, purpose) =
            self.0.take().ok_or("confirmation_required")?;
        if expected != token
            || &request.scope != scope
            || request.revision != revision
            || &request.folder != folder
            || now.saturating_duration_since(armed_at) >= TICKET_TTL
        {
            return Err("review_changed");
        }
        Ok((request, purpose))
    }
}

pub(crate) fn safe_prompt(prompt: &str) -> bool {
    !prompt.trim().is_empty()
        && prompt.len() <= MAX_PROMPT
        && !prompt
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

pub(crate) fn session_id(s: &str) -> bool {
    // Codex emits UUIDs. No option-like or shell-like input, no fallback to --last.
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

#[derive(Debug, Default)]
pub(crate) struct Events {
    pub session: Option<String>,
    pub completed: bool,
    pub failed: bool,
    bytes: usize,
}

impl Events {
    pub fn line(&mut self, line: &[u8]) -> Result<(), State> {
        self.bytes = self.bytes.saturating_add(line.len());
        if self.bytes > MAX_JSONL || line.len() > 256 * 1024 {
            return Err(State::OutputLimit);
        }
        let Ok(event) = serde_json::from_slice::<serde_json::Value>(line) else {
            return Ok(());
        };
        match event.get("type").and_then(|v| v.as_str()) {
            Some("thread.started") => {
                let id = event
                    .get("thread_id")
                    .and_then(|v| v.as_str())
                    .filter(|id| session_id(id))
                    .ok_or(State::Failed)?;
                if self.session.as_deref().is_some_and(|prior| prior != id) {
                    return Err(State::Failed);
                }
                self.session = Some(id.into());
            }
            Some("turn.completed") => self.completed = true,
            Some("turn.failed" | "error") => self.failed = true,
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub fn fixture() -> Prepared {
        Prepared {
            scope: Scope {
                project: "p".into(),
                tree: "t".into(),
                node: "n".into(),
                lang: "uk".into(),
                dark: true,
            },
            revision: 12,
            folder: WorkingFolder {
                path: PathBuf::from("fixture"),
                volume: 7,
                identity: [10; 16],
                git_identity: [11; 16],
            },
            prompt: "точний текст\n --odd | command\n".into(),
            resume: None,
            model: None,
        }
    }
    #[test]
    fn consume_only_after_ticket_and_never_twice() {
        let original = fixture();
        let now = Instant::now();
        let mut gate = Confirmation::default();
        assert!(
            gate.take("token", &original.scope, 12, &original.folder, now)
                .is_err()
        );
        gate.issue("token".into(), original.clone(), now).unwrap();
        assert_eq!(
            gate.take("token", &original.scope, 12, &original.folder, now),
            Ok(original.clone())
        );
        assert!(
            gate.take("token", &original.scope, 12, &original.folder, now)
                .is_err()
        );
    }
    #[test]
    fn rejects_folder_identity_revision_expiry_and_wrong_ticket() {
        let req = fixture();
        let now = Instant::now();
        let mut gate = Confirmation::default();
        for (token, revision, identity, elapsed) in [
            ("bad", 12, [10; 16], 0),
            ("tok", 11, [10; 16], 0),
            ("tok", 12, [42; 16], 0),
            ("tok", 12, [10; 16], 90),
        ] {
            gate.issue("tok".into(), req.clone(), now).unwrap();
            let mut folder = req.folder.clone();
            folder.identity = identity;
            assert_eq!(
                gate.take(
                    token,
                    &req.scope,
                    revision,
                    &folder,
                    now + Duration::from_secs(elapsed)
                ),
                Err("review_changed")
            );
        }
    }
    #[test]
    fn desktop_confirmation_is_one_use_and_cannot_cross_cli_or_swap_the_review() {
        let req = fixture();
        let now = Instant::now();
        let mut gate = Confirmation::default();
        let mut other = req.scope.clone();
        other.node = "elsewhere".into();

        gate.issue_desktop("draft".into(), req.clone(), now, DesktopMode::Draft)
            .unwrap();
        assert_eq!(
            gate.take("draft", &req.scope, req.revision, &req.folder, now),
            Err("review_changed")
        );
        assert!(
            gate.take_desktop("draft", &req.scope, req.revision, &req.folder, now)
                .is_err()
        );
        gate.issue("cli".into(), req.clone(), now).unwrap();
        assert_eq!(
            gate.take_desktop("cli", &req.scope, req.revision, &req.folder, now),
            Err("review_changed")
        );

        for (scope, revision, folder, elapsed) in [
            (&other, 12, req.folder.clone(), 0),
            (&req.scope, 13, req.folder.clone(), 0),
            (
                &req.scope,
                12,
                WorkingFolder {
                    git_identity: [38; 16],
                    ..req.folder.clone()
                },
                0,
            ),
            (&req.scope, 12, req.folder.clone(), 90),
        ] {
            gate.issue_desktop("draft".into(), req.clone(), now, DesktopMode::Draft)
                .unwrap();
            assert_eq!(
                gate.take_desktop(
                    "draft",
                    scope,
                    revision,
                    &folder,
                    now + Duration::from_secs(elapsed)
                ),
                Err("review_changed")
            );
            assert_eq!(
                gate.take_desktop("draft", &req.scope, 12, &req.folder, now),
                Err("confirmation_required")
            );
        }

        gate.issue_desktop("folder".into(), req.clone(), now, DesktopMode::FolderOnly)
            .unwrap();
        let (opened, mode) = gate
            .take_desktop("folder", &req.scope, 12, &req.folder, now)
            .unwrap();
        assert_eq!(mode, DesktopMode::FolderOnly);
        assert_eq!(opened, req);
        assert_eq!(
            gate.take_desktop("folder", &req.scope, 12, &req.folder, now),
            Err("confirmation_required")
        );

        gate.issue_desktop("cancel".into(), req.clone(), now, DesktopMode::Draft)
            .unwrap();
        gate.invalidate();
        assert_eq!(
            gate.take_desktop("cancel", &req.scope, 12, &req.folder, now),
            Err("confirmation_required")
        );
        let mut injected = req;
        injected.model = Some(ModelId::try_from("mock-model".to_owned()).unwrap());
        assert_eq!(
            gate.issue_desktop("bad".into(), injected, now, DesktopMode::Draft),
            Err("invalid_input")
        );
    }

    #[test]
    fn only_matching_previous_branch_and_folder_has_a_resume_id() {
        let req = fixture();
        let mut row = JobRecord {
            id: "job".into(),
            project: "p".into(),
            tree: "t".into(),
            node: "n".into(),
            folder: req.folder.clone(),
            state: State::Completed,
            session: Some("12345678-1234-abcd-1234-0123456789ab".into()),
            model: None,
        };
        assert!(row.resumable_for(&req.scope, &req.folder));
        let mut other = req.scope.clone();
        other.node = "other".into();
        assert!(!row.resumable_for(&other, &req.folder));
        row.session = Some("--last".into());
        assert!(!row.resumable_for(&req.scope, &req.folder));
    }
    #[test]
    fn native_inventory_model_is_a_ticket_bound_literal_not_a_cli_option() {
        let sol = ModelId::try_from("mock-sol".to_owned()).unwrap();
        let nova = ModelId::try_from("mock-nova".to_owned()).unwrap();
        let other = ModelId::try_from("not-in-inventory".to_owned()).unwrap();
        let catalog = [sol.clone(), nova.clone()];
        for invalid in ["--", "-m", "foo bar", "a/b", "a\nb", ""] {
            assert!(ModelId::try_from(invalid.to_owned()).is_err());
        }
        assert_eq!(select_model(None, None, &catalog), Ok(None));
        assert_eq!(
            select_model(Some(other), None, &catalog),
            Err("model_unavailable")
        );
        let mut req = fixture();
        req.model = select_model(Some(nova.clone()), None, &catalog).unwrap();
        let mut gate = Confirmation::default();
        let now = Instant::now();
        gate.issue("model-ticket".into(), req.clone(), now).unwrap();
        let accepted = gate
            .take("model-ticket", &req.scope, req.revision, &req.folder, now)
            .unwrap();
        let argv = arguments(&accepted);
        assert_eq!(&argv[8..], &["-m", "mock-nova", "-"]);
        assert!(!arguments(&fixture()).iter().any(|arg| arg == "-m"));
        let persisted = serde_json::json!({
            "id":"old","project":"p","tree":"t","node":"n",
            "folder":req.folder,"state":"completed","session":"12345678-1234-abcd-1234-0123456789ab"
        });
        let mut job: JobRecord = serde_json::from_value(persisted).unwrap();
        assert_eq!(select_model(None, Some(&job), &catalog), Ok(None));
        job.model = Some(sol.clone());
        assert_eq!(
            select_model(None, Some(&job), &catalog),
            Ok(Some(sol.clone()))
        );
        assert_eq!(
            select_model(Some(nova), Some(&job), &catalog),
            Err("invalid_model")
        );
        assert_eq!(
            select_model(None, Some(&job), &[]),
            Err("model_unavailable")
        );
        req.model = job.model.clone();
        req.resume = job.session;
        let argv = arguments(&req);
        assert_eq!(
            &argv[8..],
            &[
                "-m",
                "mock-sol",
                "resume",
                "12345678-1234-abcd-1234-0123456789ab",
                "-"
            ]
        );
    }

    #[test]
    fn accepts_typed_jsonl_no_wrong_or_oversized_session() {
        let mut events = Events::default();
        events
            .line(
                br#"{"type":"thread.started","thread_id":"12345678-1234-abcd-1234-0123456789ab"}"#,
            )
            .unwrap();
        events.line(br#"{"type":"turn.completed"}"#).unwrap();
        assert!(events.completed && !events.failed);
        assert_eq!(
            events.line(
                br#"{"type":"thread.started","thread_id":"12345678-1234-abcd-8888-0123456789ab"}"#
            ),
            Err(State::Failed)
        );
        assert_eq!(events.line(&[0; 256 * 1024 + 1]), Err(State::OutputLimit));
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Card {
    pub revision: u64,
    pub project: String,
    pub tree: String,
    pub title: String,
    pub prompt: String,
}
pub(crate) fn scoped_card(
    ws: &goosedesk_core::Workspace,
    scope: &Scope,
) -> Result<Card, &'static str> {
    let project = ws
        .projects
        .iter()
        .find(|p| p.id == scope.project)
        .ok_or("missing_card")?;
    let tree = project
        .trees
        .iter()
        .find(|t| t.id == scope.tree)
        .ok_or("missing_card")?;
    let node = tree
        .nodes
        .iter()
        .find(|n| n.id == scope.node)
        .ok_or("missing_card")?;
    let instruction = match scope.lang.as_str() {
        "uk" => {
            "Назви чат точно як title. Виконай task у цьому проєкті й перевір результат. Якщо task порожнє, уточни завдання."
        }
        "en" => {
            "Use title as the exact chat name. Carry out task in this project and verify the result. If task is empty, ask what to do."
        }
        _ => {
            "Назови чат точно как title. Выполни task в этом проекте и проверь результат. Если task пустое, уточни задачу."
        }
    };
    #[derive(Serialize)]
    struct TaskFields<'a> {
        title: &'a str,
        task: &'a str,
    }
    // Only the selected card's editable text is shown for explicit user review.
    // Never serialize other cards, comments, paths, settings or job history.
    let fields = serde_json::to_string_pretty(&TaskFields {
        title: &node.title,
        task: &node.notes,
    })
    .map_err(|_| "invalid_input")?;
    let mut prompt = format!("{instruction}\n\n");
    for ch in fields.chars() {
        // serde_json escapes ASCII control codes below U+0020, but not DEL/C1.
        // Preserve those characters as JSON escapes rather than clipping them.
        if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
            use std::fmt::Write as _;
            write!(prompt, "\\u{:04x}", u32::from(ch)).map_err(|_| "invalid_input")?;
        } else {
            prompt.push(ch);
        }
    }
    if !safe_prompt(&prompt) {
        return Err("invalid_input");
    }
    Ok(Card {
        revision: ws.revision,
        project: project.title.clone(),
        tree: tree.title.clone(),
        title: node.title.clone(),
        prompt,
    })
}

/// Planned CLI shape. Prompt is never an argument, and the caller cannot add
/// options. Real Windows launch is intentionally not wired to these arguments.
pub(crate) fn arguments(request: &Prepared) -> Vec<std::ffi::OsString> {
    use std::ffi::OsString;
    let strings = [
        "exec",
        "--json",
        "--color",
        "never",
        "--sandbox",
        "read-only",
        "--cd",
    ];
    let mut argv: Vec<_> = strings.into_iter().map(OsString::from).collect();
    argv.push(request.folder.path.as_os_str().to_owned());
    if let Some(model) = &request.model {
        argv.push("-m".into());
        argv.push(model.0.as_str().into());
    }
    if let Some(id) = request.resume.as_ref() {
        argv.push("resume".into());
        argv.push(id.into());
    }
    argv.push("-".into());
    argv
}

/// Process ownership is platform-specific; Windows requires assignment to a
/// kill-on-close job before the first thread executes. The monitor accepts no
/// command strings or OS paths from a prompt.
pub(crate) struct ChildIo<C> {
    pub process: C,
    pub stdin: Box<dyn std::io::Write + Send>,
    pub stdout: Box<dyn std::io::Read + Send>,
}
pub(crate) trait ChildControl {
    fn poll_success(&mut self) -> std::io::Result<Option<bool>>;
    /// Terminate the whole job, including descendants. Also used on success.
    fn terminate_tree(&mut self);
}

pub(crate) fn monitor<C: ChildControl>(
    io: ChildIo<C>,
    request: Prepared,
    cancelled: &std::sync::atomic::AtomicBool,
    limit: Duration,
) -> (State, Option<String>) {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        sync::{atomic::Ordering, mpsc},
        thread,
    };
    let ChildIo {
        mut process,
        mut stdin,
        stdout,
    } = io;
    let Prepared { prompt, resume, .. } = request;
    if cancelled.load(Ordering::Acquire) {
        process.terminate_tree();
        return (State::Cancelled, None);
    }
    let (input, input_done) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = input.send(stdin.write_all(prompt.as_bytes()));
    });
    let (tx, rx) = mpsc::sync_channel(8);
    thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        loop {
            let mut line = Vec::new();
            match (&mut stdout)
                .take(256 * 1024 + 1)
                .read_until(b'\n', &mut line)
            {
                Ok(0) => break,
                Err(err) => {
                    let _ = tx.send(Err(err));
                    break;
                }
                Ok(_) => {
                    if tx.send(Ok(line)).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut events = Events::default();
    let mut input_ok = false;
    let start = Instant::now();
    let terminal = loop {
        if cancelled.load(Ordering::Acquire) {
            break State::Cancelled;
        }
        if start.elapsed() >= limit.min(MAX_TIME) {
            break State::TimedOut;
        }
        if !input_ok {
            match input_done.try_recv() {
                Ok(Ok(())) => input_ok = true,
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => break State::Failed,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        match rx.recv_timeout(Duration::from_millis(15)) {
            Ok(Ok(line)) => {
                if let Err(state) = events.line(&line) {
                    break state;
                }
                if events
                    .session
                    .as_ref()
                    .zip(resume.as_ref())
                    .is_some_and(|(actual, expected)| actual != expected)
                {
                    events.session = None;
                    break State::Failed;
                }
            }
            Ok(Err(_)) => break State::Failed,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => match process.poll_success() {
                Ok(Some(true))
                    if input_ok
                        && events.session.is_some()
                        && events.completed
                        && !events.failed =>
                {
                    break State::Completed;
                }
                Ok(Some(_)) | Err(_) => break State::Failed,
                Ok(None) => thread::sleep(Duration::from_millis(3)),
            },
        }
    };
    process.terminate_tree();
    (terminal, events.session)
}

#[cfg(all(test, unix))]
#[path = "codex_fixture.rs"]
mod fixture;
