//! Shared context menu for map cards and list rows.
use crate::{App, Dialog, Icon, W, canvas::NodeAction, focus_after_render, status};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent};

pub(crate) const NODE_STATUSES: [&str; 4] = ["todo", "doing", "done", "frozen"];
const MENU_ITEMS: &str = "[role=menuitem],[role=menuitemradio]";

#[derive(Clone)]
struct Target {
    node: String,
    trigger: String,
    status: String,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct NodeMenuState {
    a: App,
    target: RwSignal<Option<Target>>,
}

pub(crate) fn focus_id(id: String) {
    focus_id_when(id, || true);
}

pub(crate) fn focus_id_when(id: String, ready: impl FnOnce() -> bool + 'static) {
    if let Some(window) = web_sys::window() {
        let call = Closure::once_into_js(move || {
            if !ready() {
                return;
            }
            if let Some(el) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id(&id))
                .and_then(|el| el.dyn_into::<HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        });
        let _ = window.request_animation_frame(call.unchecked_ref());
    }
}

impl NodeMenuState {
    pub(crate) fn new(a: App) -> Self {
        Self {
            a,
            target: RwSignal::new(None),
        }
    }

    pub(crate) fn enabled(self) -> bool {
        !self.a.busy.get() && self.a.preview.with(|p| p.is_none())
    }

    fn editable(self) -> bool {
        !self.a.busy.get_untracked() && self.a.preview.with_untracked(|p| p.is_none())
    }

    pub(crate) fn is_open(self, node: &str) -> bool {
        self.target
            .with(|m| m.as_ref().is_some_and(|t| t.node == node))
    }

    pub(crate) fn pointer(self, node: String, event: MouseEvent) {
        event.prevent_default();
        if let Some(el) = event
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        {
            self.open(node, el.id(), event.client_x(), event.client_y());
        }
    }

    pub(crate) fn keyboard(self, node: String, event: KeyboardEvent) {
        let key = event.key();
        if matches!(key.as_str(), "Escape" | "Tab") {
            // The trigger still owns focus if this key arrives before the menu's first frame.
            if self
                .target
                .with_untracked(|target| target.as_ref().is_some_and(|t| t.node == node))
            {
                event.prevent_default();
                self.close(true);
            }
            return;
        }
        if key != "ContextMenu" && !(event.shift_key() && key == "F10") {
            return;
        }
        event.prevent_default();
        if let Some(el) = event
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        {
            let rect = el.get_bounding_client_rect();
            self.open(node, el.id(), rect.left() as i32, rect.bottom() as i32);
        }
    }

    fn open(self, node: String, trigger: String, x: i32, y: i32) {
        if !self.editable() {
            return;
        }
        let (p, t) = self.a.ids();
        let Some(current) = self.a.ws.with_untracked(|ws| {
            ws.as_ref()?
                .tree(&p, &t)?
                .nodes
                .iter()
                .find(|n| n.id == node)
                .map(|n| n.status.clone())
        }) else {
            return;
        };
        let (width, height) = web_sys::window().map_or((1200, 800), |w| {
            let size = |value: Result<wasm_bindgen::JsValue, _>, default| {
                value
                    .ok()
                    .and_then(|v| v.as_f64())
                    .map_or(default, |n| n as i32)
            };
            (size(w.inner_width(), 1200), size(w.inner_height(), 800))
        });
        let initial_trigger = trigger.clone();
        self.target.set(Some(Target {
            node,
            trigger,
            status: current.clone(),
            x: x.clamp(4, (width - 256).max(4)),
            y: y.clamp(4, (height - 400).max(4)),
        }));
        // Start on the checked status, but do not take focus back if the user
        // already moved into the menu before its first animation frame.
        if let Some(window) = web_sys::window() {
            let call = Closure::once_into_js(move || {
                if !self
                    .target
                    .try_get_untracked()
                    .flatten()
                    .is_some_and(|active| active.trigger == initial_trigger)
                {
                    return;
                }
                let Some(document) = web_sys::window().and_then(|w| w.document()) else {
                    return;
                };
                if document
                    .active_element()
                    .is_some_and(|element| element.closest(".canvas-menu").ok().flatten().is_some())
                {
                    return;
                }
                let id = format!("node-menu-status-{current}");
                if let Some(element) = document
                    .get_element_by_id(&id)
                    .and_then(|element| element.dyn_into::<HtmlElement>().ok())
                {
                    let _ = element.focus();
                }
            });
            let _ = window.request_animation_frame(call.unchecked_ref());
        }
    }

    fn close(self, restore_focus: bool) {
        let previous = self.target.get_untracked();
        self.target.set(None);
        if restore_focus && let Some(t) = previous {
            focus_id_when(t.trigger, move || {
                self.target
                    .try_get_untracked()
                    .is_some_and(|target| target.is_none())
            });
        }
    }

    fn menu_keyboard(self, event: KeyboardEvent) {
        let key = event.key();
        if matches!(key.as_str(), "Escape" | "Tab") {
            event.prevent_default();
            self.close(true);
            return;
        }
        if !matches!(key.as_str(), "ArrowDown" | "ArrowUp" | "Home" | "End") {
            return;
        }
        let Some(el) = event
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        else {
            return;
        };
        let Ok(items) = el.query_selector_all(MENU_ITEMS) else {
            return;
        };
        let count = items.length();
        if count == 0 {
            return;
        }
        let current_id = event
            .target()
            .and_then(|el| el.dyn_into::<Element>().ok())
            .map(|el| el.id());
        let index = (0..count)
            .find(|&i| {
                items
                    .item(i)
                    .and_then(|n| n.dyn_into::<Element>().ok())
                    .is_some_and(|e| current_id.as_deref() == Some(&e.id()))
            })
            .unwrap_or(0);
        let next = match key.as_str() {
            "ArrowDown" => (index + 1) % count,
            "ArrowUp" => (index + count - 1) % count,
            "End" => count - 1,
            _ => 0,
        };
        event.prevent_default();
        if let Some(button) = items
            .item(next)
            .and_then(|n| n.dyn_into::<HtmlElement>().ok())
        {
            let _ = button.focus();
        }
    }

    fn change_status(self, code: &'static str) {
        let Some(target) = self.target.get_untracked() else {
            return;
        };
        self.close(true);
        if !self.editable() || !NODE_STATUSES.contains(&code) {
            return;
        }
        let a = self.a;
        let (p, t) = a.ids();
        let Some(mut next) = a.ws.get_untracked() else {
            return;
        };
        let Some(node) = next
            .tree_mut(&p, &t)
            .and_then(|tree| tree.nodes.iter_mut().find(|n| n.id == target.node))
        else {
            return;
        };
        if node.status == code {
            return;
        }
        node.status = code.into();
        a.save_with_focus(next, Some((p, t, target.node)), Some(target.trigger));
    }

    fn activate(self, action: Command) {
        let Some(target) = self.target.get_untracked() else {
            return;
        };
        self.close(false);
        if !self.editable() {
            return;
        }
        let a = self.a;
        let node = target.node;
        a.choose_node(node.clone());
        if action == Command::Edit {
            a.open_dialog(Dialog::EditNode);
            focus_after_render(".modal textarea[name=notes]");
            return;
        }
        let (p, t) = a.ids();
        let Some(title) = a.ws.with_untracked(|ws| {
            ws.as_ref()?
                .tree(&p, &t)?
                .nodes
                .iter()
                .find(|n| n.id == node)
                .map(|n| n.title.clone())
        }) else {
            return;
        };
        let commenting = action == Command::Comment;
        a.canvas_dialog.set(Some(if commenting {
            NodeAction::Comment { node, title }
        } else {
            NodeAction::Delete { node, title }
        }));
        focus_after_render(if commenting {
            ".canvas-dialog textarea"
        } else {
            ".canvas-dialog button.canvas-cancel"
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Comment,
    Edit,
    Delete,
}

#[component]
pub(crate) fn NodeMenu(state: NodeMenuState) -> impl IntoView {
    let a = state.a;
    view! {
        {move||state.target.get().map(|target|view! {
            <div class="canvas-menu-layer" on:pointerdown=move|_|state.close(true)>
                <div class="canvas-menu" role="menu" aria-label=move||a.s(W::CanvasActions)
                    style=format!("left:{}px;--node-menu-top:{}px",target.x,target.y)
                    on:pointerdown=move|e|e.stop_propagation() on:keydown=move|e|state.menu_keyboard(e)>
                    <div class="node-status-options" role="group" aria-label=move||a.s(W::Status)>
                        <div class="node-status-options-heading" aria-hidden="true">{move||a.s(W::Status)}</div>
                        {NODE_STATUSES.into_iter().map(|code|{
                            let current = code == target.status;
                            view! { <button type="button" role="menuitemradio" tabindex="-1"
                                class="node-status-option" aria-checked=current.to_string()
                                id=format!("node-menu-status-{code}") on:click=move|_|state.change_status(code)>
                                <span data-status=code>{move||status(a.lang.get(),code)}</span>
                                {current.then(||view!{<Icon name="check"/>})}
                            </button> }
                        }).collect_view()}
                    </div>
                    <button type="button" role="menuitem" tabindex="-1" id="canvas-menu-0"
                        on:click=move|_|state.activate(Command::Comment)><Icon name="plus"/>{move||a.s(W::CanvasComment)}</button>
                    <button type="button" role="menuitem" tabindex="-1" id="canvas-menu-1"
                        on:click=move|_|state.activate(Command::Edit)><Icon name="pencil"/>{move||a.s(W::CanvasNotes)}</button>
                    <crate::codex_desktop::HandoffNodeMenu a=a node_id=target.node.clone() close_menu=Callback::new(move |()|state.close(true))/>
                    <button type="button" role="menuitem" tabindex="-1" class="is-danger" id="canvas-menu-2"
                        on:click=move|_|state.activate(Command::Delete)><Icon name="minus"/>{move||a.s(W::CanvasDelete)}</button>
                </div>
            </div>
        })}
    }
}
