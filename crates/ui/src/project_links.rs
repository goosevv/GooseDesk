//! Small browser-origin settings. Repository links never enter a Workspace,
//! patch, API JSON, export or provider prompt. Native paths stay in their popup.
use crate::{App, Icon, W, codex_desktop, focus_after_render, project_actions, setting, trap_tab};
use goosedesk_core::repository_url::github_repo_url;
use leptos::prelude::*;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::{JsFuture, spawn_local};

fn storage_key(id: &str) -> String {
    format!("goosedesk.project-github.v1:{id}")
}

fn save_repo(id: &str, input: &str) -> Result<(), W> {
    let page = if input.trim_matches(' ').is_empty() {
        None
    } else {
        Some(github_repo_url(input).ok_or(W::ProjectRepoInvalid)?)
    };
    let store = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or(W::ProjectRepoSaveError)?;
    let key = storage_key(id);
    let stored = match page {
        Some(page) => store.set_item(&key, page),
        None => store.remove_item(&key),
    };
    stored.map_err(|_| W::ProjectRepoSaveError)
}

#[component]
pub(super) fn LinksDialog(a: App, id: String, title: String) -> impl IntoView {
    let saved = setting(&storage_key(&id)).filter(|url| github_repo_url(url) == Some(url.as_str()));
    let input = RwSignal::new(saved.clone().unwrap_or_default());
    let invalid = RwSignal::new(None::<W>);
    let folder_error = RwSignal::new(false);
    let opening = RwSignal::new(false);
    let id = StoredValue::new(id);
    let native = codex_desktop::ipc().is_some();
    let save = move |e: web_sys::SubmitEvent| {
        e.prevent_default();
        if a.busy.get_untracked()
            || a.preview.with_untracked(Option::is_some)
            || opening.get_untracked()
        {
            return;
        }
        match id.with_value(|k| save_repo(k, &input.get_untracked())) {
            Ok(()) => project_actions::close_action(a),
            Err(reason) => {
                invalid.set(Some(reason));
                focus_after_render("#project-repo-url");
            }
        }
    };
    let open_folder = move |_| {
        if opening.get_untracked() {
            return;
        }
        let Some((api, invoke)) = codex_desktop::ipc() else {
            return;
        };
        let payload = serde_json::json!({
            "projectId":id.get_value(),"lang":a.lang.get_untracked().code(),"dark":a.dark.get_untracked()
        });
        let Ok(js) = js_sys::JSON::parse(&payload.to_string()) else {
            return;
        };
        folder_error.set(false);
        opening.set(true);
        spawn_local(async move {
            use wasm_bindgen::JsCast;
            let result = match invoke
                .call2(
                    &api,
                    &JsValue::from_str("project_folder_open_settings"),
                    &js,
                )
                .and_then(|value| value.dyn_into::<js_sys::Promise>())
            {
                Ok(promise) => JsFuture::from(promise).await.is_ok(),
                Err(_) => false,
            };
            let _ = opening.try_set(false);
            let _ = folder_error.try_set(!result);
        });
    };
    view! {
        <div class="modal-backdrop">
            <section class="modal project-dialog project-links-dialog" role="dialog" aria-modal="true" aria-labelledby="project-action-title"
                on:keydown=move|e:web_sys::KeyboardEvent|{
                    if e.key()=="Escape"&&!opening.get_untracked(){
                        e.prevent_default();e.stop_propagation();project_actions::close_action(a);
                    } else if e.key()=="Tab" {trap_tab(e);}
                }>
                <div class="modal-top"><h2 id="project-action-title">{move||a.s(W::ProjectLinks)}</h2></div>
                <p class="project-action-target">{title}</p>
                <form on:submit=save>
                    <label class="field">{move||a.s(W::ProjectRepo)}
                        <input id="project-repo-url" type="text" inputmode="url" name="repository"
                            placeholder="https://github.com/owner/repository" prop:value=move||input.get()
                            maxlength="256" autocomplete="off" spellcheck="false" autofocus
                            aria-invalid=move||invalid.get().is_some().to_string()
                            aria-describedby=move||if invalid.get().is_some(){"project-repo-help project-repo-error"}else{"project-repo-help"}
                            on:input=move|e|{invalid.set(None);input.set(event_target_value(&e));}/>
                    </label>
                    <p class="quiet project-link-help" id="project-repo-help">{move||a.s(W::ProjectRepoHelp)}</p>
                    {move||invalid.get().map(|failure|view!{<p id="project-repo-error" class="project-action-error" role="alert">{move||a.s(failure)}</p>})}
                    {saved.map(|href|view!{
                        <a class="secondary project-repo-open" href=href target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">
                            <Icon name="git-branch"/>{move||a.s(W::ProjectRepoOpen)}
                        </a>
                    })}
                    <section class="project-folder-settings" aria-labelledby="project-folder-title">
                        <h3 id="project-folder-title">{move||a.s(W::ProjectFolder)}</h3>
                        <p class="quiet project-link-help">{move||a.s(if native{W::ProjectFolderHelp}else{W::ProjectFolderUnavailable})}</p>
                        {native.then(||view!{
                            <button class="secondary" id="native-project-folder-settings" type="button" aria-haspopup="dialog"
                                disabled=move||opening.get()||a.busy.get() on:click=open_folder>
                                <Icon name="folder"/>{move||a.s(W::ProjectFolderConfigure)}
                            </button>
                            <Show when=move||folder_error.get()><p role="alert" class="project-action-error">{move||a.s(W::ProjectFolderOpenFailed)}</p></Show>
                        })}
                    </section>
                    <div class="modal-actions">
                        <button class="secondary project-cancel" type="button" disabled=move||opening.get()
                            on:click=move|_|project_actions::close_action(a)>{move||a.s(W::Cancel)}</button>
                        <button class="primary" type="submit" disabled=move||opening.get()||a.busy.get()>{move||a.s(W::Save)}</button>
                    </div>
                </form>
            </section>
        </div>
    }
}
