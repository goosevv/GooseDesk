//! A device-local shelf, deliberately separate from workspace transfers, exports and Undo.
//! Saving takes a snapshot of *one* branch at the exact revision the person saw.
use super::{StorageError, Store, transaction, with_revision};
use goosedesk_core::{
    ModelError, Tree,
    branch_recipe::{BranchRecipe, RecipeLink, RecipeNode},
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;
use std::collections::HashMap;

const MAX_TEMPLATES: u32 = 64;
const MAX_SHELF_BYTES: u64 = 8 * 1024 * 1024;
pub(super) fn ensure_table(tx: &Transaction<'_>) -> Result<(), StorageError> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS branch_templates_v1 (
        id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL COLLATE NOCASE UNIQUE,
        recipe TEXT NOT NULL, cards INTEGER NOT NULL);",
    )?;
    Ok(())
}

#[derive(Serialize)]
pub struct TemplateSummary {
    pub id: i64,
    pub name: String,
    pub cards: usize,
}
#[derive(Serialize)]
pub struct TemplateDetail {
    pub id: i64,
    pub name: String,
    pub recipe: BranchRecipe,
}

fn invalid(detail: &str) -> StorageError {
    ModelError::Invalid(detail.into()).into()
}
fn name(raw: &str) -> Result<&str, StorageError> {
    let n = raw.trim();
    if n.is_empty() || n.chars().count() > 80 || n.chars().any(char::is_control) {
        return Err(invalid(
            "Use a single-line template name of 1–80 characters",
        ));
    }
    Ok(n)
}

fn snapshot(tree: &Tree, root: &str) -> Result<BranchRecipe, StorageError> {
    let mut children = HashMap::<&str, Vec<usize>>::new();
    for (i, node) in tree.nodes.iter().enumerate() {
        if let Some(parent) = node.parent_id.as_deref() {
            children.entry(parent).or_default().push(i);
        }
    }
    let index = tree
        .nodes
        .iter()
        .position(|n| n.id == root)
        .ok_or(ModelError::NodeNotFound)?;
    let mut nodes = vec![];
    let mut indices = HashMap::<&str, usize>::new();
    let mut stack = vec![(index, None)];
    while let Some((i, parent)) = stack.pop() {
        let n = &tree.nodes[i];
        let here = nodes.len();
        if indices.insert(n.id.as_str(), here).is_some() {
            return Err(invalid("Invalid template hierarchy"));
        }
        nodes.push(RecipeNode {
            parent,
            title: n.title.clone(),
            kind: n.kind,
            notes: n.notes.clone(),
        });
        if let Some(kids) = children.get(n.id.as_str()) {
            stack.extend(kids.iter().rev().map(|&child| (child, Some(here))));
        }
    }
    let links = tree
        .links
        .iter()
        .filter_map(|e| {
            Some(RecipeLink {
                source: *indices.get(e.source_id.as_str())?,
                target: *indices.get(e.target_id.as_str())?,
            })
        })
        .collect();
    let recipe = BranchRecipe { nodes, links };
    recipe.validate()?;
    Ok(recipe)
}

impl Store {
    pub fn save_template(
        &mut self,
        revision: u64,
        p: &str,
        t: &str,
        root: &str,
        raw_name: &str,
    ) -> Result<TemplateSummary, StorageError> {
        let name = name(raw_name)?.to_owned();
        let tx = transaction(&mut self.0)?;
        let ws = with_revision(&tx, revision)?;
        let (_, tree) = ws.tree(p, t)?;
        let recipe = snapshot(tree, root)?;
        let cards = recipe.nodes.len();
        let json = serde_json::to_string(&recipe)?;
        let (count,size):(u32,u64)=tx.query_row("SELECT count(*),coalesce(sum(length(cast(recipe AS BLOB))),0) FROM branch_templates_v1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if count >= MAX_TEMPLATES || size + json.len() as u64 > MAX_SHELF_BYTES {
            return Err(invalid(
                "The local template shelf is full. Remove a template and try again.",
            ));
        }
        if tx.execute(
            "INSERT OR IGNORE INTO branch_templates_v1(name,recipe,cards) VALUES (?1,?2,?3)",
            params![name, json, cards],
        )? != 1
        {
            return Err(invalid("A template with this name already exists"));
        }
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(TemplateSummary { id, name, cards })
    }
    pub fn list_templates(&self) -> Result<Vec<TemplateSummary>, StorageError> {
        let mut stmt = self
            .0
            .prepare("SELECT id,name,cards FROM branch_templates_v1 ORDER BY id DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(TemplateSummary {
                id: r.get(0)?,
                name: r.get(1)?,
                cards: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
    pub fn get_template(&self, id: i64) -> Result<Option<TemplateDetail>, StorageError> {
        let row: Option<(String, String)> = self
            .0
            .query_row(
                "SELECT name,recipe FROM branch_templates_v1 WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(name, json)| {
            let recipe: BranchRecipe = serde_json::from_str(&json)?;
            recipe.validate()?;
            Ok(TemplateDetail { id, name, recipe })
        })
        .transpose()
    }
    pub fn delete_template(&mut self, id: i64) -> Result<bool, StorageError> {
        Ok(self
            .0
            .execute("DELETE FROM branch_templates_v1 WHERE id=?1", [id])?
            == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use goosedesk_core::{
        Status, Workspace,
        branch_recipe::{InsertRecipe, apply_recipe},
    };

    // Source order intentionally puts children before their parent. The shelf
    // must preserve sibling order while encoding parent-before-child indices.
    fn fixture() -> Workspace {
        serde_json::from_value(serde_json::json!({
        "revision":0,"projects":[{"id":"p","title":"Fixture","trees":[
          {"id":"tree","title":"Source","nodes":[
            {"id":"s","parent_id":"root","title":"First","kind":"idea","status":"done","notes":"Unicode: гілка"},
            {"id":"outside","parent_id":null,"title":"Outside","kind":"task","status":"todo","notes":"OUTSIDE TEXT"},
            {"id":"root","parent_id":null,"title":"QA","kind":"milestone","status":"frozen","next_step":"PRIVATE NEXT STEP",
             "comments":[{"id":"comment","text":"COMMENT EXCLUDED"}],"linked_project_id":"p2"},
            {"id":"b","parent_id":"root","title":"Second","kind":"task","status":"doing"}],
           "links":[{"id":"e","source_id":"s","target_id":"b"},{"id":"external","source_id":"outside","target_id":"s"}]}]},
          {"id":"p2","title":"Destination","trees":[{"id":"empty","title":"New","nodes":[]}]}]
    })).unwrap()
    }
    #[test]
    fn scoped_snapshot_omits_external_data_and_capturing_does_not_mutate_workspace() {
        let mut store = Store::in_memory(false).unwrap();
        let before = store.replace(fixture()).unwrap();
        let item = store
            .save_template(before.revision, "p", "tree", "root", "  Regresión  ")
            .unwrap();
        assert_eq!(item.name, "Regresión");
        assert_eq!(item.cards, 3);
        assert_eq!(store.workspace().unwrap(), before);
        let detail = store.get_template(item.id).unwrap().unwrap();
        assert_eq!(
            detail
                .recipe
                .nodes
                .iter()
                .map(|r| (r.parent, r.title.as_str()))
                .collect::<Vec<_>>(),
            vec![(None, "QA"), (Some(0), "First"), (Some(0), "Second")]
        );
        assert_eq!(
            detail.recipe.links,
            vec![RecipeLink {
                source: 1,
                target: 2
            }]
        );
        let raw = serde_json::to_string(&detail.recipe).unwrap();
        for field in [
            "outside",
            "OUTSIDE TEXT",
            "comment",
            "PRIVATE NEXT STEP",
            "linked_project",
            "p2",
            "status",
            "external",
        ] {
            assert!(!raw.contains(field), "{field}");
        }
        assert!(raw.contains("гілка"));
        assert_eq!(detail.recipe.nodes[1].kind.as_str(), "idea");
        assert!(
            store
                .save_template(before.revision - 1, "p", "tree", "root", "X")
                .is_err()
        );
        assert!(
            store
                .save_template(before.revision, "p", "tree", "root", "Regresión")
                .is_err()
        );
        assert!(
            store
                .save_template(before.revision, "p", "tree", "missing", "Y")
                .is_err()
        );
        assert_eq!(store.list_templates().unwrap().len(), 1);
        let undone = store.undo(before.revision).unwrap();
        assert!(undone.projects.is_empty()); // original Undo was left intact
        assert_eq!(
            store.get_template(item.id).unwrap().unwrap().recipe,
            detail.recipe
        );
    }
    #[test]
    fn persisted_shelf_inserts_into_another_project_and_one_undo_restores_it() {
        let path = std::env::temp_dir().join(format!(
            "goosedesk-template-test-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (rev, id) = {
            let mut store = Store::open(&path, false).unwrap();
            let before = store.replace(fixture()).unwrap();
            let item = store
                .save_template(before.revision, "p", "tree", "root", "Release")
                .unwrap();
            (before.revision, item.id)
        };
        {
            let mut store = Store::open(&path, false).unwrap();
            let recipe = store.get_template(id).unwrap().unwrap().recipe;
            let req = InsertRecipe {
                base_revision: rev,
                project_id: "p2".into(),
                tree_id: "empty".into(),
                parent_id: None,
                recipe,
            };
            let after = store
                .mutate(rev, |mut ws| {
                    apply_recipe(&mut ws, &req)?;
                    Ok(ws)
                })
                .unwrap();
            let (_, tree) = after.tree("p2", "empty").unwrap();
            assert_eq!(tree.nodes.len(), 3);
            assert!(tree.nodes.iter().all(|n| n.status == Status::Todo
                && n.comments.is_empty()
                && n.linked_project_id.is_none()));
            assert_eq!(tree.links.len(), 1);
            assert_eq!(tree.links[0].source_id, tree.nodes[1].id);
            assert_eq!(tree.links[0].target_id, tree.nodes[2].id);
            let undone = store.undo(after.revision).unwrap();
            assert!(undone.tree("p2", "empty").unwrap().1.nodes.is_empty());
            assert!(store.delete_template(id).unwrap());
            assert!(!store.delete_template(id).unwrap());
            assert!(store.list_templates().unwrap().is_empty());
        }
        std::fs::remove_file(path).unwrap();
    }
}
