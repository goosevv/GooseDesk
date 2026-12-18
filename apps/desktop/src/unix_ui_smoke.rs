//! Packaged QA mode: exercise the actual WebView and its review capabilities,
//! with the bundled demo card only. Never pick a directory, prepare a launch,
//! call a provider, or send a draft.
use crate::{
    codex_job::{self, Scope},
    unix_review::{Native, REVIEW},
};
use std::{
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow, Wry};

const NODE: &str = "canvas-node-demo-landing";
const MAP_READY: &str = "!!document.querySelector('.desk .sidebar') && !!document.getElementById('canvas-node-demo-landing')";

fn until(label: &'static str, mut condition: impl FnMut() -> bool) -> Result<(), &'static str> {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if condition() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(label)
}

fn dom_true(view: &WebviewWindow<Wry>, script: &str) -> bool {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    view.eval_with_callback(script, move |json| {
        let _ = tx.send(json);
    })
    .is_ok()
        && rx
            .recv_timeout(Duration::from_millis(650))
            .is_ok_and(|value| value.trim() == "true")
}

fn expected_composer() -> Result<String, &'static str> {
    let demo = goosedesk_core::Workspace::demo();
    let exact = ["ru", "uk", "en"].map(|lang| {
        codex_job::scoped_card(
            &demo,
            &Scope {
                project: "demo-launch".into(),
                tree: "demo-launch-plan".into(),
                node: "demo-landing".into(),
                lang: lang.into(),
                dark: false,
            },
        )
        .map(|card| card.prompt)
    });
    let [ru, uk, en] = exact;
    serde_json::to_string(&serde_json::json!({
        "ru": ru?, "uk": uk?, "en": en?,
    }))
    .map_err(|_| "could not serialize the fixed demo composer")
}

fn check(window: &WebviewWindow<Wry>, handle: &AppHandle<Wry>) -> Result<(), &'static str> {
    until("seeded map did not render", || dom_true(window, MAP_READY))?;
    let expected = expected_composer()?;
    for (button_id, brand) in [
        ("node-menu-codex", "Codex"),
        ("node-menu-claude", "Claude Code"),
    ] {
        let context = format!(
            r#"
            (() => {{
                const node = document.getElementById({NODE:?});
                if (!node) return false;
                const rect = node.getBoundingClientRect();
                node.dispatchEvent(new MouseEvent('contextmenu', {{
                    button: 2, buttons: 2, bubbles: true, cancelable: true,
                    clientX: rect.left + 8, clientY: rect.top + 8
                }}));
                return true;
            }})()
        "#
        );
        if !dom_true(window, &context) {
            return Err("could not invoke the demo card context menu");
        }
        let click = format!(
            r#"
            (() => {{
                const button = document.getElementById({button_id:?});
                if (!button || button.disabled) return false;
                button.click();
                return true;
            }})()
        "#
        );
        until("the native provider menu action is missing", || {
            dom_true(window, &click)
        })?;
        let mut popup = None;
        until("native review window did not open", || {
            popup = handle.get_webview_window(REVIEW);
            popup.is_some()
        })?;
        let popup = popup.ok_or("native review window disappeared")?;
        let ready = format!(
            r#"
            (() => {{
                const root = document.documentElement;
                const form = document.getElementById('form');
                const prompt = document.getElementById('prompt');
                const expected = {expected};
                return root.dataset.reviewBrand === {brand:?}
                    && root.lang in expected
                    && form && !form.hidden
                    && prompt?.value === expected[root.lang]
                    && document.getElementById('error').hidden
                    && document.getElementById('approve').disabled
                    && document.querySelector('.target-picker').hidden
                    && document.getElementById('cli-options').hidden
                    && !document.getElementById('confirmation').open;
            }})() === true
        "#
        );
        until(
            "bundled review did not render the exact unsent demo composer",
            || dom_true(&popup, &ready),
        )?;

        // The map cannot read the scoped review, even while that real popup is open.
        let isolation = r#"
            (() => {
                const root = document.documentElement;
                if (!root.dataset.smokeAcl) {
                    root.dataset.smokeAcl = 'checking';
                    window.__TAURI_INTERNALS__.invoke('codex_review', {}).then(
                        () => root.dataset.smokeAcl = 'allowed',
                        () => root.dataset.smokeAcl = 'denied'
                    );
                }
                return root.dataset.smokeAcl === 'denied';
            })()
        "#;
        until(
            "loopback map unexpectedly received privileged review access",
            || dom_true(window, isolation),
        )?;
        popup
            .close()
            .map_err(|_| "could not close the native reviewer")?;
        until(
            "closing the reviewer did not clear the scoped state",
            || {
                handle.get_webview_window(REVIEW).is_none()
                    && handle.state::<Native>().review_is_closed()
            },
        )?;
        until("closing the reviewer disturbed the main workspace", || {
            dom_true(window, MAP_READY)
        })?;
    }
    Ok(())
}

pub(crate) fn run(window: WebviewWindow<Wry>, handle: AppHandle<Wry>, engine: &'static str) {
    thread::spawn(move || {
        match check(&window, &handle) {
            Ok(()) => {
                println!("{engine} rendered the project workspace");
                println!("Native Codex and Claude draft reviewers rendered and closed");
                // Closing the actual last window exercises the product's native
                // exit path; the packaging test also checks the socket is gone.
                if window.close().is_err() {
                    eprintln!("Could not close the packaged test map window");
                    handle.exit(2);
                }
            }
            Err(stage) => {
                eprintln!("GooseDesk packaged UI smoke: {stage}");
                handle.exit(2);
            }
        }
    });
}
