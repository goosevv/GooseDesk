//! The canvas surface owns this one-action menu; interactive nodes keep NodeMenu.
use crate::{App, Dialog, Icon, W, node_menu::focus_id_when};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent, MouseEvent};

pub(crate) const SURFACE_ID: &str = "map-background";
const ACTION_ID: &str = "map-menu-create-node";

#[derive(Clone, Copy)]
pub(crate) struct BlankMenu {
    a: App,
    position: RwSignal<Option<(i32, i32)>>,
}

impl BlankMenu {
    pub(crate) fn new(a: App) -> Self {
        Self {
            a,
            position: RwSignal::new(None),
        }
    }

    pub(crate) fn enabled(self) -> bool {
        !self.a.busy.get() && self.a.preview.with(Option::is_none)
    }

    fn editable(self) -> bool {
        !self.a.busy.get_untracked()
            && self.a.preview.with_untracked(Option::is_none)
            && self.a.dialog.with_untracked(Option::is_none)
    }

    pub(crate) fn open_now(self) -> bool {
        self.position.with(Option::is_some)
    }

    fn open(self, x: i32, y: i32) {
        if !self.editable() {
            return;
        }
        let (w, h) = web_sys::window().map_or((1200, 800), |window| {
            let n = |v: Result<wasm_bindgen::JsValue, _>, fallback| {
                v.ok()
                    .and_then(|p| p.as_f64())
                    .map_or(fallback, |x| x as i32)
            };
            (n(window.inner_width(), 1200), n(window.inner_height(), 800))
        });
        let point = (x.clamp(4, (w - 256).max(4)), y.clamp(4, (h - 60).max(4)));
        self.position.set(Some(point));
        focus_id_when(ACTION_ID.to_owned(), move || {
            self.position.try_get_untracked() == Some(Some(point))
        });
    }

    pub(crate) fn pointer(self, event: MouseEvent) {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        // Card, fold, comment and empty-view buttons aren't the background.
        if event.default_prevented()
            || target
                .closest("button,a,input,select,textarea,[role=menu]")
                .ok()
                .flatten()
                .is_some()
        {
            return;
        }
        event.prevent_default();
        self.open(event.client_x(), event.client_y());
    }

    pub(crate) fn keyboard(self, event: KeyboardEvent) {
        let Some(grid) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        if grid.id() != SURFACE_ID {
            return;
        }
        let key = event.key();
        if matches!(key.as_str(), "Escape" | "Tab") && self.position.with_untracked(Option::is_some)
        {
            event.prevent_default();
            self.close(true);
        } else if key == "ContextMenu" || (key == "F10" && event.shift_key()) {
            event.prevent_default();
            let rect = grid.get_bounding_client_rect();
            self.open(rect.left() as i32 + 12, rect.top() as i32 + 12);
        }
    }

    fn close(self, focus: bool) {
        let open = self.position.with_untracked(Option::is_some);
        self.position.set(None);
        if focus && open {
            focus_id_when(SURFACE_ID.to_owned(), move || {
                self.position.try_get_untracked() == Some(None)
            });
        }
    }

    fn create(self) {
        self.close(false);
        if self.editable() {
            self.a.open_dialog(Dialog::MapNode);
        }
    }
}

#[component]
pub(crate) fn BlankMapMenu(state: BlankMenu) -> impl IntoView {
    let a = state.a;
    view! {
        {move||state.position.get().map(|(x,y)|view! {
            <div class="canvas-menu-layer" on:pointerdown=move|_|state.close(true)
                on:contextmenu=move|e|{e.prevent_default();state.close(true);}>
                <div class="canvas-menu" role="menu" aria-label=move||a.s(W::MapActions)
                    style=format!("left:{x}px;--node-menu-top:{y}px")
                    on:pointerdown=move|e|e.stop_propagation()
                    on:keydown=move|e|{
                        if matches!(e.key().as_str(),"Escape"|"Tab"){
                            e.prevent_default();state.close(true);
                        }
                        else if matches!(e.key().as_str(),"ArrowDown"|"ArrowUp"|"Home"|"End"){
                            // The single item is already active.
                            e.prevent_default();
                        }
                    }>
                    <button id=ACTION_ID type="button" role="menuitem" tabindex="-1" aria-haspopup="dialog"
                        on:click=move|_|state.create()><Icon name="plus"/>{move||a.s(W::CreateMapNode)}</button>
                </div>
            </div>
        })}
    }
}

/// An empty tree has no graph to pan, but its visible map remains a surface.
#[component]
pub(crate) fn EmptyMap(a: App) -> impl IntoView {
    let menu = BlankMenu::new(a);
    view! {
        <section class="empty mini" id=SURFACE_ID tabindex="0" aria-label=move||a.s(W::Map)
            aria-haspopup=move||menu.enabled().then_some("menu")
            aria-expanded=move||menu.enabled().then(||menu.open_now().to_string())
            on:contextmenu=move|e|menu.pointer(e) on:keydown=move|e|menu.keyboard(e)>
            <Icon name="git-branch"/><p>{move||a.s(W::EmptyTree)}</p>
            <button class="primary" disabled=move||!menu.enabled()
                on:click=move|_|a.open_dialog(Dialog::Node)><Icon name="plus"/>{move||a.s(W::NewNode)}</button>
            <BlankMapMenu state=menu/>
        </section>
    }
}
