use crate::{App, locale::Lang};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

/// Private Windows-only settings commands. POSIX does not inherit these.
pub(super) fn ipc() -> Option<(JsValue, js_sys::Function)> {
    let window = web_sys::window()?;
    if window.location().origin().ok()? != "http://127.0.0.1:4319" {
        return None;
    }
    bridge(&window)
}

fn handoff_ipc() -> Option<(JsValue, js_sys::Function)> {
    let window = web_sys::window()?;
    match window.location().origin().ok()?.as_str() {
        "http://127.0.0.1:4319" => bridge(&window),
        "http://127.0.0.1:4320" | "http://127.0.0.1:4321" => {
            // Set by the native app only when its narrow review backend is registered.
            // The definitive origin and window checks still live in native commands.
            if js_sys::Reflect::get(
                &window,
                &JsValue::from_str("__GOOSEDESK_UNIX_PROVIDER_REVIEW"),
            )
            .ok()?
            .as_bool()
                != Some(true)
            {
                return None;
            }
            bridge(&window)
        }
        _ => None,
    }
}

fn bridge(window: &web_sys::Window) -> Option<(JsValue, js_sys::Function)> {
    let internal = js_sys::Reflect::get(window, &JsValue::from_str("__TAURI_INTERNALS__")).ok()?;
    let invoke = js_sys::Reflect::get(&internal, &JsValue::from_str("invoke"))
        .ok()?
        .dyn_into()
        .ok()?;
    Some((internal, invoke))
}
// Provider marks identify the destination only; see provider-marks/NOTICE.md.
// The native layer owns the folder binding, task text and confirmation window.
#[derive(Clone, Copy)]
enum Handoff {
    Codex,
    Claude,
}
impl Handoff {
    fn menu_id(self) -> &'static str {
        match self {
            Self::Codex => "node-menu-codex",
            Self::Claude => "node-menu-claude",
        }
    }
    fn command(self) -> &'static str {
        match self {
            Self::Codex => "codex_open_review",
            Self::Claude => "claude_open_review",
        }
    }
    fn logo(self, dark: bool) -> &'static str {
        match self {
            Self::Codex if dark => "/provider-marks/openai-blossom-white.svg",
            Self::Codex => "/provider-marks/openai-blossom-black.svg",
            Self::Claude => "/provider-marks/claude-logo.svg",
        }
    }
    fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Codex, Lang::Ru) => "Открыть в Codex Desktop",
            (Self::Codex, Lang::Uk) => "Відкрити в Codex Desktop",
            (Self::Codex, Lang::En) => "Open in Codex Desktop",
            (Self::Claude, Lang::Ru) => "Открыть в Claude Code",
            (Self::Claude, Lang::Uk) => "Відкрити в Claude Code",
            (Self::Claude, Lang::En) => "Open in Claude Code",
        }
    }
    fn error(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Codex, Lang::Ru) => {
                "Не удалось открыть окно Codex Desktop. Закройте предыдущий просмотр, если он ещё открыт."
            }
            (Self::Codex, Lang::Uk) => {
                "Не вдалося відкрити вікно Codex Desktop. Закрийте попередній перегляд, якщо він ще відкритий."
            }
            (Self::Codex, Lang::En) => {
                "Could not open the Codex Desktop review. Close the previous review if it is still open."
            }
            (Self::Claude, Lang::Ru) => {
                "Не удалось открыть окно Claude Code. Закройте предыдущий просмотр, если он ещё открыт."
            }
            (Self::Claude, Lang::Uk) => {
                "Не вдалося відкрити вікно Claude Code. Закрийте попередній перегляд, якщо він ще відкритий."
            }
            (Self::Claude, Lang::En) => {
                "Could not open the Claude Code review. Close the previous review if it is still open."
            }
        }
    }
}

#[component]
pub(crate) fn HandoffNodeMenu(a: App, node_id: String, close_menu: Callback<()>) -> impl IntoView {
    handoff_ipc().is_some().then(|| {
        [Handoff::Codex, Handoff::Claude].into_iter().map(|destination| {
            let node_id = node_id.clone();
            view! {
                <button id=destination.menu_id() class="handoff-menu-item" type="button" role="menuitem" tabindex="-1" aria-haspopup="dialog"
                    disabled=move||a.preview.with(Option::is_some)
                    on:click=move |_| {
                        if a.preview.with_untracked(Option::is_some) { return; }
                        let Some((internal,invoke)) = handoff_ipc() else { return; };
                        let (project,tree)=a.ids();
                        let params=serde_json::json!({"scope":{
                            "project":project,"tree":tree,"node":node_id,
                            "lang":a.lang.get_untracked().code(),"dark":a.dark.get_untracked()
                        }});
                        let Ok(js)=js_sys::JSON::parse(&params.to_string()) else { return; };
                        close_menu.run(());
                        spawn_local(async move {
                            let result = match invoke.call2(&internal,&JsValue::from_str(destination.command()),&js)
                                .and_then(|v|v.dyn_into::<js_sys::Promise>()) {
                                Ok(promise)=>JsFuture::from(promise).await,
                                Err(error)=>Err(error),
                            };
                            if result.is_err() {
                                a.error.set(destination.error(a.lang.get_untracked()).into());
                            }
                        });
                    }>
                    <span class="handoff-logo" aria-hidden="true">
                        <img src=move||destination.logo(a.dark.get()) alt="" draggable="false"
                            class:handoff-logo-claude=matches!(destination,Handoff::Claude)/>
                    </span>
                    {move||destination.label(a.lang.get())}
                </button>
            }
        }).collect_view()
    })
}

/// Only the native, loopback-hosted map can open the bundled settings window.
#[component]
pub(crate) fn CodexSettingsButton(a: App) -> impl IntoView {
    let label = move || match a.lang.get() {
        Lang::Ru => "Настройки Codex",
        Lang::Uk => "Налаштування Codex",
        Lang::En => "Codex settings",
    };
    ipc().is_some().then(|| view! {
        <button class="icon-button" id="goosedesk-codex-settings" type="button"
            title=label aria-label=label aria-haspopup="dialog" on:click=move |_| {
                let Some((bridge, invoke)) = ipc() else {return};
                let payload = serde_json::json!({"lang":a.lang.get_untracked().code(),"dark":a.dark.get_untracked()});
                let Ok(params) = js_sys::JSON::parse(&payload.to_string()) else {return};
                spawn_local(async move {
                    let opened = match invoke.call2(&bridge,&JsValue::from_str("codex_open_settings"),&params)
                        .and_then(|v| v.dyn_into::<js_sys::Promise>()) {
                        Ok(p) => JsFuture::from(p).await.is_ok(),
                        Err(_) => false,
                    };
                    if !opened {
                        a.error.set(match a.lang.get_untracked() {
                            Lang::Ru => "Не удалось открыть настройки Codex.",
                            Lang::Uk => "Не вдалося відкрити налаштування Codex.",
                            Lang::En => "Could not open Codex settings.",
                        }.into());
                    }
                });
            }>
                <svg class="ico" aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                    <rect x="3" y="4" width="18" height="16" rx="3"/><path d="m7 9 3 3-3 3m6 0h4"/>
                </svg>
        </button>
    })
}
