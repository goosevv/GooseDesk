//! A deliberate connection gesture. Unlike moving a card on the canvas, this writes one
//! parent ID through the normal revision-fenced workspace save/undo path.
use super::{Point, curve, edge_speed, frame, subtree};
use crate::{App, Dialog, Icon, W, focus_after_render};
use leptos::prelude::*;
use std::{collections::HashSet, sync::Arc};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, KeyboardEvent, MouseEvent, PointerEvent};

#[derive(Clone)]
struct LinkDrag {
    pointer: i32,
    sequence: u32,
    source: String,
    scope: (String, String),
    revision: u64,
    blocked: Arc<HashSet<String>>,
    down: Point,
    latest: Point,
    origin: Point,
    moved: bool,
}

#[derive(Clone, PartialEq)]
struct LinkTarget {
    id: String,
    end: Point,
    valid: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ParentLink {
    a: App,
    grid: NodeRef<leptos::html::Div>,
    world: NodeRef<leptos::html::Div>,
    drag: RwSignal<Option<LinkDrag>>,
    hover: Memo<Option<LinkTarget>>,
    suppress_click: RwSignal<bool>,
    sequence: RwSignal<u32>,
}

impl ParentLink {
    pub(super) fn new(
        a: App,
        grid: NodeRef<leptos::html::Div>,
        world: NodeRef<leptos::html::Div>,
    ) -> Self {
        let drag = RwSignal::<Option<LinkDrag>>::new(None);
        let target = RwSignal::<Option<LinkTarget>>::new(None);
        let hover = Memo::new(move |_| target.get());
        let link = Self {
            a,
            grid,
            world,
            drag,
            hover,
            suppress_click: RwSignal::new(false),
            sequence: RwSignal::new(0),
        };
        // Keep DOM hit tests out of the DOM update closure for individual cards.
        Effect::new(move || {
            let next = drag.with(|value| {
                value
                    .as_ref()
                    .filter(|d| d.moved)
                    .and_then(|d| link.target_at(d, d.latest))
            });
            target.set(next);
        });
        link
    }

    pub(super) fn active(self) -> bool {
        self.drag.with_untracked(Option::is_some)
    }

    fn editable(self) -> bool {
        !self.a.busy.get_untracked()
            && self.a.preview.with_untracked(Option::is_none)
            && self.a.dialog.with_untracked(Option::is_none)
            && !self.a.list.get_untracked()
    }

    fn start(self, e: PointerEvent, id: &str) {
        if e.button() != 0 || !e.is_primary() || self.active() || !self.editable() {
            return;
        }
        self.suppress_click.set(false);
        let Some(handle) = e
            .current_target()
            .and_then(|el| el.dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        let scope = self.a.ids();
        let Some((revision, blocked)) = self.a.ws.with_untracked(|w| {
            let workspace = w.as_ref()?;
            let tree = workspace.tree(&scope.0, &scope.1)?;
            let source = tree.nodes.iter().find(|n| n.id == id)?;
            let mut blocked = subtree(tree, id);
            // A drop on your current parent is a no-op, not an undo entry.
            blocked.extend(source.parent_id.iter().cloned());
            Some((workspace.revision, blocked))
        }) else {
            return;
        };
        let h = handle.get_bounding_client_rect();
        let Some(origin) =
            self.world_point((h.left() + h.width() / 2.0, h.top() + h.height() / 2.0))
        else {
            return;
        };
        if handle.set_pointer_capture(e.pointer_id()).is_err() {
            return;
        }
        let _ = handle.focus(); // Keep Escape available during the gesture, including touch.
        let down = pointer(&e);
        let sequence = self.sequence.get_untracked().wrapping_add(1);
        self.sequence.set(sequence);
        self.drag.set(Some(LinkDrag {
            sequence,
            pointer: e.pointer_id(),
            source: id.to_owned(),
            scope,
            revision,
            blocked: Arc::new(blocked),
            down,
            latest: down,
            origin,
            moved: false,
        }));
    }

    fn moving(self, e: PointerEvent) {
        let Some(mut drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == e.pointer_id())
        else {
            return;
        };
        if !self.editable() {
            self.cancel();
            return;
        }
        let p = pointer(&e);
        if !drag.moved && !past_slop(drag.down, p) {
            return;
        }
        let first = !drag.moved;
        drag.moved = true;
        drag.latest = p;
        let sequence = drag.sequence;
        self.drag.set(Some(drag));
        if first {
            self.auto_scroll(sequence);
        }
    }

    fn auto_scroll(self, sequence: u32) {
        frame(move || {
            let Some(Some(drag)) = self.drag.try_get_untracked() else {
                return;
            };
            if drag.sequence != sequence {
                return;
            }
            let Some(grid) = self.grid.get_untracked().filter(|g| g.is_connected()) else {
                return;
            };
            if !self.editable() {
                self.cancel();
                return;
            }
            if let Some((x, y)) = self.visible_pointer(drag.latest) {
                let rect = grid.get_bounding_client_rect();
                let dx = edge_speed(x as i32, rect.left() as i32, rect.right() as i32);
                let dy = edge_speed(y as i32, rect.top() as i32, rect.bottom() as i32);
                if dx != 0 || dy != 0 {
                    grid.set_scroll_left(grid.scroll_left() + dx);
                    grid.set_scroll_top(grid.scroll_top() + dy);
                    // Pointer may not have moved, but its world coordinate and drop target did.
                    self.drag.set(Some(drag));
                }
            }
            self.auto_scroll(sequence);
        });
    }

    fn keyboard(self, e: KeyboardEvent) {
        if self.active() && e.key() == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            self.cancel();
        }
    }

    fn cancel(self) {
        self.drag.set(None);
        self.suppress_click.set(true);
    }

    fn finish(self, e: PointerEvent, commit: bool) {
        let Some(drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == e.pointer_id())
        else {
            return;
        };
        self.drag.set(None);
        let p = pointer(&e);
        if !commit || !self.editable() {
            self.suppress_click.set(true);
            return;
        }
        if !drag.moved && !past_slop(drag.down, p) {
            return; // Native button activation opens the parent picker.
        }
        self.suppress_click.set(true);
        if let Some(target) = self.target_at(&drag, p).filter(|target| target.valid) {
            self.save(drag, target.id);
        }
    }

    fn click(self, e: MouseEvent, node: String) {
        if self.suppress_click.get_untracked() && e.detail() != 0 {
            e.prevent_default();
            return;
        }
        if self.editable() {
            // Enter, Space and a simple tap/click can use the ordinary edit form rather than
            // requiring a fine pointer or dragging gesture.
            self.a.choose_node(node);
            self.a.open_dialog(Dialog::EditNode);
            focus_after_render(".modal select[name=parent]");
        }
    }

    fn save(self, drag: LinkDrag, target: String) {
        if self.a.ids() != drag.scope {
            return;
        }
        let Some(mut workspace) = self
            .a
            .ws
            .get_untracked()
            .filter(|w| w.revision == drag.revision)
        else {
            return;
        };
        let (p, t) = drag.scope;
        let Some(tree) = workspace.tree_mut(&p, &t) else {
            return;
        };
        // Check the complete tree, not just the displayed (potentially folded) projection.
        if !tree.nodes.iter().any(|n| n.id == target) || !tree.can_parent(&drag.source, &target) {
            return;
        }
        let Some(moved) = tree.nodes.iter_mut().find(|n| n.id == drag.source) else {
            return;
        };
        if moved.parent_id.as_deref() == Some(target.as_str()) {
            return;
        }
        moved.parent_id = Some(target.clone());
        tree.remove_link_covered_by_parent(&target, &drag.source);
        let focus = if self.a.folded.with_untracked(|ids| ids.contains(&target)) {
            target
        } else {
            drag.source.clone()
        };
        self.a.save_with_focus(
            workspace,
            Some((p, t, drag.source)),
            Some(format!("canvas-node-{focus}")),
        );
    }

    fn visible_pointer(self, p: Point) -> Option<(f64, f64)> {
        let rect = self.grid.get_untracked()?.get_bounding_client_rect();
        let (x, y) = (f64::from(p.0), f64::from(p.1));
        (x >= rect.left() && x < rect.right() && y >= rect.top() && y < rect.bottom())
            .then_some((x, y))
    }

    fn target_at(self, drag: &LinkDrag, p: Point) -> Option<LinkTarget> {
        let (x, y) = self.visible_pointer(p)?;
        let world = self.world.get_untracked()?;
        let doc = world.owner_document()?;
        // Pointer capture routes the events to the handle, so event.target is never the drop
        // target. Hit-test visible viewport coordinates, then require a card in this graph.
        let hit = doc.element_from_point(x as f32, y as f32)?;
        let hit = hit
            .closest("button.node[data-canvas-id],button[data-parent-source]")
            .ok()??;
        let card = if let Some(id) = hit.get_attribute("data-parent-source") {
            doc.get_element_by_id(&format!("canvas-node-{id}"))?
        } else {
            hit
        };
        if !world.contains(Some(&card)) {
            return None;
        }
        let id = card.get_attribute("data-canvas-id")?;
        let rect = card.get_bounding_client_rect();
        let end = self.world_point((rect.right(), rect.top() + rect.height() / 2.0))?;
        Some(LinkTarget {
            valid: !drag.blocked.contains(&id),
            id,
            end,
        })
    }

    fn world_point(self, (x, y): (f64, f64)) -> Option<Point> {
        let world = self.world.get_untracked()?;
        let rect = world.get_bounding_client_rect();
        let scale = rect.width() / f64::from(world.offset_width().max(1));
        (scale.is_finite() && scale > 0.0).then(|| {
            (
                ((x - rect.left()) / scale).round() as i32,
                ((y - rect.top()) / scale).round() as i32,
            )
        })
    }

    pub(super) fn highlights(self, node: &str, valid: bool) -> bool {
        self.hover
            .with(|t| t.as_ref().is_some_and(|t| t.id == node && t.valid == valid))
    }

    pub(super) fn preview(self) -> impl IntoView {
        move || {
            self.drag.with(|drag| {
                let d = drag.as_ref().filter(|d| d.moved)?;
                let target = self.hover.get();
                let end = target
                    .as_ref()
                    .filter(|t| t.valid)
                    .map(|t| Some(t.end))
                    .unwrap_or_else(|| self.world_point(self.visible_pointer(d.latest)?))?;
                let active = target.is_some_and(|t| t.valid);
                Some(view! {<path class="parent-link-preview" class:valid=active d=curve(end,d.origin)/>})
            })
        }
    }
}

fn pointer(e: &PointerEvent) -> Point {
    (e.client_x(), e.client_y())
}

fn past_slop(a: Point, b: Point) -> bool {
    a.0.abs_diff(b.0) >= 4 || a.1.abs_diff(b.1) >= 4
}

#[component]
pub(super) fn Handle(
    link: ParentLink,
    node: StoredValue<String>,
    title: String,
    placement: impl Fn() -> String + Send + Sync + 'static,
) -> impl IntoView {
    let a = link.a;
    let name = move || format!("{}: {title}", a.s(W::LinkParent));
    view! {
        <button type="button" class="canvas-reparent-handle" data-parent-source=node.get_value() style=placement
            title=move||a.s(W::LinkHelp) aria-label=name aria-description=move||a.s(W::LinkHelp)
            aria-haspopup="dialog" disabled=move||a.busy.get()||a.preview.get().is_some()
            on:pointerdown=move|e|node.with_value(|id|link.start(e,id))
            on:pointermove=move|e|link.moving(e)
            on:pointerup=move|e|link.finish(e,true)
            on:pointercancel=move|e|link.finish(e,false)
            on:lostpointercapture=move|e|link.finish(e,false)
            on:keydown=move|e|link.keyboard(e)
            on:click=move|e|link.click(e,node.get_value())>
            <Icon name="git-branch"/>
        </button>
    }
}
