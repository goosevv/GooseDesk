//! SQLite persistence. Mutations and their one-level undo snapshot are atomic.
use goosedesk_core::{ModelError, Tree, Workspace};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::{collections::HashSet, path::Path, time::Duration};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("The workspace was changed. Reload it and try again.")]
    Conflict,
    #[error("There is no previous change to undo.")]
    NoUndo,
    #[error("This checkpoint does not exist.")]
    CheckpointNotFound,
    #[error(
        "The checkpoint cannot be restored: its original parent is missing or a saved node ID belongs to another branch."
    )]
    CheckpointAttachment,
    #[error("Unsupported database schema.")]
    Schema,
    #[error("Revision limit reached.")]
    RevisionLimit,
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub struct Store(Connection);

#[derive(Debug, Serialize)]
pub struct Checkpoint {
    pub id: String,
    pub node_id: Option<String>,
    pub title: String,
    pub created_at: String,
    pub revision: u64,
}

pub const CHECKPOINTS_PER_TREE: usize = 10;

struct SavedCheckpoint {
    project_id: String,
    tree_id: String,
    node_id: Option<String>,
    tree: Tree,
}

impl Store {
    pub fn open(path: impl AsRef<Path>, seed_demo: bool) -> Result<Self, StorageError> {
        Self::initialize(Connection::open(path)?, seed_demo)
    }

    pub fn in_memory(seed_demo: bool) -> Result<Self, StorageError> {
        Self::initialize(Connection::open_in_memory()?, seed_demo)
    }

    fn initialize(mut conn: Connection, seed_demo: bool) -> Result<Self, StorageError> {
        conn.busy_timeout(Duration::from_secs(2))?;
        let tx = transaction(&mut conn)?;
        let version: u32 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > 2 {
            return Err(StorageError::Schema);
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS workspace (
                singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                snapshot TEXT NOT NULL,
                previous TEXT
            );
            CREATE TABLE IF NOT EXISTS baselines (
                project_id TEXT NOT NULL,
                tree_id TEXT NOT NULL,
                snapshot TEXT NOT NULL,
                PRIMARY KEY(project_id, tree_id)
            );
            CREATE TABLE IF NOT EXISTS checkpoints (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_id TEXT NOT NULL,
                tree_id TEXT NOT NULL,
                node_id TEXT,
                title TEXT NOT NULL,
                created_at TEXT NOT NULL,
                revision INTEGER NOT NULL,
                snapshot TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS checkpoint_scope ON checkpoints(project_id, tree_id, id DESC);
            CREATE TABLE IF NOT EXISTS migration_flags (name TEXT PRIMARY KEY);
            PRAGMA user_version = 2;",
        )?;
        let initial = if seed_demo {
            Workspace::demo()
        } else {
            Workspace::default()
        };
        tx.execute(
            "INSERT OR IGNORE INTO workspace(singleton,snapshot) VALUES(1, ?1)",
            [serde_json::to_string(&initial)?],
        )?;
        normalize_seeded_tree_name(&tx)?;
        tx.commit()?;
        load(&conn)?.validate()?;
        Ok(Self(conn))
    }

    /// An existing authoritative workspace snapshot, without migrations or writes.
    pub fn read_workspace(path: impl AsRef<Path>) -> Result<Workspace, StorageError> {
        let connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(Duration::from_secs(2))?;
        let workspace = load(&connection)?;
        workspace.validate()?;
        Ok(workspace)
    }

    pub fn workspace(&self) -> Result<Workspace, StorageError> {
        load(&self.0)
    }

    /// Only a matching current revision may replace the snapshot.
    pub fn replace(&mut self, next: Workspace) -> Result<Workspace, StorageError> {
        self.mutate(next.revision, |_| Ok(next))
    }

    /// Runs the operation within a transaction and fences it by revision.
    pub fn mutate<F>(&mut self, expected: u64, change: F) -> Result<Workspace, StorageError>
    where
        F: FnOnce(Workspace) -> Result<Workspace, ModelError>,
    {
        let tx = transaction(&mut self.0)?;
        let before = with_revision(&tx, expected)?;
        let next = change(before.clone())?;
        let next = commit_change(&tx, &before, next)?;
        tx.commit()?;
        Ok(next)
    }

    /// Pre-AI checkpoint and patch write are part of the same transaction.
    pub fn mutate_with_checkpoint<F>(
        &mut self,
        expected: u64,
        project_id: &str,
        tree_id: &str,
        node_id: Option<&str>,
        change: F,
    ) -> Result<Workspace, StorageError>
    where
        F: FnOnce(Workspace) -> Result<Workspace, ModelError>,
    {
        let tx = transaction(&mut self.0)?;
        let before = with_revision(&tx, expected)?;
        let (_, tree) = before.tree(project_id, tree_id)?;
        let next = change(before.clone())?;
        let tree = node_id
            .map(|id| tree.attached_branch(id))
            .transpose()?
            .unwrap_or_else(|| tree.clone());
        let title = node_id
            .and_then(|id| tree.nodes.iter().find(|n| n.id == id))
            .map_or(&tree.title, |n| &n.title);
        tx.execute(
            "INSERT INTO checkpoints(project_id,tree_id,node_id,title,created_at,revision,snapshot)
            VALUES(?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'),?5,?6)",
            params![
                project_id,
                tree_id,
                node_id,
                title,
                before.revision,
                serde_json::to_string(&tree)?
            ],
        )?;
        tx.execute("DELETE FROM checkpoints WHERE project_id=?1 AND tree_id=?2 AND id NOT IN (
            SELECT id FROM checkpoints WHERE project_id=?1 AND tree_id=?2 ORDER BY id DESC LIMIT ?3)",
            params![project_id, tree_id, CHECKPOINTS_PER_TREE])?;
        let next = commit_change(&tx, &before, next)?;
        tx.commit()?;
        Ok(next)
    }

    pub fn checkpoints(
        &mut self,
        project_id: &str,
        tree_id: &str,
    ) -> Result<Vec<Checkpoint>, StorageError> {
        let tx = self.0.transaction()?;
        load(&tx)?.tree(project_id, tree_id)?;
        let all = {
            let mut stmt = tx.prepare(
                "SELECT id,node_id,title,created_at,revision FROM checkpoints
                WHERE project_id=?1 AND tree_id=?2 ORDER BY id DESC",
            )?;
            stmt.query_map(params![project_id, tree_id], |row| {
                Ok(Checkpoint {
                    id: row.get::<_, i64>(0)?.to_string(),
                    node_id: row.get(1)?,
                    title: row.get(2)?,
                    created_at: row.get(3)?,
                    revision: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?
        };
        tx.commit()?;
        Ok(all)
    }

    /// A consistent read snapshot, with no write.
    pub fn preview_checkpoint(
        &mut self,
        id: &str,
        expected: u64,
    ) -> Result<(Tree, Workspace, String, String), StorageError> {
        let tx = self.0.transaction()?;
        let before = with_revision(&tx, expected)?;
        let saved = load_checkpoint(&tx, id)?;
        let tree = before.tree(&saved.project_id, &saved.tree_id)?.1.clone();
        let next = restore_snapshot(before, &saved)?;
        tx.commit()?;
        Ok((tree, next, saved.project_id, saved.tree_id))
    }

    pub fn restore_checkpoint(
        &mut self,
        id: &str,
        expected: u64,
    ) -> Result<Workspace, StorageError> {
        let tx = transaction(&mut self.0)?;
        let before = with_revision(&tx, expected)?;
        let saved = load_checkpoint(&tx, id)?;
        let next = restore_snapshot(before.clone(), &saved)?;
        if before == next {
            return Err(
                ModelError::Invalid("The checkpoint matches the current workspace".into()).into(),
            );
        }
        let next = commit_change(&tx, &before, next)?;
        tx.commit()?;
        Ok(next)
    }

    pub fn undo(&mut self, expected_revision: u64) -> Result<Workspace, StorageError> {
        let tx = transaction(&mut self.0)?;
        let current = load(&tx)?;
        if current.revision != expected_revision {
            return Err(StorageError::Conflict);
        }
        let previous: Option<String> = tx.query_row(
            "SELECT previous FROM workspace WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        let mut previous: Workspace = serde_json::from_str(&previous.ok_or(StorageError::NoUndo)?)?;
        previous.revision = current
            .revision
            .checked_add(1)
            .ok_or(StorageError::RevisionLimit)?;
        previous.validate()?;
        tx.execute(
            "UPDATE workspace SET snapshot=?1, previous=NULL WHERE singleton=1",
            [serde_json::to_string(&previous)?],
        )?;
        prune_removed_history(&tx, &previous, None)?;
        tx.commit()?;
        Ok(previous)
    }

    pub fn set_baseline(&mut self, project_id: &str, tree_id: &str) -> Result<u64, StorageError> {
        let tx = transaction(&mut self.0)?;
        let ws = load(&tx)?;
        let (_, tree) = ws.tree(project_id, tree_id)?;
        tx.execute(
            "INSERT INTO baselines(project_id,tree_id,snapshot) VALUES(?1,?2,?3)
             ON CONFLICT(project_id,tree_id) DO UPDATE SET snapshot=excluded.snapshot",
            params![project_id, tree_id, serde_json::to_string(tree)?],
        )?;
        tx.commit()?;
        Ok(ws.revision)
    }

    pub fn export_data(
        &mut self,
        project_id: &str,
        tree_id: &str,
    ) -> Result<(Workspace, Option<Tree>), StorageError> {
        let tx = self.0.transaction()?;
        let ws = load(&tx)?;
        ws.tree(project_id, tree_id)?;
        let raw: Option<String> = tx
            .query_row(
                "SELECT snapshot FROM baselines WHERE project_id=?1 AND tree_id=?2",
                params![project_id, tree_id],
                |row| row.get(0),
            )
            .optional()?;
        tx.commit()?;
        let baseline = raw.map(|data| serde_json::from_str(&data)).transpose()?;
        Ok((ws, baseline))
    }
}

const DEMO_PROJECT: &str = "demo-goosetv";
const DEMO_TREE: &str = "demo-roadmap";
const OLD_DEMO_NAME: &str = "Дорожная карта";
const NEW_DEMO_NAME: &str = "Основное дерево";

fn rename_seeded_tree(tree: &mut Tree) -> bool {
    if tree.id == DEMO_TREE && tree.title == OLD_DEMO_NAME {
        tree.title = NEW_DEMO_NAME.into();
        true
    } else {
        false
    }
}

/// Normalize only the shipped demo tree's old default, at most once per database.
/// Keep custom names and revisions, including in the undo record and historical snapshots.
fn normalize_seeded_tree_name(tx: &Transaction<'_>) -> Result<(), StorageError> {
    if tx.execute(
        "INSERT OR IGNORE INTO migration_flags(name) VALUES('demo-main-tree-040')",
        [],
    )? == 0
    {
        return Ok(());
    }
    let (stored, previous): (String, Option<String>) = tx.query_row(
        "SELECT snapshot,previous FROM workspace WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let normalize = |raw: String| -> Result<String, StorageError> {
        if !raw.contains(OLD_DEMO_NAME) {
            return Ok(raw);
        }
        let mut workspace: Workspace = serde_json::from_str(&raw)?;
        if workspace
            .tree_mut(DEMO_PROJECT, DEMO_TREE)
            .is_ok_and(rename_seeded_tree)
        {
            Ok(serde_json::to_string(&workspace)?)
        } else {
            Ok(raw)
        }
    };
    let snapshot = normalize(stored.clone())?;
    let before = previous.clone().map(normalize).transpose()?;
    if snapshot != stored || before != previous {
        tx.execute(
            "UPDATE workspace SET snapshot=?1,previous=?2 WHERE singleton=1",
            params![snapshot, before],
        )?;
    }
    let baseline: Option<String> = tx
        .query_row(
            "SELECT snapshot FROM baselines WHERE project_id=?1 AND tree_id=?2",
            [DEMO_PROJECT, DEMO_TREE],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(raw) = baseline {
        let mut tree: Tree = serde_json::from_str(&raw)?;
        if rename_seeded_tree(&mut tree) {
            tx.execute(
                "UPDATE baselines SET snapshot=?1 WHERE project_id=?2 AND tree_id=?3",
                params![serde_json::to_string(&tree)?, DEMO_PROJECT, DEMO_TREE],
            )?;
        }
    }
    let rows = {
        let mut query = tx.prepare(
            "SELECT id,node_id,snapshot FROM checkpoints WHERE project_id=?1 AND tree_id=?2",
        )?;
        query
            .query_map([DEMO_PROJECT, DEMO_TREE], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
    };
    for (id, node_id, raw) in rows {
        let mut tree: Tree = serde_json::from_str(&raw)?;
        if rename_seeded_tree(&mut tree) {
            tx.execute(
                "UPDATE checkpoints SET snapshot=?1,
                 title=CASE WHEN ?2 IS NULL AND title=?3 THEN ?4 ELSE title END WHERE id=?5",
                params![
                    serde_json::to_string(&tree)?,
                    node_id,
                    OLD_DEMO_NAME,
                    NEW_DEMO_NAME,
                    id
                ],
            )?;
        }
    }
    Ok(())
}

fn with_revision(conn: &Connection, expected: u64) -> Result<Workspace, StorageError> {
    let ws = load(conn)?;
    if ws.revision != expected {
        return Err(StorageError::Conflict);
    }
    Ok(ws)
}

fn commit_change(
    tx: &Transaction<'_>,
    before: &Workspace,
    mut next: Workspace,
) -> Result<Workspace, StorageError> {
    next.revision = before
        .revision
        .checked_add(1)
        .ok_or(StorageError::RevisionLimit)?;
    next.validate()?;
    tx.execute(
        "UPDATE workspace SET snapshot=?1, previous=?2 WHERE singleton=1",
        params![
            serde_json::to_string(&next)?,
            serde_json::to_string(before)?
        ],
    )?;
    prune_removed_history(tx, &next, Some(before))?;
    Ok(next)
}

fn load_checkpoint(conn: &Connection, id: &str) -> Result<SavedCheckpoint, StorageError> {
    let id = id
        .parse::<i64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(StorageError::CheckpointNotFound)?;
    let (project_id, tree_id, node_id, data) = conn
        .query_row(
            "SELECT project_id,tree_id,node_id,snapshot FROM checkpoints WHERE id=?1",
            [id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
        .ok_or(StorageError::CheckpointNotFound)?;
    Ok(SavedCheckpoint {
        project_id,
        tree_id,
        node_id,
        tree: serde_json::from_str(&data)?,
    })
}

fn restore_snapshot(mut ws: Workspace, saved: &SavedCheckpoint) -> Result<Workspace, StorageError> {
    let tree = ws.tree_mut(&saved.project_id, &saved.tree_id)?;
    if let Some(root) = saved.node_id.as_deref() {
        let remove = if tree.nodes.iter().any(|n| n.id == root) {
            tree.branch_ids(root)?
        } else {
            HashSet::new()
        };
        let restored_ids: HashSet<_> = saved.tree.nodes.iter().map(|n| n.id.as_str()).collect();
        let root = saved
            .tree
            .nodes
            .iter()
            .find(|n| n.id == root)
            .ok_or(StorageError::CheckpointAttachment)?;
        if root.parent_id.as_deref().is_some_and(|parent| {
            restored_ids.contains(parent)
                || remove.contains(parent)
                || !tree.nodes.iter().any(|n| n.id == parent)
        }) || tree
            .nodes
            .iter()
            .any(|n| !remove.contains(&n.id) && restored_ids.contains(n.id.as_str()))
        {
            return Err(StorageError::CheckpointAttachment);
        }
        let last = tree.nodes.iter().rposition(|n| remove.contains(&n.id));
        let mut restored = saved.tree.nodes.iter().cloned();
        let mut merged = Vec::with_capacity(tree.nodes.len() + saved.tree.nodes.len());
        for (index, node) in std::mem::take(&mut tree.nodes).into_iter().enumerate() {
            if remove.contains(&node.id) {
                if let Some(next) = restored.next() {
                    merged.push(next);
                }
                if Some(index) == last {
                    merged.extend(&mut restored);
                }
            } else {
                merged.push(node);
            }
        }
        merged.extend(restored);
        tree.nodes = merged;
    } else {
        *tree = saved.tree.clone();
    }
    // Also rejects saved IDs reused in a different project/tree.
    ws.validate()
        .map_err(|_| StorageError::CheckpointAttachment)?;
    Ok(ws)
}

fn transaction(conn: &mut Connection) -> Result<Transaction<'_>, StorageError> {
    Ok(conn.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

fn load(conn: &Connection) -> Result<Workspace, StorageError> {
    let data: String = conn.query_row(
        "SELECT snapshot FROM workspace WHERE singleton=1",
        [],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&data)?)
}

/// Keep a removed tree's history available to the in-place, one-step Undo.
fn prune_removed_history(
    tx: &Transaction<'_>,
    current: &Workspace,
    undo: Option<&Workspace>,
) -> Result<(), StorageError> {
    let active: HashSet<_> = std::iter::once(current)
        .chain(undo)
        .flat_map(|w| &w.projects)
        .flat_map(|p| p.trees.iter().map(|tree| (p.id.as_str(), tree.id.as_str())))
        .collect();
    let mut stmt = tx.prepare(
        "SELECT project_id, tree_id FROM baselines
         UNION SELECT project_id, tree_id FROM checkpoints",
    )?;
    let scopes = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    for (project, tree) in scopes {
        if !active.contains(&(project.as_str(), tree.as_str())) {
            tx.execute(
                "DELETE FROM baselines WHERE project_id=?1 AND tree_id=?2",
                params![project, tree],
            )?;
            tx.execute(
                "DELETE FROM checkpoints WHERE project_id=?1 AND tree_id=?2",
                params![project, tree],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_only_the_original_demo_title_once_and_keeps_history_consistent() {
        let mut store = Store::in_memory(true).unwrap();
        let mut old = store.workspace().unwrap();
        old.projects[0].id = DEMO_PROJECT.into();
        old.projects[0].trees[0].id = DEMO_TREE.into();
        old.projects[0].trees[0].title = OLD_DEMO_NAME.into();
        old.projects[0].trees.push(Tree {
            id: "hand-named-tree".into(),
            title: OLD_DEMO_NAME.into(),
            nodes: Vec::new(),
        });
        store.replace(old).unwrap();
        store.set_baseline(DEMO_PROJECT, DEMO_TREE).unwrap();
        store
            .mutate_with_checkpoint(1, DEMO_PROJECT, DEMO_TREE, None, |mut ws| {
                ws.projects[0].trees[0].nodes[0].notes = "kept".into();
                Ok(ws)
            })
            .unwrap();
        let before = store.workspace().unwrap();
        let tx = transaction(&mut store.0).unwrap();
        tx.execute(
            "DELETE FROM migration_flags WHERE name='demo-main-tree-040'",
            [],
        )
        .unwrap();
        normalize_seeded_tree_name(&tx).unwrap();
        tx.commit().unwrap();
        let current = store.workspace().unwrap();
        assert_eq!(current.revision, before.revision);
        assert_eq!(
            current.projects[0].trees[0].nodes,
            before.projects[0].trees[0].nodes
        );
        assert_eq!(current.projects[0].trees[0].title, NEW_DEMO_NAME);
        assert_eq!(current.projects[0].trees[1].title, OLD_DEMO_NAME);
        assert_eq!(
            store
                .export_data(DEMO_PROJECT, DEMO_TREE)
                .unwrap()
                .1
                .unwrap()
                .title,
            NEW_DEMO_NAME
        );
        assert_eq!(
            store.checkpoints(DEMO_PROJECT, DEMO_TREE).unwrap()[0].title,
            NEW_DEMO_NAME
        );
        let id = store.checkpoints(DEMO_PROJECT, DEMO_TREE).unwrap()[0]
            .id
            .clone();
        let (_, preview, _, _) = store.preview_checkpoint(&id, 2).unwrap();
        assert_eq!(preview.projects[0].trees[0].title, NEW_DEMO_NAME);
        let mut undone = store.undo(2).unwrap();
        assert_eq!(undone.projects[0].trees[0].title, NEW_DEMO_NAME);
        undone.projects[0].trees[0].title = OLD_DEMO_NAME.into();
        store.replace(undone).unwrap();
        let tx = transaction(&mut store.0).unwrap();
        normalize_seeded_tree_name(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(
            store.workspace().unwrap().projects[0].trees[0].title,
            OLD_DEMO_NAME
        );
    }

    #[test]
    fn replacement_is_fenced_and_undo_is_monotonic() {
        let mut store = Store::in_memory(true).unwrap();
        let before = store.workspace().unwrap();
        let mut after = before.clone();
        after.projects[0].title = "Робоча мапа".into();
        assert_eq!(store.replace(after).unwrap().revision, 1);
        assert!(matches!(
            store.replace(before.clone()),
            Err(StorageError::Conflict)
        ));
        assert!(matches!(store.undo(0), Err(StorageError::Conflict)));
        let mut undo = store.undo(1).unwrap();
        assert_eq!(undo.revision, 2);
        undo.revision = 0;
        assert_eq!(undo, before);
        assert!(matches!(store.undo(2), Err(StorageError::NoUndo)));
    }

    #[test]
    fn baseline_is_not_changed_on_edit() {
        let mut store = Store::in_memory(true).unwrap();
        store
            .set_baseline("demo-launch", "demo-launch-plan")
            .unwrap();
        let mut ws = store.workspace().unwrap();
        ws.projects[0].trees[0].title = "Roadmap".into();
        store.replace(ws).unwrap();
        let (now, baseline) = store
            .export_data("demo-launch", "demo-launch-plan")
            .unwrap();
        assert_eq!(now.projects[0].trees[0].title, "Roadmap");
        assert_eq!(baseline.unwrap().title, "План запуска");
    }

    #[test]
    fn demo_seeding_is_first_open_only_and_preserves_legacy_history() {
        let path = std::env::temp_dir().join(format!(
            "goosedesk-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = Store::open(&path, false).unwrap();
        assert_eq!(store.workspace().unwrap(), Workspace::default());
        drop(store);
        let mut store = Store::open(&path, true).unwrap();
        assert_eq!(store.workspace().unwrap(), Workspace::default());

        let mut old = Workspace::demo();
        old.projects.truncate(1);
        old.projects[0].id = DEMO_PROJECT.into();
        old.projects[0].title = "Раніше збережений проєкт".into();
        old.projects[0].trees[0].id = DEMO_TREE.into();
        old.projects[0].trees[0].title = NEW_DEMO_NAME.into();
        let baseline = store.replace(old).unwrap();
        store.set_baseline(DEMO_PROJECT, DEMO_TREE).unwrap();
        let expected = store
            .mutate_with_checkpoint(1, DEMO_PROJECT, DEMO_TREE, None, |mut ws| {
                ws.projects[0].trees[0].nodes[0].notes = "Моя збережена нотатка".into();
                Ok(ws)
            })
            .unwrap();
        let checkpoint_id = store.checkpoints(DEMO_PROJECT, DEMO_TREE).unwrap()[0]
            .id
            .clone();
        drop(store);

        let mut reopened = Store::open(&path, true).unwrap();
        assert_eq!(reopened.workspace().unwrap(), expected);
        assert_eq!(
            reopened.export_data(DEMO_PROJECT, DEMO_TREE).unwrap().1,
            Some(baseline.projects[0].trees[0].clone())
        );
        assert_eq!(
            reopened
                .preview_checkpoint(&checkpoint_id, 2)
                .unwrap()
                .1
                .projects,
            baseline.projects
        );
        assert_eq!(reopened.undo(2).unwrap().projects, baseline.projects);
        drop(reopened);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn deleting_project_undo_restores_history_and_prunes_only_after_undo_expires() {
        let mut store = Store::in_memory(true).unwrap();
        let start = store.workspace().unwrap();
        let (p, t) = (&start.projects[0].id, &start.projects[0].trees[0].id);
        let (other_p, other_t) = (&start.projects[1].id, &start.projects[1].trees[0].id);
        store.set_baseline(p, t).unwrap();
        store.set_baseline(other_p, other_t).unwrap();
        let expected = store
            .mutate_with_checkpoint(0, p, t, None, |mut ws| {
                ws.projects[0].trees[0].nodes[0].notes = "Моя нотатка".into();
                Ok(ws)
            })
            .unwrap();
        let checkpoint = store.checkpoints(p, t).unwrap()[0].id.clone();
        let mut deleting = expected.clone();
        deleting.projects.remove(0);
        let deleted = store.replace(deleting).unwrap();
        assert!(store.export_data(p, t).is_err());
        assert!(store.checkpoints(p, t).is_err());
        assert!(matches!(store.undo(1), Err(StorageError::Conflict)));
        assert_eq!(deleted.projects, expected.projects[1..]);
        let restored = store.undo(2).unwrap();
        assert_eq!(restored.revision, 3);
        assert_eq!(restored.projects, expected.projects);
        assert_eq!(
            store.export_data(p, t).unwrap().1,
            Some(start.projects[0].trees[0].clone())
        );
        assert_eq!(store.checkpoints(p, t).unwrap()[0].id, checkpoint);

        let mut deleting_again = restored;
        deleting_again.projects.remove(0);
        let mut saved = store.replace(deleting_again).unwrap();
        saved.projects[0].title = "Kept, edited".into();
        store.replace(saved).unwrap();
        let removed: u32 = store
            .0
            .query_row(
                "SELECT COUNT(*) FROM (
                SELECT project_id FROM baselines UNION ALL SELECT project_id FROM checkpoints
            ) WHERE project_id=?1",
                [p],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(removed, 0);
        assert!(store.export_data(other_p, other_t).unwrap().1.is_some());
    }
    #[test]
    fn checkpoint_cap_and_guarded_attachment() {
        let mut store = Store::in_memory(true).unwrap();
        for revision in 0..12 {
            store
                .mutate_with_checkpoint(
                    revision,
                    "demo-launch",
                    "demo-launch-plan",
                    Some("demo-landing"),
                    |mut ws| {
                        ws.projects[0].trees[0].nodes[1].title = format!("Лендинг {revision}");
                        Ok(ws)
                    },
                )
                .unwrap();
        }
        let history = store
            .checkpoints("demo-launch", "demo-launch-plan")
            .unwrap();
        assert_eq!(history.len(), CHECKPOINTS_PER_TREE);
        assert_eq!(history[0].revision, 11);
        assert_eq!(history.last().unwrap().revision, 2);
        let new_id = &history[0].id;

        let mut change = store.workspace().unwrap();
        let tree = &mut change.projects[0].trees[0];
        tree.nodes.retain(|n| n.id != "demo-launch-root");
        for node in &mut tree.nodes {
            if node.parent_id.as_deref() == Some("demo-launch-root") {
                node.parent_id = None;
            }
        }
        let after = store.replace(change).unwrap();
        assert!(matches!(
            store.restore_checkpoint(new_id, 13),
            Err(StorageError::CheckpointAttachment)
        ));
        assert_eq!(store.workspace().unwrap(), after);
    }
}
