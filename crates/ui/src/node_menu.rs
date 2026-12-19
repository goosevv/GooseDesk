//! Shared context menu for map cards and list rows.
use crate::{App, Dialog, Icon, W, canvas::NodeAction, focus_after_render, status};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent};

pub(crate) const NODE_STATUSES: [&str; 4] = ["todo", "doing", "done", "frozen"];
const STATUS_TRIGGER: &str = "node-menu-status-trigger";

#[derive(Clone)]
struct Target {
    node: String,
    trigger: String,
    status: String,
    x: i32,
    y: i32,
    viewport_height: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct NodeMenuState {
    a: App,
    target: RwSignal<Option<Target>>,
    status_open: RwSignal<bool>,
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
            status_open: RwSignal::new(false),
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
        self.status_open.set(false);
        self.target.set(Some(Target {
            node,
            trigger,
            status: current,
            x: x.clamp(4, (width - 256).max(4)),
            y,
            viewport_height: height,
        }));
        // Start on the collapsed status control, but do not take focus back if the user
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
                if let Some(element) = document
                    .get_element_by_id(STATUS_TRIGGER)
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
        self.status_open.set(false);
        self.target.set(None);
        if restore_focus && let Some(t) = previous {
            focus_id_when(t.trigger, move || {
                self.target
                    .try_get_untracked()
                    .is_some_and(|target| target.is_none())
            });
        }
    }

    fn set_status_menu(self, open: bool) {
        let Some(target) = self.target.get_untracked() else {
            return;
        };
        if open && !self.editable() {
            return;
        }
        self.status_open.set(open);
        let id = if open {
            format!("node-menu-status-{}", target.status)
        } else {
            STATUS_TRIGGER.to_owned()
        };
        focus_id_when(id, move || {
            let moved = open
                && web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.active_element())
                    .is_some_and(|el| el.closest("#node-status-submenu").ok().flatten().is_some());
            !moved
                && self.status_open.try_get_untracked() == Some(open)
                && self
                    .target
                    .try_get_untracked()
                    .flatten()
                    .is_some_and(|active| active.trigger == target.trigger)
        });
    }

    fn menu_keyboard(self, event: KeyboardEvent, status_menu: bool) {
        let key = event.key();
        if status_menu {
            event.stop_propagation();
        }
        if key == "Escape" && self.status_open.get_untracked() || key == "ArrowLeft" && status_menu
        {
            event.prevent_default();
            self.set_status_menu(false);
            return;
        }
        if matches!(key.as_str(), "Escape" | "Tab") {
            event.prevent_default();
            self.close(true);
            return;
        }
        if key == "ArrowRight"
            && !status_menu
            && event
                .target()
                .and_then(|el| el.dyn_into::<Element>().ok())
                .is_some_and(|el| el.id() == STATUS_TRIGGER)
        {
            event.prevent_default();
            self.set_status_menu(true);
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
        let selector = if status_menu {
            ":scope > [role=menuitemradio]"
        } else {
            ":scope > [role=menuitem]"
        };
        let Ok(items) = el.query_selector_all(selector) else {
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

    fn duplicate(self) {
        let Some(target) = self.target.get_untracked() else {
            return;
        };
        self.close(true);
        if !self.editable() {
            return;
        }
        let a = self.a;
        let (p, t) = a.ids();
        let Some(mut next) = a.ws.get_untracked() else {
            return;
        };
        let Some(tree) = next.tree_mut(&p, &t) else {
            return;
        };
        let Some(index) = tree.nodes.iter().position(|node| node.id == target.node) else {
            return;
        };
        let id = loop {
            let fresh = crate::model::id();
            if !tree.nodes.iter().any(|node| node.id == fresh) {
                break fresh;
            }
        };
        let mut card = tree.nodes[index].clone();
        card.id = id.clone();
        card.comments.clear();
        card.linked_project_id = None;
        tree.nodes.insert(index + 1, card);
        let disposition = a.folded.with_untracked(|folded| {
            crate::canvas::duplicate_position(tree, folded, &target.node, &id)
        });
        let prefix = if a.list.get_untracked() {
            "list-node-"
        } else {
            "canvas-node-"
        };
        let focus = format!("{prefix}{id}");
        a.save_with_layout(next, Some((p, t, id)), Some(focus), disposition);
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
        if action == Command::CreateSubtask {
            a.open_dialog(Dialog::QuickChildFromCard);
            return;
        }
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
    CreateSubtask,
    Comment,
    Edit,
    Delete,
}

#[component]
pub(crate) fn NodeMenu(state: NodeMenuState) -> impl IntoView {
    let a = state.a;
    // The map's fixed overlay owns ordinary outside clicks. This scoped listener
    // also handles clicks in UI chrome painted above the map's stacking context.
    let outside =
        leptos::leptos_dom::helpers::window_event_listener(leptos::ev::pointerdown, move |event| {
            if !state
                .target
                .try_get_untracked()
                .is_some_and(|target| target.is_some())
            {
                return;
            }
            let Some(hit) = event.target().and_then(|el| el.dyn_into::<Element>().ok()) else {
                return;
            };
            if hit.closest(".canvas-menu-layer").ok().flatten().is_none() {
                let clicked_control = hit
                    .closest("button,a,input,select,textarea,[tabindex]")
                    .ok()
                    .flatten()
                    .is_some();
                state.close(!clicked_control);
            }
        });
    on_cleanup(move || outside.remove());
    view! {
        {move||state.target.get().map(|target|{
            let current_status=StoredValue::new(target.status.clone());
            view! {
            <div class="canvas-menu-layer" on:pointerdown=move|_|state.close(true)
                 on:contextmenu=move|e|e.prevent_default()>
                <div class="canvas-menu node-context-menu" role="menu" aria-label=move||a.s(W::CanvasActions)
                    style=move||{
                        let space=if state.status_open.get(){490}else{340};
                        format!("left:{}px;--node-menu-top:{}px",target.x,target.y.clamp(4,(target.viewport_height-space).max(4)))
                    }
                    on:pointerdown=move|e|e.stop_propagation() on:keydown=move|e|state.menu_keyboard(e,false)>
                    <button type="button" id=STATUS_TRIGGER role="menuitem" tabindex="-1" class="node-status-trigger"
                        aria-haspopup="menu" aria-controls="node-status-submenu"
                        aria-expanded=move||state.status_open.get().to_string()
                        on:click=move|_|state.set_status_menu(!state.status_open.get_untracked())>
                        <span class="node-status-label">{move||a.s(W::Status)}</span>
                        <span data-status=current_status.get_value()>{move||current_status.with_value(|v|status(a.lang.get(),v))}</span>
                        <Icon name="chevron-right"/>
                    </button>
                    <div class="node-status-popup" role="menu" id="node-status-submenu" aria-label=move||a.s(W::CanvasStatusChoices)
                        hidden=move||!state.status_open.get() on:keydown=move|e|state.menu_keyboard(e,true)>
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
                    <button type="button" role="menuitem" tabindex="-1" id="node-menu-create-subtask" aria-haspopup="dialog"
                        on:click=move|_|state.activate(Command::CreateSubtask)><Icon name="plus"/>{move||a.s(W::CanvasCreateSubtask)}</button>
                    <button type="button" role="menuitem" tabindex="-1" id="node-menu-branch-list" aria-haspopup="dialog"
                        on:click={let node=target.node.clone();let trigger=target.trigger.clone();move|_| {state.close(false);crate::branch_recipe::open(a,node.clone(),trigger.clone());}}><Icon name="list-tree"/>{move||crate::branch_recipe::label(a.lang.get())}</button>
                    <button type="button" role="menuitem" tabindex="-1" id="node-menu-duplicate"
                        on:click=move|_|state.duplicate()><Icon name="copy"/>{move||a.s(W::CanvasDuplicate)}</button>
                    <crate::branch_templates::SaveMenu a node_id=target.node.clone() close_menu=Callback::new(move |()|state.close(false))/>
                    <crate::card_relations::MenuItem a node_id=target.node.clone() close_menu=Callback::new(move |()|state.close(false))/>
                    <crate::codex_desktop::HandoffNodeMenu a=a node_id=target.node.clone() close_menu=Callback::new(move |()|state.close(true))/>
                    <button type="button" role="menuitem" tabindex="-1" class="is-danger" id="canvas-menu-2"
                        on:click=move|_|state.activate(Command::Delete)><Icon name="minus"/>{move||a.s(W::CanvasDelete)}</button>
                </div>
            </div>
            }
        })}
    }
}
