use crate::{App, Icon, W, api, focus_after_render, trap_tab};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

const PUBLIC_RELEASES: &str = "https://github.com/goosevv/GooseDesk/releases/latest";

#[derive(Clone)]
enum State {
    Loading,
    Browser,
    Idle(String),
    Checking(String),
    Current(String),
    Offer { version: String, token: String },
    Installing(String),
    Starting,
    Committing,
    Updated(String),
    Interrupted(String),
    Failed { native: bool, detail: String },
}

#[component]
pub(super) fn UpdateControl(a: App) -> impl IntoView {
    let opened = RwSignal::new(false);
    let state = RwSignal::new(State::Loading);
    let busy = move || {
        state.with(|s| {
            matches!(
                s,
                State::Checking(_) | State::Installing(_) | State::Starting | State::Committing
            )
        })
    };
    let check = move || {
        let running = state.with_untracked(|s| match s {
            State::Idle(version) | State::Current(version) => version.clone(),
            _ => concat!("v", env!("CARGO_PKG_VERSION")).to_owned(),
        });
        state.set(State::Checking(running));
        spawn_local(async move {
            state.set(match api::update_check().await {
                Ok(api::UpdateCheck::Current { current_version }) => {
                    State::Current(current_version)
                }
                Ok(api::UpdateCheck::Ready { version, token, .. }) => {
                    State::Offer { version, token }
                }
                Err(e) => State::Failed {
                    native: true,
                    detail: e.detail,
                },
            });
            focus_after_render(".update-dialog #update-next");
        });
    };
    let refresh_status = move |initial: bool| {
        // Browser and macOS preview have no native updater. Avoid probing a
        // non-existent endpoint (and surfacing a 404) on every launch.
        if api::update_token().is_none() {
            state.set(State::Browser);
            return;
        }
        state.set(State::Loading);
        spawn_local(async move {
            state.set(match api::update_status().await {
                Ok(status) => match status.previous_result {
                    Some(api::UpdateNotice::Updated(version)) => {
                        opened.set(true);
                        State::Updated(version)
                    }
                    Some(api::UpdateNotice::Failed(version)) => {
                        opened.set(true);
                        State::Interrupted(version)
                    }
                    None => State::Idle(status.current_version),
                },
                Err(e) if e.status == Some(404) || e.status == Some(405) => State::Browser,
                Err(e) => State::Failed {
                    native: false,
                    detail: e.detail,
                },
            });
            if !initial || opened.get_untracked() {
                focus_after_render(".update-dialog #update-next");
            }
        });
    };
    // Local status only, no release check or remote fetch. Delivers a terminal
    // receipt after restarting in the installed payload.
    Effect::new(move || refresh_status(true));
    let quit_blocked = move || {
        a.busy.get()
            || a.transfer_open.get()
            || a.dialog.get().is_some()
            || a.preview.with(|v| v.is_some())
            || a.patch.with(|p| !p.trim().is_empty())
    };
    let install = move || {
        if quit_blocked() {
            return;
        }
        let State::Offer { version, token } = state.get_untracked() else {
            return;
        };
        state.set(State::Installing(version.clone()));
        spawn_local(async move {
            state.set(match api::update_install(&version, &token).await {
                Ok(api::UpdateHandoff::Starting) => State::Starting,
                Ok(api::UpdateHandoff::Committing) => State::Committing,
                Err(e) => State::Failed {
                    native: true,
                    detail: e.detail,
                },
            });
        });
    };
    let close = move || {
        if busy() {
            return;
        }
        opened.set(false);
        if state.with_untracked(|s| matches!(s, State::Updated(_) | State::Interrupted(_))) {
            refresh_status(false);
        }
        focus_after_render("#goosedesk-update-trigger");
    };
    view! {
        <button class="update-link" type="button" id="goosedesk-update-trigger" title=move||a.s(W::UpdateHelp)
            aria-haspopup="dialog" on:click=move|_|{
                opened.set(true);
                if state.with_untracked(|s|matches!(s,State::Failed{native:false,..})) {
                    refresh_status(false);
                }
                focus_after_render(".update-dialog #update-close");
            }><Icon name="download"/><span>{move||a.s(W::Update)}</span><small>{concat!("v",env!("CARGO_PKG_VERSION"))}</small></button>
        <Show when=move||opened.get()>
            <div class="modal-backdrop update-backdrop">
                <section class="modal update-dialog" role="dialog" aria-modal="true" aria-labelledby="update-heading" on:keydown=move|e|{
                    if e.key()=="Escape" {e.prevent_default();close();}
                    if e.key()=="Tab" {trap_tab(e);}
                }>
                    <div class="modal-top">
                        <h2 id="update-heading">{move||a.s(W::Update)}</h2>
                        <button class="icon-button" id="update-close" disabled=busy aria-label=move||a.s(W::Close) on:click=move|_|close()><Icon name="close"/></button>
                    </div>
                    <div class="update-content" aria-live="polite" aria-busy=move||busy().to_string()>
                        {move||match state.get(){
                            State::Loading=>view!{<p>{move||a.s(W::UpdateDetect)}</p>}.into_any(),
                            State::Browser=>view!{<p>{move||a.s(W::UpdateBrowser)}</p>
                                <a id="update-next" class="secondary" href=PUBLIC_RELEASES target="_blank" rel="noopener noreferrer">{move||a.s(W::UpdateOpen)}</a>}.into_any(),
                            State::Idle(version)=>view!{<p>{move||a.s(W::CurrentVersion)}": "{version}</p>
                                <button type="button" id="update-next" class="primary" on:click=move|_|check()>{move||a.s(W::UpdateCheck)}</button>}.into_any(),
                            State::Checking(version)=>view!{<p>{move||a.s(W::CurrentVersion)}": "{version}</p>
                                <p class="quiet">{move||a.s(W::UpdateChecking)}</p>}.into_any(),
                            State::Current(version)=>view!{<p>{move||a.s(W::UpdateCurrent)}" ("{version}")"</p>
                                <button type="button" id="update-next" class="secondary" on:click=move|_|check()>{move||a.s(W::UpdateCheck)}</button>}.into_any(),
                            State::Offer{version,..}=>view!{<p><strong>{move||a.s(W::UpdateReady)}" "{version}</strong></p>
                                <p class="quiet">{move||a.s(if quit_blocked(){W::UpdateDirty}else{W::UpdateExplain})}</p>
                                <button type="button" id="update-next" class="primary" disabled=quit_blocked on:click=move|_|install()>{move||a.s(W::UpdateInstall)}</button>}.into_any(),
                            State::Installing(version)=>view!{<p>{move||a.s(W::UpdateInstalling)}" "{version}"…"</p>}.into_any(),
                            State::Starting=>view!{<p>{move||a.s(W::UpdateStarting)}</p>}.into_any(),
                            State::Committing=>view!{<p>{move||a.s(W::UpdateCommitting)}</p>}.into_any(),
                            State::Updated(version)=>view!{<p>{move||a.s(W::UpdateCompleted)}" "{version}</p>
                                <button type="button" id="update-next" class="secondary" on:click=move|_|close()>{move||a.s(W::Close)}</button>}.into_any(),
                            State::Interrupted(version)=>view!{<p class="update-error">{move||a.s(W::UpdateRestartFailed)}" "{version}</p>
                                <button type="button" id="update-next" class="secondary" on:click=move|_|check()>{move||a.s(W::Retry)}</button>}.into_any(),
                            State::Failed{native,detail}=>view!{<p class="update-error">{move||a.s(W::UpdateFailed)}</p>
                                {(!detail.is_empty()).then(||view!{<p class="quiet">{detail}</p>})}
                                <button type="button" id="update-next" class="secondary" on:click=move|_|if native{check();}else{refresh_status(false);}>{move||a.s(W::Retry)}</button>}.into_any(),
                        }}
                    </div>
                </section>
            </div>
        </Show>
    }
}
