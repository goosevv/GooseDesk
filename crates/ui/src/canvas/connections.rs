//! Visible edges share the card coordinate system. Supplementary links are a
//! rendering affordance only and never participate in hierarchy or layout.
use super::{CanvasInput, Point, curve, link_bend};
use crate::{
    App,
    model::{CardLink, Place},
};
use leptos::prelude::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
struct End {
    id: String,
    base: Point,
    width: i32,
}

impl End {
    fn from(p: &Place) -> Self {
        Self {
            id: p.node.id.clone(),
            base: (p.x, p.y),
            width: p.width,
        }
    }
    fn positioned(&self, input: CanvasInput) -> (i32, i32, i32) {
        let (x, y) = input.point(&self.id, self.base);
        (x, y, self.width)
    }
}

pub(super) struct Edge {
    source: End,
    target: End,
    status: &'static str,
    additional: bool,
}

fn status_code(code: &str) -> &'static str {
    match code {
        "todo" => "todo",
        "doing" => "doing",
        "frozen" => "frozen",
        _ => "done",
    }
}

pub(super) fn collect(positions: &[Place], links: &[CardLink]) -> Vec<Edge> {
    let visible: HashMap<_, _> = positions.iter().map(|p| (p.node.id.as_str(), p)).collect();
    let edge = |source: &Place, target: &Place, additional| Edge {
        source: End::from(source),
        target: End::from(target),
        status: status_code(&target.node.status),
        additional,
    };
    let mut edges = Vec::with_capacity(positions.len() + links.len());
    // Draw supplementary edges first. A folded source or destination is simply hidden.
    edges.extend(links.iter().filter_map(|link| {
        let source = visible.get(link.source_id.as_str())?;
        let target = visible.get(link.target_id.as_str())?;
        Some(edge(source, target, true))
    }));
    edges.extend(positions.iter().filter_map(|target| {
        let source = visible.get(target.node.parent_id.as_deref()?)?;
        Some(edge(source, target, false))
    }));
    edges
}

/// Four absolute control/anchor points, reused by native canvas PNG export.
pub(crate) fn supplementary_curve(
    (sx, sy, sw): (i32, i32, i32),
    (tx, ty, tw): (i32, i32, i32),
) -> [Point; 4] {
    // Approach the arrow from outside the destination. Vertically aligned
    // cards have a small outward arc rather than a line behind the cards.
    if sx + sw + 12 < tx {
        let from = sx + sw;
        let to = tx - 5;
        let bend = link_bend(from, to);
        [(from, sy), (from + bend, sy), (to - bend, ty), (to, ty)]
    } else if tx + tw + 12 < sx {
        let right = tx + tw + 5;
        let bend = link_bend(sx, right);
        [(sx, sy), (sx - bend, sy), (right + bend, ty), (right, ty)]
    } else {
        let from = sx + sw;
        let to = tx + tw + 5;
        let side = from.max(to) + 40;
        [(from, sy), (side, sy), (side, ty), (to, ty)]
    }
}

fn supplementary(from: (i32, i32, i32), to: (i32, i32, i32)) -> String {
    let [(x, y), (cx, cy), (dx, dy), (ex, ey)] = supplementary_curve(from, to);
    format!("M {x} {y} C {cx} {cy}, {dx} {dy}, {ex} {ey}")
}

/// Map the selected card to the destination IDs of its visible parent edges.
fn route_to_root(parents: &HashMap<String, String>, selected: &str) -> HashSet<String> {
    let mut route = HashSet::new();
    let mut child = selected;
    while let Some(parent) = parents.get(child) {
        if !route.insert(child.to_owned()) {
            // A malformed cycle is not a route. The domain also rejects cycles.
            return HashSet::new();
        }
        child = parent;
    }
    route
}

pub(super) fn render(a: App, input: CanvasInput, edges: Vec<Edge>) -> impl IntoView {
    let parents = StoredValue::new(
        edges
            .iter()
            .filter(|edge| !edge.additional)
            .map(|edge| (edge.target.id.clone(), edge.source.id.clone()))
            .collect(),
    );
    let route = Memo::new(move |_| {
        if input.marks_count() > 0 || a.preview.with(Option::is_some) {
            return HashSet::new();
        }
        a.node
            .with(|node| parents.with_value(|links| route_to_root(links, node)))
    });
    view! {
        <defs>
            <marker id="goosedesk-supplementary-arrow" viewBox="0 0 8 8" refX="7" refY="4"
                markerWidth="5" markerHeight="5" orient="auto">
                <path d="M1 1L7 4L1 7Z" class="supplementary-arrow"/>
            </marker>
        </defs>
        {edges.into_iter().map(|edge|{
            let target_id=edge.target.id.clone();
            let source_id=edge.source.id.clone();
            let active=target_id.clone();
            let additional=edge.additional;
            view!{
                <path class="connection" class:supplementary-connection=additional
                    class:atlas-route=move||!additional && route.with(|path|path.contains(&active))
                    data-edge-type=if additional{"supplementary"}else{"parent"}
                    data-edge-source=source_id data-edge-target=target_id
                    data-edge-status=edge.status
                    marker-end=additional.then_some("url(#goosedesk-supplementary-arrow)")
                    d=move||{
                        let source = edge.source.positioned(input);
                        let target = edge.target.positioned(input);
                        if additional {
                            supplementary(source, target)
                        } else {
                            curve((source.0+source.2,source.1+1),(target.0,target.1+1))
                        }
                    }/>
            }
        }).collect_view()}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_route_covers_ancestors_but_not_siblings_or_other_trees() {
        let parents = HashMap::from([
            ("branch".into(), "root".into()),
            ("leaf".into(), "branch".into()),
            ("sibling".into(), "root".into()),
            ("other_leaf".into(), "other_root".into()),
        ]);
        assert_eq!(
            route_to_root(&parents, "leaf"),
            HashSet::from(["leaf".into(), "branch".into()])
        );
        assert_eq!(
            route_to_root(&parents, "other_leaf"),
            HashSet::from(["other_leaf".into()])
        );
        for no_route in ["root", "unknown", ""] {
            assert!(route_to_root(&parents, no_route).is_empty());
        }
    }

    #[test]
    fn malformed_routes_stop_at_cycles() {
        let parents = HashMap::from([("a".into(), "b".into()), ("b".into(), "a".into())]);
        assert!(route_to_root(&parents, "a").is_empty());
    }

    #[test]
    fn supplementary_curves_end_outside_the_target() {
        assert!(supplementary((30, 20, 100), (240, 70, 100)).ends_with("235 70"));
        assert!(supplementary((240, 20, 100), (30, 70, 100)).ends_with("135 70"));
        assert!(supplementary((30, 20, 100), (30, 70, 100)).contains("175 20, 175 70, 135 70"));
    }
}
