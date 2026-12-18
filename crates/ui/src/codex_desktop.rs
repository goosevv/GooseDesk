use crate::{App, Icon, locale::Lang};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

fn ipc() -> Option<(JsValue, js_sys::Function)> {
    let window = web_sys::window()?;
    let current = window.location().origin().ok()?;
    if current != "http://127.0.0.1:4319" {
        return None;
    }
    let internal = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI_INTERNALS__")).ok()?;
    let invoke = js_sys::Reflect::get(&internal, &JsValue::from_str("invoke"))
        .ok()?
        .dyn_into()
        .ok()?;
    Some((internal, invoke))
}
#[component]
pub(crate) fn CodexNodeMenu(a: App, node_id: String, close_menu: Callback<()>) -> impl IntoView {
    let available = ipc().is_some();
    available.then(||view! {
        <button id="node-menu-codex" type="button" role="menuitem" tabindex="-1" aria-haspopup="dialog"
          disabled=move||a.preview.with(Option::is_some)
          on:click=move |_| {
            if a.preview.with_untracked(Option::is_some) { return; }
            let Some((internal,invoke)) = ipc() else {return;};
            let (project,tree)=a.ids();
            let params=serde_json::json!({"scope":{
                "project":project,"tree":tree,"node":node_id,
                "lang":a.lang.get_untracked().code(),"dark":a.dark.get_untracked()
            }});
            let Ok(js)=js_sys::JSON::parse(&params.to_string()) else {return;};
            close_menu.run(());
            spawn_local(async move {
                let result = match invoke.call2(&internal,&JsValue::from_str("codex_open_review"),&js).and_then(|v|v.dyn_into::<js_sys::Promise>()) {
                    Ok(promise)=>JsFuture::from(promise).await,
                    Err(error)=>Err(error),
                };
                if result.is_err() {
                    let message=match a.lang.get_untracked() {
                        Lang::Uk=>"Не вдалося відкрити вікно Codex. Закрийте попередній перегляд, якщо він ще відкритий.",
                        Lang::En=>"Could not open the Codex review. Close the previous review if it is still open.",
                        Lang::Ru=>"Не удалось открыть окно Codex. Закройте предыдущий просмотр, если он ещё открыт.",
                    };
                    a.error.set(message.into());
                }
            });
          }>
            <Icon name="git-branch"/>
            {move||match a.lang.get(){Lang::Uk=>"Відкрити в Codex Desktop",Lang::En=>"Open in Codex Desktop",Lang::Ru=>"Открыть в Codex Desktop"}}
        </button>
    })
}

/// Only the native, loopback-hosted map can open the bundled settings window.
#[component]
pub(crate) fn CodexSettingsButton(a: App) -> impl IntoView {
    let label = move || match a.lang.get() {
        Lang::Ru => "Настройки Codex CLI",
        Lang::Uk => "Налаштування Codex CLI",
        Lang::En => "Codex CLI settings",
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
