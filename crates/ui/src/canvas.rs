//! Canvas geometry and gestures. Card body movement never changes logical parent links.
mod placement;
mod reparent;

use crate::{
    App, Icon, W,
    blank_map_menu::{BlankMapMenu, BlankMenu, SURFACE_ID},
    focus_after_render,
    model::{self, NodeComment, Tree},
    node_menu::{NodeMenu, NodeMenuState},
    put_setting, setting, status, trap_tab,
};
use leptos::prelude::*;
use placement::{Card, Placement};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent, WheelEvent};

fn zoom_scale(width: i32, a: App) -> f64 {
    let zoom = a.zoom.get();
    if zoom == 0 {
        // use the workspace's actual width rather than the full window width
        let shown = web_sys::window()
            .map(|w| {
                w.document()
                    .and_then(|d| d.query_selector(".map-grid").ok().flatten())
                    .map(|e| e.client_width())
                    .filter(|&n| n > 0)
                    .unwrap_or_else(|| {
                        let viewport = w
                            .inner_width()
                            .ok()
                            .and_then(|v| v.as_f64())
                            .unwrap_or(1200.0) as i32;
                        let rail = if viewport <= 650 || a.side.get_untracked() {
                            0
                        } else if viewport <= 1060 {
                            198
                        } else {
                            246
                        };
                        let drawer = if viewport > 1060 && a.ai.get_untracked() {
                            355
                        } else {
                            0
                        };
                        viewport - rail - drawer
                    })
            })
            .unwrap_or(960);
        ((shown - 48) as f64 / f64::from(width)).clamp(0.35, 1.0)
    } else {
        f64::from(zoom) / 100.0
    }
}
type Point = (i32, i32);
const MIN_ZOOM: i32 = 35;
const MAX_ZOOM: i32 = 180;
const MAX_OFFSET: i32 = 32_000;
// Leave real scroll space above/below and to the left of Atlas. It is not part of Fit.
const GUTTER: i32 = MAX_OFFSET + 1200;
const COMMENT_LIMIT: usize = 2_000;

#[derive(Clone)]
pub(crate) enum NodeAction {
    Comment { node: String, title: String },
    Delete { node: String, title: String },
}
impl NodeAction {
    fn node(&self) -> &str {
        match self {
            Self::Comment { node, .. } | Self::Delete { node, .. } => node,
        }
    }
}
#[derive(Clone)]
struct Drag {
    id: String,
    pointer: i32,
    down: Point,
    latest: Point,
    scroll: Point,
    origin: Point,
    base: Point,
    placement: Option<Arc<Placement>>,
    scale: f64,
    changed: bool,
}
#[derive(Clone, Copy)]
struct Pan {
    pointer: i32,
    down: Point,
    scroll: Point,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[derive(Clone, Copy)]
struct CanvasInput {
    a: App,
    drag: RwSignal<Option<Drag>>,
    pan: RwSignal<Option<Pan>>,
    link: reparent::ParentLink,
    suppress_click: RwSignal<bool>,
    offsets: RwSignal<HashMap<String, Point>>,
    grid: NodeRef<leptos::html::Div>,
    world: NodeRef<leptos::html::Div>,
    anchor: RwSignal<u32>,
    keyed_tree: StoredValue<String>,
    ready: RwSignal<bool>,
}

thread_local! {
    static CAMERA: RefCell<HashMap<String,(f64,f64)>> = RefCell::new(HashMap::new());
}

pub(crate) fn reset_transfer_camera() {
    CAMERA.with_borrow_mut(HashMap::clear);
}

fn frame(run: impl FnOnce() + 'static) {
    if let Some(w) = web_sys::window() {
        let call = Closure::once_into_js(run);
        let _ = w.request_animation_frame(call.unchecked_ref());
    }
}
fn focus_id(id: String) {
    frame(move || {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(&id))
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = el.focus();
        }
    });
}
pub(crate) fn offset_key(tree: &str, node: &str) -> String {
    format!("goosedesk.canvas.{}:{tree}:{node}", tree.len())
}
pub(crate) fn read_offset(tree: &str, node: &str) -> Option<Point> {
    let raw = setting(&offset_key(tree, node))?;
    let (x, y) = raw.split_once(',')?;
    let point: Point = (x.parse().ok()?, y.parse().ok()?);
    (point.0.unsigned_abs() <= MAX_OFFSET as u32 && point.1.unsigned_abs() <= MAX_OFFSET as u32)
        .then_some(point)
}
fn placed(base: Point, offset: Point) -> Point {
    (base.0 + offset.0, base.1 + offset.1)
}
fn movement(drag: &Drag, pointer: Point, scroll: Point) -> Point {
    let dx = pointer.0 - drag.down.0 + scroll.0 - drag.scroll.0;
    let dy = pointer.1 - drag.down.1 + scroll.1 - drag.scroll.1;
    (
        (drag.origin.0 + (dx as f64 / drag.scale).round() as i32).clamp(-MAX_OFFSET, MAX_OFFSET),
        (drag.origin.1 + (dy as f64 / drag.scale).round() as i32).clamp(-MAX_OFFSET, MAX_OFFSET),
    )
}
fn edge_speed(now: i32, start: i32, end: i32) -> i32 {
    const BAND: i32 = 60;
    if now < start + BAND {
        -((start + BAND - now).min(BAND) * 22 / BAND)
    } else if now > end - BAND {
        (now - (end - BAND)).min(BAND) * 22 / BAND
    } else {
        0
    }
}
fn scale_origin(s: f64) -> i32 {
    (f64::from(GUTTER) * s).round() as i32
}
fn anchored_scroll(
    scroll: f64,
    graph_origin: f64,
    world_anchor: f64,
    scale: f64,
    pointer: f64,
) -> i32 {
    (scroll + graph_origin + world_anchor * scale - pointer).round() as i32
}
impl CanvasInput {
    fn editable(self) -> bool {
        !self.a.busy.get_untracked() && self.a.preview.get_untracked().is_none()
    }
    fn offset(self, id: &str) -> Point {
        self.offsets
            .with(|all| all.get(id).copied().unwrap_or_default())
    }
    fn point(self, id: &str, base: Point) -> Point {
        placed(base, self.offset(id))
    }
    fn start(self, e: PointerEvent, id: &str, base: Point, width: i32) {
        if e.button() != 0 || !e.is_primary() {
            return;
        }
        self.suppress_click.set(false);
        if !self.editable()
            || self.drag.get_untracked().is_some()
            || self.pan.get_untracked().is_some()
            || self.link.active()
        {
            return;
        }
        let Some(el) = e
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        else {
            return;
        };
        if el.set_pointer_capture(e.pointer_id()).is_err() {
            return;
        }
        let point = (e.client_x(), e.client_y());
        self.drag.set(Some(Drag {
            id: id.into(),
            pointer: e.pointer_id(),
            down: point,
            latest: point,
            scroll: self.scroll(),
            origin: self
                .offsets
                .with_untracked(|m| m.get(id).copied().unwrap_or_default()),
            base,
            placement: None,
            scale: zoom_scale(width, self.a),
            changed: false,
        }));
    }
    fn update(self, e: PointerEvent) {
        let Some(mut drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == e.pointer_id())
        else {
            return;
        };
        if !self.editable() {
            self.complete(e, false);
            return;
        }
        let p = (e.client_x(), e.client_y());
        if !drag.changed && (p.0.abs_diff(drag.down.0) < 4 && p.1.abs_diff(drag.down.1) < 4) {
            return;
        }
        let first = !drag.changed;
        if first {
            drag.placement = self.measure_cards(&drag).map(Arc::new);
        }
        if first && self.a.zoom.get_untracked() == 0 {
            // A drag can widen the map. Lock the current fit scale so that the dragged box
            // does not shrink away from the pointer as that changes the content bounds.
            let percent = (drag.scale * 100.0).round() as i32;
            self.a.zoom.set(percent);
            drag.scale = f64::from(percent) / 100.0;
        }
        drag.changed = true;
        drag.latest = p;
        self.move_card(&drag);
        self.drag.set(Some(drag));
        if first {
            self.edge_frame();
        }
    }

    fn scroll(self) -> Point {
        self.grid
            .get_untracked()
            .map_or((0, 0), |g| (g.scroll_left(), g.scroll_top()))
    }
    fn measure_cards(self, drag: &Drag) -> Option<Placement> {
        let graph = self.world.get_untracked()?;
        let world = graph.get_bounding_client_rect();
        let scale = world.width() / f64::from(graph.offset_width());
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let nodes = graph.query_selector_all(".node").ok()?;
        let active = format!("canvas-node-{}", drag.id);
        let mut moving = None;
        let mut obstacles = Vec::new();
        for i in 0..nodes.length() {
            let element = nodes.item(i)?.dyn_into::<Element>().ok()?;
            let r = element.get_bounding_client_rect();
            let card = Card {
                anchor: (
                    ((r.left() - world.left()) / scale).round() as i32,
                    (((r.top() + r.bottom()) * 0.5 - world.top()) / scale).round() as i32,
                ),
                width: (r.width() / scale).ceil() as i32,
                half_height: (r.height() / (2.0 * scale)).ceil() as i32,
            };
            if element.id() == active {
                moving = Some(card);
            } else {
                obstacles.push(card);
            }
        }
        Some(Placement::new(drag.base, MAX_OFFSET, moving?, obstacles))
    }

    fn move_card(self, drag: &Drag) {
        let target = placed(drag.base, movement(drag, drag.latest, self.scroll()));
        let offset = drag
            .placement
            .as_ref()
            .and_then(|p| p.nearest(target))
            .map_or(drag.origin, |(x, y)| (x - drag.base.0, y - drag.base.1));
        if self
            .offsets
            .with_untracked(|all| all.get(&drag.id).copied().unwrap_or_default())
            != offset
        {
            self.offsets.update(|all| {
                all.insert(drag.id.clone(), offset);
            });
        }
    }
    fn edge_frame(self) {
        frame(move || {
            let Some(Some(drag)) = self.drag.try_get_untracked() else {
                return;
            };
            let Some(grid) = self.grid.get_untracked() else {
                return;
            };
            if !drag.changed || !self.editable() || !grid.is_connected() {
                return;
            }
            let rect = grid.get_bounding_client_rect();
            let dx = edge_speed(drag.latest.0, rect.left() as i32, rect.right() as i32);
            let dy = edge_speed(drag.latest.1, rect.top() as i32, rect.bottom() as i32);
            if dx != 0 || dy != 0 {
                grid.set_scroll_left(grid.scroll_left() + dx);
                grid.set_scroll_top(grid.scroll_top() + dy);
                self.move_card(&drag);
            }
            self.edge_frame();
        });
    }

    fn start_pan(self, e: PointerEvent) {
        if e.button() != 0
            || !e.is_primary()
            || e.pointer_type() != "mouse"
            || self.link.active()
            || self.drag.get_untracked().is_some()
        {
            return;
        }
        let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        if target
            .closest("button,a,input,select,textarea,[role=menu]")
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        let Some(grid) = self.grid.get_untracked() else {
            return;
        };
        if grid.set_pointer_capture(e.pointer_id()).is_err() {
            return;
        }
        e.prevent_default();
        self.pan.set(Some(Pan {
            pointer: e.pointer_id(),
            down: (e.client_x(), e.client_y()),
            scroll: self.scroll(),
        }));
    }
    fn move_pan(self, e: PointerEvent) {
        let Some(pan) = self
            .pan
            .get_untracked()
            .filter(|p| p.pointer == e.pointer_id())
        else {
            return;
        };
        let Some(grid) = self.grid.get_untracked() else {
            return;
        };
        grid.set_scroll_left(pan.scroll.0 + pan.down.0 - e.client_x());
        grid.set_scroll_top(pan.scroll.1 + pan.down.1 - e.client_y());
    }
    fn finish_pan(self, e: PointerEvent) {
        if self
            .pan
            .with_untracked(|p| p.is_some_and(|p| p.pointer == e.pointer_id()))
        {
            self.pan.set(None);
        }
    }
    fn remember_camera(self, width: i32) {
        if !self.ready.get_untracked() {
            return;
        }
        let (x, y) = self.scroll();
        let s = zoom_scale(width, self.a);
        let origin = scale_origin(s);
        self.keyed_tree.with_value(|key| {
            CAMERA.with_borrow_mut(|all| {
                all.insert(
                    key.clone(),
                    (f64::from(x - origin) / s, f64::from(y - origin) / s),
                );
            })
        });
    }
    fn initial_camera(self, bounds: Bounds) {
        let Some(grid) = self.grid.get_untracked() else {
            return;
        };
        let scale = zoom_scale(bounds.right - bounds.left, self.a);
        let camera = self
            .keyed_tree
            .with_value(|key| CAMERA.with_borrow(|all| all.get(key).copied()));
        let (x, y) = camera.unwrap_or((
            0.0,
            (f64::from(bounds.bottom) - f64::from(grid.client_height()) / scale).min(0.0) / 2.0,
        ));
        let origin = scale_origin(scale);
        grid.set_scroll_left(origin + (x * scale).round() as i32);
        grid.set_scroll_top(origin + (y * scale).round() as i32);
        self.ready.set(true);
    }
    fn fit(self, bounds: Bounds) {
        let Some(grid) = self.grid.get_untracked() else {
            return;
        };
        let width = f64::from((bounds.right - bounds.left).max(1));
        let height = f64::from((bounds.bottom - bounds.top).max(1));
        let s = ((f64::from((grid.client_width() - 48).max(1)) / width)
            .min(f64::from((grid.client_height() - 48).max(1)) / height))
        .clamp(0.35, 1.0);
        let next = (s * 100.0).floor() as i32;
        self.a.zoom.set(next);
        frame(move || {
            if !grid.is_connected() {
                return;
            }
            let s = f64::from(next) / 100.0;
            grid.set_scroll_left(
                scale_origin(s) + ((bounds.left + bounds.right) as f64 * s / 2.0).round() as i32
                    - grid.client_width() / 2,
            );
            grid.set_scroll_top(
                scale_origin(s) + ((bounds.top + bounds.bottom) as f64 * s / 2.0).round() as i32
                    - grid.client_height() / 2,
            );
        });
    }
    fn complete(self, e: PointerEvent, commit: bool) {
        let Some(mut drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == e.pointer_id())
        else {
            return;
        };
        self.drag.set(None);
        if !drag.changed {
            return;
        }
        self.suppress_click.set(true);
        if commit && self.editable() {
            // Some pointers report their final coordinates only on pointerup.
            drag.latest = (e.client_x(), e.client_y());
            self.move_card(&drag);
            let value = self
                .offsets
                .with_untracked(|all| all.get(&drag.id).copied().unwrap_or_default());
            self.keyed_tree.with_value(|tree| {
                put_setting(
                    &offset_key(tree, &drag.id),
                    &format!("{},{}", value.0, value.1),
                )
            });
        } else {
            self.offsets.update(|all| {
                all.insert(drag.id, drag.origin);
            });
        }
    }
    fn wheel(self, e: WheelEvent, width: i32) {
        if e.delta_y() == 0.0 || !e.delta_y().is_finite() {
            return;
        }
        e.prevent_default();
        if self.drag.get_untracked().is_some()
            || self.pan.get_untracked().is_some()
            || self.link.active()
        {
            return;
        }
        let current = zoom_scale(width, self.a);
        let step = if e.delta_y() < 0.0 { 10 } else { -10 };
        let next = ((current * 100.0).round() as i32 + step).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom_at(next, (f64::from(e.client_x()), f64::from(e.client_y())));
    }
    fn center_zoom(self, next: i32) {
        if let Some(grid) = self.grid.get_untracked() {
            let r = grid.get_bounding_client_rect();
            self.zoom_at(
                next,
                ((r.left() + r.right()) / 2.0, (r.top() + r.bottom()) / 2.0),
            );
        }
    }
    fn zoom_at(self, next: i32, (x, y): (f64, f64)) {
        if self.a.zoom.get_untracked() == next {
            return;
        }
        let (Some(graph), Some(grid)) = (self.world.get_untracked(), self.grid.get_untracked())
        else {
            return;
        };
        let before = graph.get_bounding_client_rect();
        let rendered_scale = before.width() / f64::from(graph.offset_width().max(1));
        if rendered_scale <= 0.0 {
            return;
        }
        let world = (
            (x - before.left()) / rendered_scale,
            (y - before.top()) / rendered_scale,
        );
        let token = self.anchor.get_untracked().wrapping_add(1);
        self.anchor.set(token);
        self.a.zoom.set(next);
        frame(move || {
            if self.anchor.try_get_untracked() != Some(token) || !graph.is_connected() {
                return;
            }
            let after = graph.get_bounding_client_rect();
            let scale = f64::from(next) / 100.0;
            grid.set_scroll_left(anchored_scroll(
                grid.scroll_left() as f64,
                after.left(),
                world.0,
                scale,
                x,
            ));
            grid.set_scroll_top(anchored_scroll(
                grid.scroll_top() as f64,
                after.top(),
                world.1,
                scale,
                y,
            ));
        });
    }
}

pub(crate) fn link_bend(from_x: i32, to_x: i32) -> i32 {
    (to_x - from_x).unsigned_abs().clamp(12, 155) as i32 / 2
}

fn curve(from: Point, to: Point) -> String {
    let bend = link_bend(from.0, to.0);
    format!(
        "M {} {} C {} {}, {} {}, {} {}",
        from.0,
        from.1,
        from.0 + bend,
        from.1,
        to.0 - bend,
        to.1,
        to.0,
        to.1
    )
}

/// Map space (without camera, selection, panning or zoom), also used by file export.
pub(crate) fn base_layout(tree: &Tree) -> Vec<model::Place> {
    let (mut positions, _, _) = model::graph(&tree.nodes);
    for position in &mut positions {
        // Keep the first column where the real map places its roots, not in the old synthetic-root gutter.
        position.x -= 250;
    }
    positions
}

pub(crate) struct InitialCardPlacement {
    tree: String,
    id: String,
    offset: Point,
}
impl InitialCardPlacement {
    pub(crate) fn store(self) {
        let (x, y) = self.offset;
        put_setting(&offset_key(&self.tree, &self.id), &format!("{x},{y}"));
    }
}

/// Choose a free starting point without overwriting any existing card's offset.
pub(crate) fn duplicate_position(
    tree: &Tree,
    folded: &[String],
    source: &str,
    duplicate: &str,
) -> Option<InitialCardPlacement> {
    let mut visible = tree.clone();
    model::hide_folded(&mut visible, folded);
    let positions = base_layout(&visible);
    let fresh = positions.iter().find(|p| p.node.id == duplicate)?;
    let base = (fresh.x, fresh.y);
    let moving = Card {
        anchor: base,
        width: fresh.width,
        // Covers the card at the normal CSS height (single-line title + status).
        half_height: 40,
    };
    let source_at = |p: &model::Place| {
        placed(
            (p.x, p.y),
            read_offset(&tree.id, &p.node.id).unwrap_or_default(),
        )
    };
    let obstacles = positions
        .iter()
        .filter(|p| p.node.id != duplicate)
        .map(|p| Card {
            anchor: source_at(p),
            width: p.width,
            // Leave space for the existing comment bubble and fold control.
            half_height: 52,
        })
        .collect::<Vec<_>>();
    let preferred = if read_offset(&tree.id, source).is_some_and(|offset| offset != (0, 0)) {
        positions
            .iter()
            .find(|p| p.node.id == source)
            .map(|p| {
                let (x, y) = source_at(p);
                (x, y + 122)
            })
            .unwrap_or(base)
    } else {
        base
    };
    let placement = Placement::new(base, MAX_OFFSET, moving, obstacles).nearest(preferred)?;
    (placement != base).then_some(InitialCardPlacement {
        tree: tree.id.clone(),
        id: duplicate.to_owned(),
        offset: (placement.0 - base.0, placement.1 - base.1),
    })
}

#[component]
pub(crate) fn Graph(a: App, tree: Tree, parents: HashSet<String>) -> impl IntoView {
    let positions = base_layout(&tree);
    let idpos: HashMap<_, _> = positions
        .iter()
        .map(|p| (p.node.id.clone(), (p.x, p.y, p.width)))
        .collect();
    let offsets = positions
        .iter()
        .filter_map(|p| read_offset(&tree.id, &p.node.id).map(|v| (p.node.id.clone(), v)))
        .collect();
    let grid = NodeRef::new();
    let world = NodeRef::new();
    let link = reparent::ParentLink::new(a, grid, world);
    let input = CanvasInput {
        a,
        drag: RwSignal::new(None),
        pan: RwSignal::new(None),
        suppress_click: RwSignal::new(false),
        offsets: RwSignal::new(offsets),
        link,
        grid,
        world,
        anchor: RwSignal::new(0),
        keyed_tree: StoredValue::new(tree.id),
        ready: RwSignal::new(false),
    };
    let menu = NodeMenuState::new(a);
    let blank_menu = BlankMenu::new(a);
    let positions = StoredValue::new(positions);
    let area = Memo::new(move |_| {
        positions.with_value(|list| {
            list.iter().fold(
                Bounds {
                    left: 0,
                    top: 0,
                    right: 1,
                    bottom: 1,
                },
                |b, p| {
                    let (x, y) = input.point(&p.node.id, (p.x, p.y));
                    Bounds {
                        left: b.left.min(x - 15),
                        top: b.top.min(y - 55),
                        right: b.right.max(x + p.width + 20),
                        bottom: b.bottom.max(y + 55),
                    }
                },
            )
        })
    });
    let edges = positions.with_value(|list| {
        list.iter()
            .filter_map(|p| {
                let parent = p
                    .node
                    .parent_id
                    .as_deref()
                    .and_then(|id| idpos.get(id).map(|&(x, y, w)| (id.to_owned(), x, y, w)))?;
                Some((p.node.id.clone(), (p.x, p.y), parent))
            })
            .collect::<Vec<_>>()
    });
    let actual_width = move || {
        let b = area.get();
        (b.right - b.left).max(1)
    };
    input.grid.on_load(move |grid| {
        frame(move || {
            // Rapid tree/preview switches may unmount this graph before its first frame.
            // Do not evaluate the memo or touch its reactive state after disposal.
            if grid.is_connected()
                && let Some(bounds) = area.try_get_untracked()
            {
                input.initial_camera(bounds);
            }
        });
    });
    view! {
        <section class="map-area canvas-map" class:canvas-editable=move||!a.busy.get()&&a.preview.get().is_none()>
            <div class="map-grid" id=SURFACE_ID node_ref=input.grid tabindex="0" aria-label=move||a.s(W::Map)
                aria-haspopup=move||blank_menu.enabled().then_some("menu")
                aria-expanded=move||blank_menu.enabled().then(||blank_menu.open_now().to_string())
                on:contextmenu=move|e|blank_menu.pointer(e) on:keydown=move|e|blank_menu.keyboard(e)
                class:canvas-ready=move||input.ready.get() class:canvas-panning=move||input.pan.with(|p|p.is_some())
                on:wheel:capture=move|e|input.wheel(e,actual_width())
                on:pointerdown:capture=move|e|input.start_pan(e)
                on:pointermove:capture=move|e|input.move_pan(e)
                on:pointerup:capture=move|e|input.finish_pan(e)
                on:pointercancel:capture=move|e|input.finish_pan(e)
                on:lostpointercapture:capture=move|e|input.finish_pan(e)
                on:scroll=move|_|input.remember_camera(actual_width())>
                <div class="graph-space" style=move||{let b=area.get();let scale=zoom_scale(actual_width(),a);format!("width:{}px;height:{}px", f64::from(2*GUTTER+b.right)*scale, f64::from(2*GUTTER+b.bottom)*scale)}>
                    <div class="graph" node_ref=input.world style=move||{let b=area.get();let s=zoom_scale(actual_width(),a);let pad=scale_origin(s);format!("width:{}px;height:{}px;left:{pad}px;top:{pad}px;transform:scale({s})",b.right,b.bottom)}>
                        <svg class="connections" width=move||area.get().right height=move||area.get().bottom aria-hidden="true">
                            {edges.into_iter().map(|(id,base,parent)|{
                                let active=id.clone();
                                view!{<path d=move||{
                                    let (x,y)=input.point(&id,base);
                                    let (pid,sx,sy,w)=&parent;
                                    let (sx,sy)=input.point(pid,(*sx,*sy));
                                    let from=(sx+w,sy+1);
                                    curve(from,(x,y+1))
                                } class="connection" class:selected=move||a.node.with(|n|*n==active)/>}
                            }).collect_view()}
                            {link.preview()}
                        </svg>
                        {positions.with_value(|points|points.clone()).into_iter().map(|p|{
                            let node=p.node;
                            let node_id=StoredValue::new(node.id);
                            let id=node_id.get_value();
                            let base=(p.x,p.y);
                            let is_folded=a.folded.with_untracked(|items|items.contains(&id));
                            let collapse=parents.contains(&id);
                            let control_id=format!("fold-{id}");
                            let restore_focus=control_id.clone();
                            let state=node.status.clone();
                            let tip=node.title.clone();
                            let comment_count=node.comments.len();
                            view!{
                                <button type="button" class="node" id=format!("canvas-node-{id}") data-canvas-id=id.clone()
                                    class:parent-link-target=move||node_id.with_value(|id|link.highlights(id,true))
                                    class:parent-link-blocked=move||node_id.with_value(|id|link.highlights(id,false))
                                    aria-haspopup=move||menu.enabled().then_some("menu")
                                    aria-expanded=move||menu.enabled().then(||node_id.with_value(|id|menu.is_open(id)).to_string())
                                    class:selected=move|| a.node.with(|n|node_id.with_value(|id|id==n))
                                    class:affected=move|| a.preview.with(|p| p.as_ref().is_some_and(|c|node_id.with_value(|id|c.affected_node_ids.contains(id))))
                                    class:canvas-dragging=move|| input.drag.with(|d|d.as_ref().is_some_and(|d|d.changed&&node_id.with_value(|id|*id==d.id)))
                                    style=move|| {let(x,y)=node_id.with_value(|id|input.point(id,base));format!("left:{x}px;top:{y}px;width:{}px",p.width)}
                                    title=tip.clone()
                                    on:pointerdown:capture=move|e| node_id.with_value(|id|input.start(e,id,base,actual_width()))
                                    on:pointermove:capture=move|e| input.update(e)
                                    on:pointerup:capture=move|e| input.complete(e,true)
                                    on:pointercancel:capture=move|e| input.complete(e,false)
                                    on:lostpointercapture:capture=move|e| input.complete(e,false)
                                    on:click=move|e:MouseEvent| {
                                        if e.detail()>0 && input.suppress_click.get_untracked() {
                                            input.suppress_click.set(false);
                                        } else {a.choose_node(node_id.get_value());}
                                    }
                                    on:contextmenu:capture=move|e|menu.pointer(node_id.get_value(),e)
                                    on:keydown:capture=move|e|menu.keyboard(node_id.get_value(),e)>
                                    <strong><Icon name=if node.kind=="task"{"square-check"}else{"folder"}/><span>{node.title}</span></strong>
                                    <small data-status=node.status>{move||status(a.lang.get(),&state)}</small>
                                </button>
                                <reparent::Handle link node=node_id title=tip placement=move|| {
                                    let (x,y)=node_id.with_value(|id|input.point(id,base));
                                    format!("left:{}px;top:{}px",x-12,y-12)
                                }/>
                                {(comment_count>0).then(||view!{
                                    <button type="button" class="canvas-comment-bubble"
                                        style=move||{let(x,y)=node_id.with_value(|id|input.point(id,base));format!("left:{}px;top:{}px",x+p.width-32,y+19)}
                                        aria-label=move||format!("{}: {}",a.s(W::CanvasComments),comment_count)
                                        aria-expanded=move||a.canvas_comment_focus.with(|open|open.as_ref().is_some_and(|id|node_id.with_value(|n|n==id))).to_string()
                                        on:click=move|_|{
                                            let id=node_id.get_value();
                                            a.choose_node(id.clone());
                                            a.canvas_comment_focus.set(Some(id));
                                            focus_after_render(".canvas-comments > summary");
                                        }><Icon name="message-square"/>{comment_count}</button>
                                })}
                                {collapse.then(|| view!{
                                    <button class="branch-fold" id=control_id
                                        style=move||{let(x,y)=node_id.with_value(|id|input.point(id,base));format!("left:{}px;top:{}px",x+p.width-11,y-50)}
                                        title=move||a.s(if is_folded{W::Unfold}else{W::Fold}) aria-expanded=(!is_folded).to_string()
                                        aria-label=move||a.s(if is_folded{W::Unfold}else{W::Fold})
                                        on:click=move|_|{
                                            let id=node_id.get_value();
                                            a.folded.update(|ids|if let Some(i)=ids.iter().position(|old|old==&id){ids.remove(i);}else{ids.push(id);});
                                            focus_id(restore_focus.clone());
                                        }><Icon name=if is_folded{"plus"}else{"minus"}/></button>
                                })}
                            }
                        }).collect_view()}
                    </div>
                </div>
            </div>
            <div class="zoom" aria-label=move||a.s(W::Map)>
                <button class="icon-button" title=move||a.s(W::ZoomOut) aria-label=move||a.s(W::ZoomOut) on:click=move|_|{let n=(zoom_scale(actual_width(),a)*100.0).round() as i32;input.center_zoom((n-10).max(MIN_ZOOM));}><Icon name="minus"/></button>
                <button class="zoom-number" title="100%" on:click=move|_|input.center_zoom(100)>{move||format!("{}%",(zoom_scale(actual_width(),a)*100.0).round() as i32)}</button>
                <button class="icon-button" title=move||a.s(W::ZoomIn) aria-label=move||a.s(W::ZoomIn) on:click=move|_|{let n=(zoom_scale(actual_width(),a)*100.0).round() as i32;input.center_zoom((n+10).min(MAX_ZOOM));}><Icon name="plus"/></button>
                <span></span><button class="icon-button" title=move||a.s(W::Fit) aria-label=move||a.s(W::Fit) on:click=move|_|input.fit(area.get_untracked())><Icon name="locate-fixed"/></button>
            </div>
            <NodeMenu state=menu/>
            <BlankMapMenu state=blank_menu/>
        </section>
    }
}

fn subtree(tree: &Tree, root: &str) -> HashSet<String> {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for node in &tree.nodes {
        if let Some(parent) = node.parent_id.as_deref() {
            children.entry(parent).or_default().push(&node.id);
        }
    }
    let mut result = HashSet::new();
    let mut work = vec![root];
    while let Some(id) = work.pop() {
        if result.insert(id.to_owned())
            && let Some(children) = children.get(id)
        {
            work.extend(children.iter().copied());
        }
    }
    result
}

pub(crate) fn close_action(a: App) {
    let current = a.canvas_dialog.get_untracked();
    a.canvas_dialog.set(None);
    let Some(current) = current else {
        return;
    };
    if a.ws.with_untracked(|w| {
        let (p, t) = a.ids();
        w.as_ref()
            .and_then(|w| w.tree(&p, &t))
            .is_some_and(|t| t.nodes.iter().any(|n| n.id == current.node()))
    }) {
        let prefix = if a.list.get_untracked() {
            "list-node"
        } else {
            "canvas-node"
        };
        focus_id(format!("{prefix}-{}", current.node()));
    } else {
        focus_after_render(".actions .primary");
    }
}

fn commit_action(a: App, action: NodeAction, body: &str) {
    if a.busy.get_untracked() || a.preview.get_untracked().is_some() {
        return;
    }
    let (p, t) = a.ids();
    let Some(mut workspace) = a.ws.get_untracked() else {
        return;
    };
    let Some(tree) = workspace.tree_mut(&p, &t) else {
        return;
    };
    let id = action.node().to_owned();
    let Some(i) = tree.nodes.iter().position(|n| n.id == id) else {
        return;
    };
    let select = match action {
        NodeAction::Comment { .. } => {
            let body = body.trim();
            let node = &mut tree.nodes[i];
            if node.comments.len() >= 256 {
                a.error.set(a.label(W::CanvasCommentLimit).into());
                return;
            }
            if body.is_empty() || body.chars().count() > COMMENT_LIMIT {
                a.error.set(a.label(W::CanvasCommentInvalid).into());
                return;
            }
            node.comments.push(NodeComment {
                id: model::id(),
                text: body.to_string(),
            });
            id
        }
        NodeAction::Delete { .. } => {
            let parent = tree.nodes[i].parent_id.clone().unwrap_or_default();
            let remove = subtree(tree, &id);
            tree.nodes.retain(|n| !remove.contains(&n.id));
            parent
        }
    };
    a.save(workspace, Some((p, t, select)));
}

#[component]
pub(crate) fn ActionDialog(a: App) -> impl IntoView {
    let input = RwSignal::new(String::new());
    move || {
        a.canvas_dialog.get().map(|action|{
        let modal_action=StoredValue::new(action);
        let(title,comment)=modal_action.with_value(|action|match action{
            NodeAction::Comment{title,..}=>(title.clone(),true),
            NodeAction::Delete{title,..}=>(title.clone(),false),
        });
        let count=move||a.ws.with(|w|{
            let(p,t)=a.ids();
            w.as_ref().and_then(|w|w.tree(&p,&t)).map_or(0,|t|modal_action.with_value(|action|subtree(t,action.node()).len()))
        });
        view! {
            <div class="modal-backdrop">
                <section class="modal canvas-dialog" role="dialog" aria-modal="true" aria-labelledby="canvas-action-title"
                    on:keydown=move|e:KeyboardEvent|{
                        if e.key()=="Escape"&&!a.busy.get_untracked(){e.prevent_default();close_action(a);}
                        else if e.key()=="Tab" {trap_tab(e);}
                    }>
                    <div class="modal-top"><h2 id="canvas-action-title">{move||a.s(if comment{W::CanvasComment}else{W::CanvasDelete})}</h2></div>
                    <p class="canvas-action-target">{title}</p>
                    <form on:submit=move|e:web_sys::SubmitEvent|{e.prevent_default();commit_action(a,modal_action.get_value(),&input.get_untracked());}>
                        {if comment{view!{
                            <label class="field">{move||a.s(W::CanvasCommentText)}
                                <textarea name="comment" rows="4" maxlength=COMMENT_LIMIT required
                                    on:input=move|e|input.set(event_target_value(&e)) prop:value=move||input.get()></textarea>
                            </label>
                        }.into_any()}else{view!{
                            <p class="canvas-delete-copy"><strong>{move||a.s(W::CanvasDeleteCount)}": "{count}</strong>
                                <span>{move||a.s(W::CanvasDeleteHelp)}</span></p>
                        }.into_any()}}
                        <Show when=move||!a.error.get().is_empty()>
                            <p class="canvas-action-error" role="alert">{move||a.error.get()}</p>
                        </Show>
                        <div class="modal-actions">
                            <button class="secondary canvas-cancel" type="button" disabled=move||a.busy.get() on:click=move|_|close_action(a)>{move||a.s(W::Cancel)}</button>
                            <button class="primary" class:canvas-danger=(!comment) type="submit"
                                disabled=move||a.busy.get() || (comment&&input.with(|s|s.trim().is_empty()))>
                                {move||a.s(if comment{W::Save}else{W::CanvasDeleteConfirm})}
                            </button>
                        </div>
                    </form>
                </section>
            </div>
        }
    })
    }
}

#[component]
pub(crate) fn Comments(a: App, node_id: String, comments: Vec<NodeComment>) -> impl IntoView {
    let id = StoredValue::new(node_id);
    (!comments.is_empty()).then(|| {
        view! {
            <details class="canvas-comments"
                open=move||a.canvas_comment_focus.with(|focused|focused.as_ref().is_some_and(|value|id.with_value(|i|i==value)))>
                <summary on:click:capture=move|event:MouseEvent|{
                    // Own the disclosure state so a native toggle cannot race a bubble click.
                    event.prevent_default();
                    let node=id.get_value();
                    a.canvas_comment_focus.update(|focused|{
                        *focused=if focused.as_ref()==Some(&node){None}else{Some(node)};
                    });
                }>{move||a.s(W::CanvasComments)}" ("{comments.len()}")"</summary>
                <ul>{comments.into_iter().map(|c|view!{<li>{c.text}</li>}).collect_view()}</ul>
            </details>
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_drag_can_cross_origin_and_accounts_for_viewport_auto_scroll() {
        let drag = Drag {
            id: "id".into(),
            pointer: 1,
            down: (100, 100),
            latest: (100, 100),
            scroll: (3000, 3000),
            origin: (15, -15),
            base: (0, 0),
            placement: None,
            scale: 1.5,
            changed: true,
        };
        assert_eq!(movement(&drag, (160, 130), (3000, 3000)), (55, 5));
        assert_eq!(movement(&drag, (160, -50), (3000, 2800)), (55, -248));
        assert_eq!(
            placed((300, 60), movement(&drag, (-500, 130), (3000, 3000))),
            (-85, 65)
        );
        assert!(edge_speed(99, 100, 500) < 0);
        assert!(edge_speed(520, 100, 500) > 0);
        assert_eq!(edge_speed(298, 100, 500), 0);
    }

    #[test]
    fn world_anchor_remains_beneath_pointer_after_scaling_with_scroll() {
        assert_eq!(anchored_scroll(140., -110., 180., 1.25, 70.), 185);
    }

    #[test]
    fn subtree_removes_all_descendants_but_never_siblings() {
        let node = |id: &str, parent: Option<&str>| model::Node {
            id: id.into(),
            parent_id: parent.map(str::to_string),
            title: id.into(),
            kind: "task".into(),
            status: "todo".into(),
            notes: String::new(),
            next_step: String::new(),
            comments: Vec::new(),
        };
        let tree = Tree {
            id: "sample".into(),
            title: "Tests".into(),
            nodes: vec![
                node("task", Some("nested")),
                node("root", None),
                node("branch", Some("root")),
                node("nested", Some("branch")),
                node("neighbor", Some("root")),
            ],
        };
        assert_eq!(
            subtree(&tree, "branch"),
            ["branch", "nested", "task"]
                .map(str::to_owned)
                .into_iter()
                .collect()
        );
    }
}
