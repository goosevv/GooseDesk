use crate::{
    App, Icon, W, focus_after_render,
    model::{Project, Workspace},
    put_setting, setting,
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, PointerEvent, WheelEvent};

const POSITIONS: &str = "goosedesk.project-map.positions.v1";
const CARD_W: f64 = 208.0;
const CARD_H: f64 = 66.0;
const LIMIT: f64 = 20_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Point {
    x: f64,
    y: f64,
}
impl Point {
    fn shifted(self, x: f64, y: f64) -> Self {
        Self {
            x: (self.x + x).round(),
            y: (self.y + y).round(),
        }
    }
    fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.x.abs() <= LIMIT && self.y.abs() <= LIMIT
    }
}
type Positions = BTreeMap<String, Point>;

#[derive(Clone, Debug, PartialEq)]
struct ProjectCard {
    id: String,
    title: String,
    at: Point,
    statuses: [usize; 4],
}
#[derive(Clone, Debug, PartialEq)]
struct SourceCard {
    tree: String,
    card: String,
}
#[derive(Clone, Debug, PartialEq)]
struct Link {
    from: usize,
    to: usize,
    cards: Vec<SourceCard>,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Network {
    projects: Vec<ProjectCard>,
    links: Vec<Link>,
}

fn default_point(index: usize, total: usize) -> Point {
    // The demo and small spaces breathe more than a regular production grid.
    let (col, row) = if total <= 5 {
        let small = [(0, 1), (1, 0), (2, 1), (0, 0), (0, 2)];
        small[index]
    } else {
        let cols = (total as f64).sqrt().ceil().clamp(3.0, 12.0) as usize;
        (index % cols, index / cols)
    };
    Point {
        x: col as f64 * 304.0,
        y: row as f64 * 128.0,
    }
}

fn summarize(project: &Project, index: usize, total: usize) -> ProjectCard {
    let mut statuses = [0; 4];
    for tree in &project.trees {
        let frozen = tree.frozen_ids();
        for node in &tree.nodes {
            if frozen.contains(node.id.as_str()) {
                statuses[3] += 1;
            } else {
                match node.status.as_str() {
                    "todo" => statuses[0] += 1,
                    "doing" => statuses[1] += 1,
                    "done" => statuses[2] += 1,
                    _ => {}
                }
            }
        }
    }
    ProjectCard {
        id: project.id.clone(),
        title: project.title.clone(),
        at: default_point(index, total),
        statuses,
    }
}

fn network(workspace: &Workspace) -> Network {
    let index: HashMap<_, _> = workspace
        .projects
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let mut links: BTreeMap<(usize, usize), Vec<SourceCard>> = BTreeMap::new();
    for (from, project) in workspace.projects.iter().enumerate() {
        for tree in &project.trees {
            for node in &tree.nodes {
                let Some(to) = node
                    .linked_project_id
                    .as_deref()
                    .and_then(|id| index.get(id))
                    .copied()
                    .filter(|&to| to != from)
                else {
                    continue;
                };
                links.entry((from, to)).or_default().push(SourceCard {
                    tree: tree.title.clone(),
                    card: node.title.clone(),
                });
            }
        }
    }
    Network {
        projects: workspace
            .projects
            .iter()
            .enumerate()
            .map(|(i, p)| summarize(p, i, workspace.projects.len()))
            .collect(),
        links: links
            .into_iter()
            .map(|((from, to), cards)| Link { from, to, cards })
            .collect(),
    }
}

fn location(card: &ProjectCard, positions: &Positions) -> Point {
    positions.get(&card.id).copied().unwrap_or(card.at)
}

fn conflicts(candidate: Point, other: Point) -> bool {
    (candidate.x - other.x).abs() < CARD_W + 20.0 && (candidate.y - other.y).abs() < CARD_H + 20.0
}

fn path(from: Point, to: Point, route_offset: f64) -> String {
    // Surface edges are directional shortcuts, including reciprocal project pairs.
    let x = to.x - from.x;
    if x.abs() >= CARD_W + 12.0 {
        let right = x > 0.0;
        let sx = from.x + if right { CARD_W } else { 0.0 };
        let tx = to.x + if right { 0.0 } else { CARD_W };
        let sx = sx + if right { 4.0 } else { -4.0 };
        let tx = tx + if right { -5.0 } else { 5.0 };
        let sy = from.y + CARD_H / 2.0 + route_offset;
        let ty = to.y + CARD_H / 2.0 + route_offset;
        let bend = (tx - sx) * 0.48;
        format!(
            "M {sx} {sy} C {} {sy} {} {ty} {tx} {ty}",
            sx + bend,
            tx - bend
        )
    } else {
        let down = to.y >= from.y;
        let sx = from.x + CARD_W / 2.0 + route_offset;
        let tx = to.x + CARD_W / 2.0 + route_offset;
        let sy = from.y + if down { CARD_H + 4.0 } else { -4.0 };
        let ty = to.y + if down { -5.0 } else { CARD_H + 5.0 };
        let bend = (ty - sy) * 0.48;
        format!(
            "M {sx} {sy} C {sx} {} {tx} {} {tx} {ty}",
            sy + bend,
            ty - bend
        )
    }
}

#[derive(Clone, Copy)]
struct Camera {
    x: f64,
    y: f64,
    scale: f64,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 40.0,
            y: 36.0,
            scale: 1.0,
        }
    }
}
impl Camera {
    fn zoom(self, factor: f64, x: f64, y: f64) -> Self {
        let scale = (self.scale * factor).clamp(0.08, 2.5);
        let ratio = scale / self.scale;
        Self {
            x: x - (x - self.x) * ratio,
            y: y - (y - self.y) * ratio,
            scale,
        }
    }
    fn fit(w: f64, h: f64, projects: &[ProjectCard], positions: &Positions) -> Self {
        let mut pts = projects.iter().map(|p| location(p, positions));
        let Some(p) = pts.next() else {
            return Self::default();
        };
        let (lx, rx, ty, by) = pts.fold((p.x, p.x, p.y, p.y), |(lx, rx, ty, by), p| {
            (lx.min(p.x), rx.max(p.x), ty.min(p.y), by.max(p.y))
        });
        let pad = (w.min(h) * 0.10).clamp(15.0, 76.0);
        let scale = ((w - 2.0 * pad) / (rx - lx + CARD_W))
            .min((h - 2.0 * pad) / (by - ty + CARD_H))
            .clamp(0.08, 1.12);
        Self {
            x: (w - (rx - lx + CARD_W) * scale) / 2.0 - lx * scale,
            y: (h - (by - ty + CARD_H) * scale) / 2.0 - ty * scale,
            scale,
        }
    }
}

#[derive(Clone)]
struct Drag {
    pointer: i32,
    start: (i32, i32),
    camera: Camera,
    card: Option<(String, Point)>,
    moved: bool,
}

#[derive(Clone, Copy)]
struct Input {
    viewport: NodeRef<leptos::html::Div>,
    graph: Memo<Network>,
    camera: RwSignal<Camera>,
    positions: RwSignal<Positions>,
    preview: RwSignal<Option<(String, Point)>>,
    drag: RwSignal<Option<Drag>>,
    suppress_click: RwSignal<bool>,
}
impl Input {
    fn fit(self) {
        let Some(view) = self.viewport.get_untracked() else {
            return;
        };
        let r = view.get_bounding_client_rect();
        self.camera.set(self.graph.with_untracked(|g| {
            self.positions
                .with_untracked(|p| Camera::fit(r.width(), r.height(), &g.projects, p))
        }));
    }
    fn zoom(self, factor: f64, position: Option<(i32, i32)>) {
        let Some(view) = self.viewport.get_untracked() else {
            return;
        };
        let r = view.get_bounding_client_rect();
        let (x, y) = position.map_or((r.width() / 2.0, r.height() / 2.0), |(x, y)| {
            (f64::from(x) - r.left(), f64::from(y) - r.top())
        });
        self.camera.update(|c| *c = c.zoom(factor, x, y));
    }
    fn at(self, card: &ProjectCard) -> Point {
        self.preview
            .with(|active| {
                active
                    .as_ref()
                    .filter(|(id, _)| id == &card.id)
                    .map(|(_, p)| *p)
            })
            .unwrap_or_else(|| self.positions.with(|pos| location(card, pos)))
    }
    fn start(self, e: PointerEvent) {
        if e.button() != 0 || !e.is_primary() || self.drag.with_untracked(Option::is_some) {
            return;
        }
        self.suppress_click.set(false);
        let Some(view) = self.viewport.get_untracked() else {
            return;
        };
        let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let card = target.closest("[data-project-map-id]").ok().flatten();
        if card.is_none()
            && target
                .closest("button,a,input,select")
                .ok()
                .flatten()
                .is_some()
        {
            return;
        }
        // Pointer capture on the actual card preserves its normal button click and focus.
        let capture = card.as_ref().unwrap_or(&view);
        if capture.set_pointer_capture(e.pointer_id()).is_err() {
            return;
        }
        let id = card.and_then(|el| el.get_attribute("data-project-map-id"));
        let at = id.and_then(|id| {
            self.graph.with_untracked(|g| {
                g.projects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|card| (id, self.positions.with_untracked(|pos| location(card, pos))))
            })
        });
        self.drag.set(Some(Drag {
            pointer: e.pointer_id(),
            start: (e.client_x(), e.client_y()),
            camera: self.camera.get_untracked(),
            card: at,
            moved: false,
        }));
    }
    fn motion(self, e: PointerEvent) {
        let Some(drag) = self
            .drag
            .get_untracked()
            .filter(|d| d.pointer == e.pointer_id())
        else {
            return;
        };
        let dx = e.client_x() - drag.start.0;
        let dy = e.client_y() - drag.start.1;
        if !drag.moved {
            if dx.abs().max(dy.abs()) < 5 {
                return;
            }
            self.drag.update(|d| {
                if let Some(d) = d {
                    d.moved = true;
                }
            });
        }
        if let Some((id, start)) = drag.card {
            let at = start.shifted(
                f64::from(dx) / drag.camera.scale,
                f64::from(dy) / drag.camera.scale,
            );
            if at.valid() {
                self.preview.set(Some((id, at)));
            }
        } else {
            self.camera.set(Camera {
                x: drag.camera.x + f64::from(dx),
                y: drag.camera.y + f64::from(dy),
                ..drag.camera
            });
        }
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
        self.suppress_click.set(drag.moved);
        if commit
            && drag.moved
            && let Some((id, point)) = self.preview.get_untracked()
            && !self.graph.with_untracked(|g| {
                g.projects.iter().filter(|p| p.id != id).any(|p| {
                    self.positions
                        .with_untracked(|positions| conflicts(point, location(p, positions)))
                })
            })
        {
            self.positions.update(|p| {
                p.insert(id, point);
            });
            self.persist();
        }
        self.preview.set(None);
    }
    fn persist(self) {
        let serialized = self.positions.with_untracked(serde_json::to_string);
        if let Ok(value) = serialized {
            put_setting(POSITIONS, &value);
        }
    }
}

#[component]
pub(super) fn Trigger(a: App) -> impl IntoView {
    let pending = move || a.preview.with(Option::is_some) || a.patch.with(|p| !p.trim().is_empty());
    view! {
        <button type="button" class="constellation-trigger" aria-current=move||if a.project_map_open.get(){"page"}else{"false"}
            disabled=move||a.ws.with(Option::is_none)||a.busy.get()||pending()
            title=move||a.s(if pending(){W::DailyDraftBlocked}else{W::Constellation})
            on:click=move|_|{
                if !a.project_map_open.get_untracked() {
                    a.project_map_open.set(true);
                    focus_after_render("#constellation-viewport");
                }
            }><Icon name="network"/><span>{move||a.s(W::Constellation)}</span></button>
    }
}

fn open(a: App, id: String) {
    if a.busy.get_untracked()
        || !a.ws.with_untracked(|w| {
            w.as_ref()
                .is_some_and(|ws| ws.projects.iter().any(|p| p.id == id))
        })
    {
        return;
    }
    a.pick_project(id);
    focus_after_render(".project-heading .icon-button");
}

#[component]
pub(super) fn Constellation(a: App) -> impl IntoView {
    let graph = Memo::new(move |_| a.ws.with(|ws| ws.as_ref().map(network).unwrap_or_default()));
    let mut positions: Positions = setting(POSITIONS)
        .and_then(|str| serde_json::from_str(&str).ok())
        .unwrap_or_default();
    graph.with_untracked(|network| {
        let present: HashSet<_> = network.projects.iter().map(|p| p.id.as_str()).collect();
        positions.retain(|key, p| p.valid() && present.contains(key.as_str()));
    });
    let input = Input {
        viewport: NodeRef::new(),
        graph,
        camera: RwSignal::new(Camera::default()),
        positions: RwSignal::new(positions),
        preview: RwSignal::new(None),
        drag: RwSignal::new(None),
        suppress_click: RwSignal::new(false),
    };
    // Keep an actual project id, never let a reorder or delete silently retarget selection.
    let selected_id = RwSignal::new(None::<String>);
    let selected: Memo<Option<usize>> = Memo::new(move |_| {
        selected_id.with(|id| {
            id.as_ref()
                .and_then(|id| graph.with(|g| g.projects.iter().position(|p| &p.id == id)))
        })
    });
    input.viewport.on_load(move |element| {
        if let Some(window) = web_sys::window() {
            let callback = Closure::once_into_js(move || {
                if element.is_connected() && input.camera.try_get_untracked().is_some() {
                    input.fit();
                }
            });
            let _ = window.request_animation_frame(callback.unchecked_ref());
        }
    });
    view! {
        <section class="constellation" on:keydown=move|e: web_sys::KeyboardEvent| {
            if e.key()=="Escape" && selected_id.get_untracked().is_some() {
                e.prevent_default();e.stop_propagation();selected_id.set(None);
            }
        }>
            <header class="project-head constellation-head">
                <div class="project-heading"><h1>{move||a.s(W::Constellation)}</h1></div>
                <div class="constellation-actions">
                    <button class="secondary constellation-fit" type="button" on:click=move|_|input.fit()>
                        <Icon name="locate-fixed"/>{move||a.s(W::ConstellationFit)}
                    </button>
                </div>
            </header>
            <div class="constellation-surface">
                <div id="constellation-viewport" class="constellation-viewport" tabindex="0" role="region"
                    aria-label=move||a.s(W::Constellation) aria-describedby="constellation-description"
                    node_ref=input.viewport
                    class:constellation-dragging=move||input.drag.with(|d|d.as_ref().is_some_and(|d|d.moved))
                    on:pointerdown=move|e|input.start(e) on:pointermove=move|e|input.motion(e)
                    on:pointerup=move|e|input.finish(e,true) on:pointercancel=move|e|input.finish(e,false)
                    on:lostpointercapture=move|e|input.finish(e,false)
                    on:wheel:capture=move|e:WheelEvent| {
                        if e.delta_y()!=0.0 && input.drag.with_untracked(Option::is_none) {
                            e.prevent_default();
                            input.zoom(if e.delta_y()<0.0{1.12}else{1.0/1.12},Some((e.client_x(),e.client_y())));
                        }
                    }
                    on:click=move|e| {
                        if !input.suppress_click.get_untracked() &&
                            e.target().and_then(|el|el.dyn_into::<Element>().ok())
                            .is_some_and(|el|el.closest("button").ok().flatten().is_none()) { selected_id.set(None); }
                    }>
                    <p id="constellation-description" class="constellation-visually-hidden">{move||a.s(W::ConstellationHelp)}</p>
                    <div class="constellation-world" style=move||{
                        let c=input.camera.get();
                        format!("transform:translate({}px,{}px) scale({})",c.x,c.y,c.scale)
                    }>
                        <svg class="constellation-links" width="1" height="1" aria-hidden="true">
                            <defs>
                                <marker id="constellation-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="9" markerHeight="9" markerUnits="userSpaceOnUse" orient="auto">
                                    <path d="M0 0L8 4L0 8Z" class="constellation-arrow"/>
                                </marker>
                                <marker id="constellation-arrow-hot" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="9" markerHeight="9" markerUnits="userSpaceOnUse" orient="auto">
                                    <path d="M0 0L8 4L0 8Z" class="constellation-arrow-hot"/>
                                </marker>
                            </defs>
                            {move||graph.with(|g|{
                                let pairs:HashSet<_>=g.links.iter().map(|e|(e.from,e.to)).collect();
                                g.links.iter().map(|edge|{
                                    let (from,to)=(edge.from,edge.to);
                                    let a=g.projects[from].clone();
                                    let b=g.projects[to].clone();
                                    let source=a.id.clone();
                                    let target=b.id.clone();
                                    let offset=if pairs.contains(&(to,from)){if from<to{-9.0}else{9.0}}else{0.0};
                                    let near=move||selected.with(|s|s.is_some_and(|i|i==from||i==to));
                                    view! {
                                        <path class="constellation-edge" data-project-from=source data-project-to=target
                                            class:constellation-edge-hot=near
                                            class:constellation-edge-muted=move||selected.get().is_some()&&!near()
                                            d=move||path(input.at(&a), input.at(&b), offset)
                                            marker-end=move||if near(){"url(#constellation-arrow-hot)"}else{"url(#constellation-arrow)"}/>
                                    }
                                }).collect_view()
                            })}
                        </svg>
                        {move||graph.with(|g| g.projects.iter().cloned().enumerate().map(|(i, card)| {
                            let id=StoredValue::new(card.id.clone());
                            let title=card.title.clone();
                            view! {
                                <button type="button" class="constellation-card" data-project-map-id=id.get_value()
                                    aria-pressed=move||(selected.get()==Some(i)).to_string()
                                    class:constellation-card-picked=move||selected.get()==Some(i)
                                    class:constellation-card-moving=move||input.preview.with(|p|p.as_ref().is_some_and(|(p,_)|id.with_value(|id|id==p)))
                                    style=move||{let p=input.at(&card);format!("left:{}px;top:{}px",p.x,p.y)}
                                    on:click=move|_| { if !input.suppress_click.get_untracked() { selected_id.set(Some(id.get_value())); } }
                                    on:keydown=move|e: web_sys::KeyboardEvent| {
                                        if e.key()=="Enter" { e.prevent_default(); e.stop_propagation(); open(a,id.get_value()); }
                                        else if e.key()==" " { e.prevent_default(); selected_id.set(Some(id.get_value())); }
                                    }>
                                    <Icon name="folder"/><span>{title}</span>
                                </button>
                            }
                        }).collect_view())}
                    </div>
                    <Show when=move||graph.with(|g|g.projects.is_empty())>
                        <div class="constellation-empty"><Icon name="network"/><p>{move||a.s(W::ConstellationEmpty)}</p>
                            <button type="button" class="primary" on:click=move|_|a.open_dialog(crate::Dialog::Project)>
                                <Icon name="plus"/>{move||a.s(W::NewProject)}</button>
                        </div>
                    </Show>
                </div>
                <div class="zoom constellation-zoom" aria-label=move||a.s(W::ConstellationFit)>
                    <button class="icon-button" type="button" aria-label=move||a.s(W::ZoomOut) on:click=move|_|input.zoom(1.0/1.12,None)><Icon name="minus"/></button>
                    <button class="zoom-number" type="button" title=move||a.s(W::ConstellationFit) on:click=move|_|input.fit()>
                        {move||format!("{:.0}%",input.camera.get().scale*100.0)}
                    </button>
                    <button class="icon-button" type="button" aria-label=move||a.s(W::ZoomIn) on:click=move|_|input.zoom(1.12,None)><Icon name="plus"/></button>
                    <Show when=move||input.positions.with(|p|!p.is_empty())>
                        <button class="icon-button constellation-reset" type="button" aria-label=move||a.s(W::ConstellationReset)
                            title=move||a.s(W::ConstellationReset) on:click=move|_|{
                                input.positions.set(Positions::new());input.persist();input.fit();
                            }><Icon name="undo-2"/></button>
                    </Show>
                </div>
            </div>
            <footer class="constellation-inspector">
                {move||selected.get().and_then(|i|graph.with(|g|g.projects.get(i).map(|card|{
                    let id=card.id.clone();
                    let title=card.title.clone();
                    let statuses=card.statuses;
                    let directions=[
                        (W::ConstellationIncoming, g.links.iter().filter(|l|l.to==i).map(|l|
                            (g.projects[l.from].title.clone(), l.cards.clone())).collect::<Vec<_>>()),
                        (W::ConstellationOutgoing, g.links.iter().filter(|l|l.from==i).map(|l|
                            (g.projects[l.to].title.clone(), l.cards.clone())).collect::<Vec<_>>()),
                    ];
                    let no_links=directions.iter().all(|(_,links)|links.is_empty());
                    view!{
                        <div class="constellation-details">
                            <div class="constellation-project-summary"><h2>{title}</h2><div class="constellation-statuses">
                                {["todo","doing","done","frozen"].into_iter().zip(statuses)
                                    .filter(|(_,count)|*count>0).map(|(state,count)|view!{
                                        <small data-status=state>{move||format!("{count} {}",crate::status(a.lang.get(),state))}</small>
                                    }).collect_view()}
                            </div></div>
                            <div class="constellation-provenance">
                                {if no_links { Some(view!{<span class="quiet">{move||a.s(W::ConstellationNoLinks)}</span>}) } else { None }}
                                {directions.into_iter().filter(|(_,links)|!links.is_empty()).map(|(direction, links)|view!{
                                    <div class="constellation-direction"><strong>{move||a.s(direction)}</strong>
                                        <ul>{links.into_iter().map(|(name,cards)|view!{
                                            <li><span class="constellation-source-project">{name}</span>
                                            <ul>{cards.into_iter().map(|source|view!{
                                                <li><span>{source.card}</span><small class="quiet">{source.tree}</small></li>
                                            }).collect_view()}</ul></li>
                                        }).collect_view()}</ul>
                                    </div>
                                }).collect_view()}
                            </div>
                            <button class="secondary constellation-open" type="button" on:click=move|_|open(a,id.clone())>
                                {move||a.s(W::ConstellationOpen)}<Icon name="chevron-right"/>
                            </button>
                        </div>
                    }
                }))).map(|view| view.into_any()).unwrap_or_else(||view!{<p class="quiet">{move||a.s(W::ConstellationPick)}</p>}.into_any())}
            </footer>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn directed_pairs_keep_provenance_but_ignore_missing_self_and_card_links() {
        fn n(id: &str, status: &str, to: Option<&str>) -> serde_json::Value {
            json!({"id":id,"title":id,"parent_id":null,"status":status,"kind":"task","linked_project_id":to})
        }
        let ws: Workspace = serde_json::from_value(json!({"revision":1,"projects":[
            {"id":"p","title":"P","trees":[
                {"id":"pt","title":"first","nodes":[n("a","todo",Some("q")),n("b","doing",Some("q")),
                    n("c","done",Some("gone")),n("d","frozen",Some("p"))],
                    "links":[{"id":"ordinary","source_id":"a","target_id":"b"}]},
                {"id":"st","title":"second","nodes":[n("e","done",Some("q"))]}
            ]},
            {"id":"q","title":"Q","trees":[{"id":"qt","title":"reverse","nodes":[n("f","doing",Some("p"))]}]},
            {"id":"isolated","title":"Isolated","trees":[]}
        ]})).unwrap();
        let map = network(&ws);
        assert_eq!(map.projects.len(), 3);
        assert_eq!(map.projects[0].statuses, [1, 1, 2, 1]);
        assert_eq!(map.links.len(), 2);
        assert_eq!((map.links[0].from, map.links[0].to), (0, 1));
        assert_eq!(
            map.links[0]
                .cards
                .iter()
                .map(|n| (n.card.as_str(), n.tree.as_str()))
                .collect::<Vec<_>>(),
            [("a", "first"), ("b", "first"), ("e", "second")]
        );
        assert_eq!((map.links[1].from, map.links[1].to), (1, 0));
    }

    #[test]
    fn pointer_zoom_keeps_its_world_point() {
        let cam = Camera::default();
        let (x, y) = (241.0, 155.0);
        let zoomed = cam.zoom(1.25, x, y);
        assert_eq!((x - cam.x) / cam.scale, (x - zoomed.x) / zoomed.scale);
        assert_eq!((y - cam.y) / cam.scale, (y - zoomed.y) / zoomed.scale);
    }
}
