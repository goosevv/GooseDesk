//! Keep existing visible anchors fixed when inserting or undoing a recipe.
//! Automatic graph coordinates can shift when leaf rows change. Only adjust
//! the underlying offsets; don't auto-arrange or rewrite existing links.
use super::{
    Layout, MAX_OFFSET, Point, base_layout, placed,
    placement::{Card, Placement},
};
use crate::{Tree, model::hide_folded};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) fn preserve(
    before: &Tree,
    after: &Tree,
    old_folds: &[String],
    new_folds: &[String],
    added: &[String],
) -> bool {
    let layout = Layout::load(&before.id);
    let mut old = before.clone();
    let mut new = after.clone();
    hide_folded(&mut old, old_folds);
    hide_folded(&mut new, new_folds);
    let old_places = base_layout(&old);
    let new_places = base_layout(&new);
    let old_base: HashMap<_, _> = old_places
        .iter()
        .map(|p| (p.node.id.as_str(), (p.x, p.y)))
        .collect();
    let added: HashSet<_> = added.iter().map(String::as_str).collect();
    let mut obstacles = Vec::with_capacity(new.nodes.len());
    let mut updates = BTreeMap::new();
    let mut complete = true;
    for card in new_places
        .iter()
        .filter(|p| !added.contains(p.node.id.as_str()))
    {
        let id = &card.node.id;
        let old_offset = layout.offset(&before.id, id).unwrap_or_default();
        let base = (card.x, card.y);
        let (delta, offset) = old_base
            .get(id.as_str())
            .map_or(((0, 0), old_offset), |&(x, y)| {
                let delta = (x - card.x, y - card.y);
                let next = placed(old_offset, delta);
                let bounded = bound(next);
                complete &= next == bounded;
                (delta, bounded)
            });
        if offset != old_offset {
            updates.insert(id.clone(), (delta, offset));
        }
        obstacles.push(obstacle(card.width, placed(base, offset)));
    }
    for card in new_places
        .iter()
        .filter(|p| added.contains(p.node.id.as_str()))
    {
        let base = (card.x, card.y);
        let move_card = Card {
            anchor: base,
            width: card.width,
            half_height: 40,
        };
        let anchor = Placement::new(base, MAX_OFFSET, move_card, obstacles.clone()).nearest(base);
        complete &= anchor.is_some();
        let anchor = anchor.unwrap_or(base);
        let offset = (anchor.0 - card.x, anchor.1 - card.y);
        if offset != (0, 0) {
            updates.insert(card.node.id.clone(), ((0, 0), offset));
        }
        obstacles.push(obstacle(card.width, anchor));
    }
    let retained: HashSet<_> = after.nodes.iter().map(|n| n.id.as_str()).collect();
    let removed: Vec<_> = before
        .nodes
        .iter()
        .filter(|n| !retained.contains(n.id.as_str()))
        .map(|n| n.id.as_str())
        .collect();
    Layout::rebase_for_recipe(&after.id, updates, &removed) && complete
}

fn bound(offset: Point) -> Point {
    (
        offset.0.clamp(-MAX_OFFSET, MAX_OFFSET),
        offset.1.clamp(-MAX_OFFSET, MAX_OFFSET),
    )
}

fn obstacle(width: i32, anchor: Point) -> Card {
    Card {
        anchor,
        width,
        half_height: 52,
    }
}
