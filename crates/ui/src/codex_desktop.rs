use crate::{App, Icon, locale::Lang};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

fn ipc() -> Option<(JsValue, js_sys::Function)> {
    let window = web_sys::window()?;
    let current = window.location().origin().ok()?;
    if current != "http://127.0.0.1:4327" {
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
        <button id="node-menu-codex" type="button" role="menuitem" tabindex="-1"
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
            {move||match a.lang.get(){Lang::Uk=>"Доручити Codex",Lang::En=>"Delegate to Codex",Lang::Ru=>"Поручить Codex"}}
        </button>
    })
}
