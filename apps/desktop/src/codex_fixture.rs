//! Tests the review contract with an isolated, synthetic CLI subprocess.
//! This code is never compiled into the application.
use super::{ChildControl, ChildIo, Prepared, State, arguments, monitor, tests::fixture};
use std::{
    io,
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}
struct UnixJob(Child);
impl ChildControl for UnixJob {
    fn poll_success(&mut self) -> io::Result<Option<bool>> {
        self.0.try_wait().map(|s| s.map(|e| e.success()))
    }
    fn terminate_tree(&mut self) {
        unsafe {
            kill(-(self.0.id() as i32), 9);
        }
        let _ = self.0.wait();
    }
}
const SCRIPT: &str = r#"import json, subprocess, sys, time, os
argv = sys.argv[2:]
assert argv[0] == "exec" and argv[-1] == "-" and "--last" not in argv
prompt = sys.stdin.read().encode()
assert prompt == "точний текст\n --odd | command\n".encode()
assert not os.getenv("OPENAI_API_KEY") and not os.getenv("HOME")
m = sys.argv[1]
if m == "hang":
    subprocess.Popen([sys.executable, "-I", "-c", "import time;time.sleep(20)"])
    time.sleep(20)
elif m == "spam":
    sys.stdout.buffer.write(b"x" * 400000)
else:
    ident = argv[-2] if "resume" in argv else "12345678-1234-abcd-1234-0123456789ab"
    print(json.dumps({"type": "thread.started", "thread_id": ident}), flush=True)
    print(json.dumps({"type": "turn.completed"}), flush=True)
"#;

fn mock_task(
    python: &Path,
    req: Prepared,
    mode: &str,
    limit: Duration,
    cancel_after: Option<Duration>,
) -> (State, Option<String>) {
    let mut child = Command::new(python)
        .args(["-I", "-c", SCRIPT, mode])
        .args(arguments(&req))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear()
        .env("LC_ALL", "C.UTF-8")
        .process_group(0)
        .spawn()
        .unwrap();
    let stdin = Box::new(child.stdin.take().unwrap());
    let stdout = Box::new(child.stdout.take().unwrap());
    let cancelled = Arc::new(AtomicBool::new(false));
    let other = cancelled.clone();
    if let Some(when) = cancel_after {
        thread::spawn(move || {
            thread::sleep(when);
            other.store(true, Ordering::Release);
        });
    }
    monitor(
        ChildIo {
            process: UnixJob(child),
            stdin,
            stdout,
        },
        req,
        &cancelled,
        limit,
    )
}

#[test]
fn fake_cli_carries_literal_stdin_and_exact_resume_not_last() {
    let mut req = fixture();
    let python = Path::new("/usr/bin/python3");
    let (status, session) = mock_task(python, req.clone(), "print", Duration::from_secs(2), None);
    assert_eq!(status, State::Completed);
    let id = "78901234-5678-abcd-1234-0123456789ab";
    assert_ne!(session.as_deref(), Some(id));
    req.resume = Some(id.into());
    let (status, session) = mock_task(python, req, "print", Duration::from_secs(2), None);
    assert_eq!(status, State::Completed);
    assert_eq!(session.as_deref(), Some(id));
}
#[test]
fn fake_cli_interruption_and_output_are_bounded() {
    let python = Path::new("/usr/bin/python3");
    let began = Instant::now();
    assert_eq!(
        mock_task(
            python,
            fixture(),
            "hang",
            Duration::from_secs(8),
            Some(Duration::from_millis(250))
        )
        .0,
        State::Cancelled
    );
    assert_eq!(
        mock_task(python, fixture(), "hang", Duration::from_millis(250), None).0,
        State::TimedOut
    );
    assert_eq!(
        mock_task(python, fixture(), "spam", Duration::from_secs(3), None).0,
        State::OutputLimit
    );
    assert!(began.elapsed() < Duration::from_secs(5));
}

fn sample_workspace(description: &str) -> goosedesk_core::Workspace {
    serde_json::from_value(serde_json::json!({
        "revision":23,"projects":[{"id":"p","title":"Project","trees":[{"id":"t","title":"Tree","nodes":[
        {"id":"n","parent_id":null,"title":"Кодревью 18.12","kind":"task","status":"doing",
        "next_step":"Запусти тести","notes":description,
        "comments":[{"id":"c","text":"private comment"}]},
        {"id":"s","parent_id":null,"title":"unrelated sibling","notes":"unrelated note","kind":"idea","status":"todo"},
        {"id":"child","parent_id":"n","title":"child branch","kind":"task","status":"todo"}
    ]}]}]})).unwrap()
}

#[test]
fn snapshot_has_selected_card_description_but_no_other_cards_or_comments() {
    let description = "Перевір вікна й оновлення.\nКритерій: обидві теми, шлях C:\\Repo & тести.";
    let mut req = fixture();
    for lang in ["ru", "uk", "en"] {
        req.scope.lang = lang.into();
        let card = super::scoped_card(&sample_workspace(description), &req.scope).unwrap();
        let (instruction, data) = card.prompt.split_once("\n\n").unwrap();
        let (rename, act) = match lang {
            "ru" => ("Назови чат точно как title", "Выполни task"),
            "uk" => ("Назви чат точно як title", "Виконай task"),
            _ => ("Use title as the exact chat name", "Carry out task"),
        };
        assert!(instruction.contains(rename) && instruction.contains(act));
        // Ordinary local tasks should still open as a filled Desktop draft.
        assert!(
            crate::desktop_handoff::DesktopLink::new(
                Path::new(r"C:\Projects\GooseDesk"),
                &card.prompt,
                crate::desktop_handoff::DesktopMode::Draft
            )
            .is_ok()
        );
        let fields: serde_json::Value = serde_json::from_str(data).unwrap();
        assert_eq!(
            fields,
            serde_json::json!({
                "title":"Кодревью 18.12", "task":description
            })
        );
        for hidden in [
            "unrelated sibling",
            "unrelated note",
            "child branch",
            "private comment",
        ] {
            assert!(!card.prompt.contains(hidden));
        }
        assert_eq!(card.revision, 23);
        let empty = super::scoped_card(&sample_workspace(""), &req.scope).unwrap();
        assert!(empty.prompt.contains("\"task\": \"\""));
    }
}

#[test]
fn large_card_description_survives_manual_desktop_handoff() {
    use crate::desktop_handoff::{DesktopLink, DesktopMode};
    // JSON escapes valid but awkward control characters. No silent clipping.
    let description = "🙂Ж".repeat(4000) + &"\u{1}".repeat(8000) + "\u{007f}\u{0085}";
    let req = fixture();
    let card = super::scoped_card(&sample_workspace(&description), &req.scope).unwrap();
    let (_, fields) = card.prompt.split_once("\n\n").unwrap();
    let fields: serde_json::Value = serde_json::from_str(fields).unwrap();
    assert_eq!(fields["task"], description);
    let path = Path::new(r"C:\Repo");
    assert!(matches!(
        DesktopLink::new(path, &card.prompt, DesktopMode::Draft),
        Err("desktop_link_too_long")
    ));
    assert!(DesktopLink::new(path, &card.prompt, DesktopMode::FolderOnly).is_ok());
}
