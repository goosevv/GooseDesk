//! Device-local layout. Legacy singleton keys remain readable and writable.
//! One batch key per tree makes a group move (or its local undo) a single write.
use super::{MAX_OFFSET, Point};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) fn offset_key(tree: &str, node: &str) -> String {
    format!("goosedesk.canvas.{}:{tree}:{node}", tree.len())
}

pub(crate) fn batch_key(tree: &str) -> String {
    format!("goosedesk.canvas-group.{}:{tree}", tree.len())
}

fn valid(p: Point) -> bool {
    p.0.unsigned_abs() <= MAX_OFFSET as u32 && p.1.unsigned_abs() <= MAX_OFFSET as u32
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Layout {
    offsets: BTreeMap<String, Point>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    previous: BTreeMap<String, Option<Point>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) previous_revision: Option<u64>,
}

impl Layout {
    fn read(store: &web_sys::Storage, tree: &str) -> Option<Self> {
        match store.get_item(&batch_key(tree)).ok()? {
            Some(raw) => {
                let value = serde_json::from_str::<Self>(&raw).ok()?;
                (value.offsets.values().copied().all(valid)
                    && value
                        .previous
                        .iter()
                        .all(|(id, p)| value.offsets.contains_key(id) && p.is_none_or(valid)))
                .then_some(value)
            }
            None => Some(Self::default()),
        }
    }

    pub(crate) fn load(tree: &str) -> Self {
        storage()
            .and_then(|store| Self::read(&store, tree))
            .unwrap_or_default()
    }

    pub(crate) fn offset(&self, tree: &str, id: &str) -> Option<Point> {
        self.offsets.get(id).copied().or_else(|| {
            let raw = crate::setting(&offset_key(tree, id))?;
            let (x, y) = raw.split_once(',')?;
            let value = (x.parse().ok()?, y.parse().ok()?);
            valid(value).then_some(value)
        })
    }

    pub(super) fn can_undo(&self, exists: impl Fn(&str) -> bool) -> bool {
        !self.previous.is_empty() && self.previous.keys().all(|id| exists(id))
    }

    fn save(&self, store: &web_sys::Storage, tree: &str) -> Option<()> {
        let encoded = serde_json::to_string(self).ok()?;
        store.set_item(&batch_key(tree), &encoded).ok()
    }

    /// Offset compensation because the automatic base moved, not a manual
    /// group move. Translate any pre-existing drag Undo coordinates too.
    pub(super) fn rebase_for_recipe(
        tree: &str,
        updates: BTreeMap<String, (Point, Point)>,
        removed: &[&str],
    ) -> bool {
        if updates.is_empty() && removed.is_empty() {
            return true;
        }
        let Some(store) = storage() else {
            return false;
        };
        let Some(mut layout) = Self::read(&store, tree) else {
            return false;
        };
        let mut keep_undo = true;
        for (id, (delta, offset)) in updates {
            if let Some(previous) = layout.previous.get_mut(&id) {
                let point = super::placed(previous.unwrap_or_default(), delta);
                if valid(point) {
                    *previous = Some(point);
                } else {
                    keep_undo = false;
                }
            }
            layout.offsets.insert(id, offset);
        }
        if !keep_undo || removed.iter().any(|id| layout.previous.contains_key(*id)) {
            layout.clear_previous();
        }
        for id in removed {
            layout.offsets.remove(*id);
        }
        layout.save(&store, tree).is_some()
    }

    /// Check the effective origins again so, for instance, a move in a second
    /// GooseDesk window cannot silently overwrite a newer placement.
    pub(super) fn move_cards(
        tree: &str,
        from: &BTreeMap<String, Point>,
        delta: Point,
        workspace_revision: Option<u64>,
    ) -> Option<Self> {
        let store = storage()?;
        let mut layout = Self::read(&store, tree)?;
        let to = from
            .iter()
            .map(|(id, &old)| {
                let current = layout.offset(tree, id);
                let next = (old.0 + delta.0, old.1 + delta.1);
                (current.unwrap_or_default() == old && valid(next)).then_some((
                    id.clone(),
                    current,
                    next,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        if to.len() == 1 {
            let (id, _, next) = &to[0];
            if !layout.offsets.contains_key(id) {
                // Retain installed singleton behavior for non-grouped cards.
                store
                    .set_item(&offset_key(tree, id), &format!("{},{}", next.0, next.1))
                    .ok()?;
                return Some(layout);
            }
            if layout.previous.contains_key(id) {
                // Do not offer undo of a group since changed individually.
                layout.clear_previous();
            }
        } else {
            layout.previous = to.iter().map(|(id, old, _)| (id.clone(), *old)).collect();
            layout.previous_revision = workspace_revision;
        }
        layout
            .offsets
            .extend(to.into_iter().map(|(id, _, p)| (id, p)));
        layout.save(&store, tree)?;
        Some(layout)
    }

    fn clear_previous(&mut self) {
        self.previous.clear();
        self.previous_revision = None;
    }

    pub(super) fn undo(
        tree: &str,
        expected: &Self,
        exists: impl Fn(&str) -> bool,
    ) -> Option<(Self, BTreeMap<String, Point>)> {
        let store = storage()?;
        let mut layout = Self::read(&store, tree)?;
        if layout != *expected || !layout.can_undo(exists) {
            return None;
        }
        let mut restored = BTreeMap::new();
        layout.previous_revision = None;
        for (id, old) in std::mem::take(&mut layout.previous) {
            let value = old.unwrap_or_default();
            // Persist the actual old coordinate, even if a stale singleton
            // value also remains (zero explicitly overrides it).
            layout.offsets.insert(id.clone(), value);
            restored.insert(id, value);
        }
        layout.save(&store, tree)?;
        Some((layout, restored))
    }
}
