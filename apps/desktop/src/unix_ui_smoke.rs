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
const MAP_READY: &str = "!!document.querySelector('.desk .sidebar') && !!document.querySelector('.map-grid.canvas-ready #canvas-node-demo-landing')";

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

fn dom_value(view: &WebviewWindow<Wry>, script: &str) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    view.eval_with_callback(script, move |json| {
        let _ = tx.send(json);
    })
    .ok()?;
    rx.recv_timeout(Duration::from_millis(1_500)).ok()
}

fn dom_true(view: &WebviewWindow<Wry>, script: &str) -> bool {
    dom_value(view, script).is_some_and(|value| value.trim() == "true")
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
        // A mounted card alone is not a ready map. During GTK's first frame or a
        // WebView callback delay, retry the actual DOM event only if the menu
        // isn't already associated with this card. Never call the provider IPC
        // directly as a fallback: the live menu is part of the contract.
        let context = format!(
            r#"
            (() => {{
                const node = document.getElementById({NODE:?});
                if (!node?.closest('.map-grid.canvas-ready')) return 'card-not-ready';
                if (node.getAttribute('aria-haspopup') !== 'menu') return 'card-disabled';
                if (node.getAttribute('aria-expanded') !== 'true') {{
                    const rect = node.getBoundingClientRect();
                    node.dispatchEvent(new MouseEvent('contextmenu', {{
                        button: 2, buttons: 2, bubbles: true, cancelable: true,
                        clientX: rect.left + 8, clientY: rect.top + 8
                    }}));
                }}
                if (node.getAttribute('aria-expanded') !== 'true') return 'menu-not-open';
                const button = document.querySelector('.node-context-menu #{button_id}');
                if (!button) return 'provider-button-missing';
                return button.disabled ? 'provider-button-disabled' : 'ready';
            }})()
        "#
        );
        let mut state = "evaluation-unavailable";
        let opened = until("could not open the demo card context menu", || {
            state = match dom_value(window, &context).as_deref().map(str::trim) {
                Some(r#""ready""#) => "ready",
                Some(r#""card-not-ready""#) => "card-not-ready",
                Some(r#""card-disabled""#) => "card-disabled",
                Some(r#""menu-not-open""#) => "menu-not-open",
                Some(r#""provider-button-missing""#) => "provider-button-missing",
                Some(r#""provider-button-disabled""#) => "provider-button-disabled",
                _ => "evaluation-unavailable",
            };
            state == "ready"
        });
        if opened.is_err() {
            eprintln!("Packaged demo: {brand} context readiness: {state}");
        }
        opened?;
        let click = format!(
            r#"
            (() => {{
                const node = document.getElementById({NODE:?});
                const button = document.querySelector('.node-context-menu #{button_id}');
                if (!button || button.disabled || node?.getAttribute('aria-expanded') !== 'true') return false;
                if (button.dataset.smokeClicked === 'true') return true;
                button.dataset.smokeClicked = 'true';
                button.click();
                return true;
            }})()
        "#
        );
        until(
            "could not invoke the ready native provider menu action",
            || handle.get_webview_window(REVIEW).is_some() || dom_true(window, &click),
        )?;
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
