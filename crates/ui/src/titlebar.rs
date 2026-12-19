use crate::{App, Icon, W, api, focus_after_render, trap_tab};
use leptos::{
    leptos_dom::helpers::{set_timeout, window_event_listener},
    prelude::*,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;

#[derive(Clone, Copy)]
struct Chrome {
    available: RwSignal<bool>,
    maximized: RwSignal<bool>,
    busy: RwSignal<bool>,
    dragging: RwSignal<bool>,
    confirm: RwSignal<bool>,
    revision: RwSignal<u32>,
}
impl Chrome {
    fn new() -> Self {
        Self {
            available: RwSignal::new(false),
            maximized: RwSignal::new(false),
            busy: RwSignal::new(false),
            dragging: RwSignal::new(false),
            confirm: RwSignal::new(false),
            revision: RwSignal::new(0),
        }
    }
    fn token() -> Option<String> {
        let window = web_sys::window()?;
        let val = js_sys::Reflect::get(
            window.as_ref(),
            &JsValue::from_str("__GOOSEDESK_WINDOW_TOKEN"),
        )
        .ok()?;
        val.as_string().filter(|s| !s.is_empty() && s.len() <= 256)
    }
    fn tick(self) -> u32 {
        let revision = self.revision.get_untracked().wrapping_add(1);
        self.revision.set(revision);
        revision
    }
    fn refresh(self, debounce: bool) {
        let Some(token) = Self::token() else { return };
        let revision = self.tick();
        let fetch = move || {
            if self.revision.get_untracked() != revision || self.busy.get_untracked() {
                return;
            }
            spawn_local(async move {
                let state = api::window_status(&token).await;
                if self.revision.get_untracked() != revision {
                    return;
                }
                if let Ok(state) = state {
                    self.available.set(state.available);
                    self.maximized.set(state.maximized);
                }
            });
        };
        if debounce {
            set_timeout(fetch, std::time::Duration::from_millis(90));
        } else {
            fetch();
        }
    }
    fn request(self, app: App, action: &'static str) {
        if !self.available.get_untracked() || self.busy.get_untracked() {
            return;
        }
        let Some(token) = Self::token() else { return };
        let drag = action == "start_dragging";
        if drag {
            if self.dragging.get_untracked() {
                return;
            }
            self.dragging.set(true);
        } else {
            self.busy.set(true);
        }
        let revision = if drag {
            self.revision.get_untracked()
        } else {
            self.tick()
        };
        spawn_local(async move {
            match api::window_action(&token, action).await {
                Ok(status) if !drag && self.revision.get_untracked() == revision => {
                    self.available.set(status.available);
                    self.maximized.set(status.maximized);
                }
                Err(error) if !drag && (action != "close" || error.status.is_some()) => {
                    app.error.set(app.label(W::WindowFailed).into());
                }
                _ => {}
            }
            if drag {
                self.dragging.set(false);
            } else {
                self.busy.set(false);
                self.refresh(true);
            }
        });
    }
    fn closing(self, app: App) {
        let draft = app.patch.with_untracked(|p| !p.trim().is_empty())
            || app.preview.with_untracked(|p| p.is_some())
            || app.dialog.with_untracked(|d| d.is_some())
            || app.canvas_dialog.with_untracked(|d| d.is_some())
            || app.project_action.with_untracked(|d| d.is_some());
        if draft {
            self.confirm.set(true);
            focus_after_render("#window-close-cancel");
        } else {
            self.request(app, "close");
        }
    }
    fn cancel_close(self) {
        self.confirm.set(false);
        focus_after_render("#goosedesk-close-window");
    }
}

fn brand_strip(e: &web_sys::MouseEvent) -> bool {
    e.target()
        .and_then(|e| e.dyn_into::<web_sys::Element>().ok())
        .and_then(|e| e.closest(".caption-brand").ok().flatten())
        .is_some()
}

#[component]
pub(super) fn Titlebar(a: App) -> impl IntoView {
    let w = Chrome::new();
    w.refresh(false);
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        if w.available.get_untracked() {
            w.refresh(true);
        }
    });
    let brand_down = window_event_listener(leptos::ev::mousedown, move |e| {
        if !w.available.get_untracked() || e.button() != 0 || e.detail() >= 2 {
            return;
        }
        if brand_strip(&e) {
            w.request(a, "start_dragging");
        }
    });
    let brand_double = window_event_listener(leptos::ev::dblclick, move |e| {
        if w.available.get_untracked() && e.button() == 0 && brand_strip(&e) {
            e.prevent_default();
            w.request(a, "toggle_maximize");
        }
    });
    on_cleanup(move || {
        resize.remove();
        brand_down.remove();
        brand_double.remove();
    });
    view! {
        <header class="appbar" class:appbar-native=move||w.available.get() data-window-mode=move||if w.available.get(){"native"}else{"web"}>
            <button class="icon-button" title=move||a.sidebar_label() aria-label=move||a.sidebar_label()
                on:click=move|_|a.side.update(|v|*v=!*v)><Icon name="panel-left-close"/></button>
            <div class="appbar-drag" on:mousedown=move|e|{
                if w.available.get_untracked() && e.button()==0 && e.detail()<2 {
                    w.request(a,"start_dragging");
                }
            } on:dblclick=move|e|{
                if w.available.get_untracked() && e.button()==0 {
                    e.prevent_default();w.request(a,"toggle_maximize");
                }
            }>
                <span class="quiet appbar-name appbar-wordmark">"GooseDesk"</span>
            </div>
            <span class="appbar-status" role="status" aria-live="polite" aria-atomic="true">
                {move||a.notice.get().map(|key|view!{{(key!=W::ExportCancelled).then(||view!{<Icon name="check"/>})}<span>{a.s(key)}</span>})}
            </span>
            <crate::motion::Trigger a/>
            <crate::codex_desktop::CodexSettingsButton a/>
            <button class="icon-button" title=move||a.s(W::Undo) aria-label=move||a.s(W::Undo)
                aria-keyshortcuts="Control+Z Meta+Z"
                disabled=move||a.busy.get()||crate::undo_shortcut::history(a,true)!=Some(true)||a.preview.get().is_some() on:click=move|_|{a.undo();}><Icon name="undo-2"/></button>
            <button class="icon-button" title=move||a.s(W::Theme) aria-label=move||a.s(W::Theme)
                on:click=move|_|a.toggle_theme()>{move|| if a.dark.get() {view!{<Icon name="sun"/>}}else{view!{<Icon name="moon"/>}}}
            </button>
            <Show when=move||w.available.get()>
                <div class="window-controls" role="group" aria-label=move||a.s(W::WindowControls)>
                    <button class="window-button" type="button" title=move||a.s(W::WindowMinimize) aria-label=move||a.s(W::WindowMinimize)
                        disabled=move||w.busy.get() on:click=move|_|w.request(a,"minimize")>
                        <svg aria-hidden="true" viewBox="0 0 16 16" fill="none"><path d="M3 8h10"/></svg>
                    </button>
                    <button class="window-button" type="button"
                        title=move||a.s(if w.maximized.get(){W::WindowRestore}else{W::WindowMaximize})
                        aria-label=move||a.s(if w.maximized.get(){W::WindowRestore}else{W::WindowMaximize})
                        disabled=move||w.busy.get() on:click=move|_|w.request(a,"toggle_maximize")>
                        {move||if w.maximized.get(){
                            view!{<svg aria-hidden="true" viewBox="0 0 16 16" fill="none"><path d="M5.5 5V3.5h7v7H11"/><rect x="3.5" y="5.5" width="7" height="7"/></svg>}.into_any()
                        }else{
                            view!{<svg aria-hidden="true" viewBox="0 0 16 16" fill="none"><rect x="3.5" y="3.5" width="9" height="9"/></svg>}.into_any()
                        }}
                    </button>
                    <button class="window-button window-close" type="button" id="goosedesk-close-window"
                        title=move||a.s(W::WindowClose) aria-label=move||a.s(W::WindowClose)
                        disabled=move||w.busy.get()||a.busy.get() on:click=move|_|w.closing(a)>
                        <svg aria-hidden="true" viewBox="0 0 16 16" fill="none"><path d="m4 4 8 8m0-8-8 8"/></svg>
                    </button>
                </div>
            </Show>
        </header>
        <Show when=move||w.confirm.get()>
            <div class="modal-backdrop window-confirm">
                <section class="modal" role="dialog" aria-modal="true" aria-labelledby="window-close-heading"
                    on:keydown=move|e|{if e.key()=="Escape"{w.cancel_close();}else if e.key()=="Tab"{trap_tab(e);}}>
                    <div class="modal-top"><h2 id="window-close-heading">{move||a.s(W::WindowClose)}</h2></div>
                    <p>{move||a.s(W::WindowDraft)}</p>
                    <div class="modal-actions">
                        <button class="secondary" type="button" id="window-close-cancel" on:click=move|_|w.cancel_close()>{move||a.s(W::Cancel)}</button>
                        <button class="primary" type="button" on:click=move|_|{w.confirm.set(false);w.request(a,"close");}>{move||a.s(W::WindowCloseDiscard)}</button>
                    </div>
                </section>
            </div>
        </Show>
    }
}
