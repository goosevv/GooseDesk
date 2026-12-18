//! Atomic replacement and a durable, one-slot recovery copy of device-local history.
use super::{StorageError, Store, Transaction, load, params, transaction, with_revision};
use goosedesk_core::{
    Workspace,
    transfer::{Bundle, Offset, Summary, validate_offsets},
};
use rusqlite::OptionalExtension;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Preview {
    pub base_revision: u64,
    pub current: Summary,
    pub incoming: Summary,
}

#[derive(Debug, Serialize)]
pub struct Recovery {
    pub available: bool,
    pub counts: Option<Summary>,
}

#[derive(Debug, Serialize)]
pub struct Applied {
    pub workspace: Workspace,
    pub positions: Vec<Offset>,
    pub recovery: Recovery,
}

struct Saved {
    workspace: Workspace,
    previous: Option<String>,
    positions: Vec<Offset>,
}

// Additive tables: existing schema-2 installations are not rewritten or bumped.
// Normal edits do not touch this slot. It is not part of the portable file.
pub(super) fn ensure_tables(tx: &Transaction<'_>) -> Result<(), StorageError> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS transfer_recovery (
            singleton INTEGER PRIMARY KEY CHECK(singleton=1),
            snapshot TEXT NOT NULL,
            previous TEXT,
            positions TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS transfer_recovery_baselines (
            project_id TEXT NOT NULL,
            tree_id TEXT NOT NULL,
            snapshot TEXT NOT NULL,
            PRIMARY KEY(project_id, tree_id)
        );
        CREATE TABLE IF NOT EXISTS transfer_recovery_checkpoints (
            id INTEGER PRIMARY KEY,
            project_id TEXT NOT NULL,
            tree_id TEXT NOT NULL,
            node_id TEXT,
            title TEXT NOT NULL,
            created_at TEXT NOT NULL,
            revision INTEGER NOT NULL,
            snapshot TEXT NOT NULL,
            sibling_order TEXT
        );",
    )?;
    Ok(())
}

impl Store {
    pub fn export_transfer(
        &self,
        expected: u64,
        positions: Vec<Offset>,
    ) -> Result<Bundle, StorageError> {
        Ok(Bundle::new(with_revision(&self.0, expected)?, positions)?)
    }

    /// Only summaries cross the preview endpoint. An invalid bundle never writes.
    pub fn preview_transfer(&self, bundle: Bundle) -> Result<Preview, StorageError> {
        let (incoming, _) = bundle.into_parts()?;
        let current = load(&self.0)?;
        Ok(Preview {
            base_revision: current.revision,
            current: Summary::new(&current),
            incoming: Summary::new(&incoming),
        })
    }

    pub fn import_transfer(
        &mut self,
        expected: u64,
        bundle: Bundle,
        current_positions: Vec<Offset>,
    ) -> Result<Applied, StorageError> {
        let (incoming, positions) = bundle.into_parts()?;
        let tx = transaction(&mut self.0)?;
        let before = with_revision(&tx, expected)?;
        validate_offsets(&before, &current_positions)?;
        save_recovery(&tx, &before, &current_positions)?;
        // Imported data contains no local baseline/checkpoint history; none of
        // the destination's old history may attach to incoming ids, even on a
        // re-import of the same stable tree IDs.
        tx.execute_batch("DELETE FROM baselines; DELETE FROM checkpoints;")?;
        let workspace = set_workspace(&tx, &before, incoming, None)?;
        tx.commit()?;
        Ok(applied(workspace, positions, &before))
    }

    pub fn transfer_recovery(&self) -> Result<Recovery, StorageError> {
        let snapshot: Option<String> = self
            .0
            .query_row(
                "SELECT snapshot FROM transfer_recovery WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let counts = snapshot
            .map(|s| serde_json::from_str::<Workspace>(&s).map(|w| Summary::new(&w)))
            .transpose()?;
        Ok(Recovery {
            available: counts.is_some(),
            counts,
        })
    }

    /// The slot swaps with current data, so recovering itself can be reversed.
    /// Both sides (including their full local history) move in one transaction.
    pub fn recover_transfer(
        &mut self,
        expected: u64,
        current_positions: Vec<Offset>,
    ) -> Result<Applied, StorageError> {
        let tx = transaction(&mut self.0)?;
        let before = with_revision(&tx, expected)?;
        validate_offsets(&before, &current_positions)?;
        let saved = read_recovery(&tx)?;
        saved.workspace.validate()?;
        validate_offsets(&saved.workspace, &saved.positions)?;
        stage_recovery_history(&tx)?;
        save_recovery(&tx, &before, &current_positions)?;
        restore_staged_history(&tx)?;
        let workspace = set_workspace(&tx, &before, saved.workspace, saved.previous)?;
        tx.commit()?;
        Ok(applied(workspace, saved.positions, &before))
    }
}

fn applied(workspace: Workspace, positions: Vec<Offset>, prior: &Workspace) -> Applied {
    Applied {
        workspace,
        positions,
        recovery: Recovery {
            available: true,
            counts: Some(Summary::new(prior)),
        },
    }
}

fn read_recovery(tx: &Transaction<'_>) -> Result<Saved, StorageError> {
    let (snapshot, previous, positions) = tx
        .query_row(
            "SELECT snapshot, previous, positions FROM transfer_recovery WHERE singleton=1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, String>(2)?)),
        )
        .optional()?
        .ok_or(StorageError::NoTransferRecovery)?;
    Ok(Saved {
        workspace: serde_json::from_str(&snapshot)?,
        previous,
        positions: serde_json::from_str(&positions)?,
    })
}

fn save_recovery(
    tx: &Transaction<'_>,
    before: &Workspace,
    positions: &[Offset],
) -> Result<(), StorageError> {
    // Capture previous alongside all rows: storage may intentionally retain
    // history of a just-deleted tree so its one-step Undo remains complete.
    tx.execute(
        "INSERT INTO transfer_recovery(singleton,snapshot,previous,positions)
         VALUES(1,?1,(SELECT previous FROM workspace WHERE singleton=1),?2)
         ON CONFLICT(singleton) DO UPDATE SET
            snapshot=excluded.snapshot, previous=excluded.previous, positions=excluded.positions",
        params![
            serde_json::to_string(before)?,
            serde_json::to_string(positions)?
        ],
    )?;
    tx.execute_batch(
        "DELETE FROM transfer_recovery_baselines;
         INSERT INTO transfer_recovery_baselines(project_id,tree_id,snapshot)
           SELECT project_id,tree_id,snapshot FROM baselines;
         DELETE FROM transfer_recovery_checkpoints;
         INSERT INTO transfer_recovery_checkpoints(id,project_id,tree_id,node_id,title,created_at,revision,snapshot,sibling_order)
           SELECT id,project_id,tree_id,node_id,title,created_at,revision,snapshot,sibling_order FROM checkpoints;",
    )?;
    Ok(())
}

fn stage_recovery_history(tx: &Transaction<'_>) -> Result<(), StorageError> {
    // Temporary SQLite tables keep unbounded local history out of Rust memory.
    // Their creation, uses and removal are transactional and private to this connection.
    tx.execute_batch(
        "CREATE TEMP TABLE transfer_swap_baselines AS
           SELECT project_id,tree_id,snapshot FROM transfer_recovery_baselines;
         CREATE TEMP TABLE transfer_swap_checkpoints AS
           SELECT id,project_id,tree_id,node_id,title,created_at,revision,snapshot,sibling_order FROM transfer_recovery_checkpoints;",
    )?;
    Ok(())
}

fn restore_staged_history(tx: &Transaction<'_>) -> Result<(), StorageError> {
    tx.execute_batch(
        "DELETE FROM baselines;
         DELETE FROM checkpoints;
         INSERT INTO baselines(project_id,tree_id,snapshot)
           SELECT project_id,tree_id,snapshot FROM temp.transfer_swap_baselines;
         INSERT INTO checkpoints(id,project_id,tree_id,node_id,title,created_at,revision,snapshot,sibling_order)
           SELECT id,project_id,tree_id,node_id,title,created_at,revision,snapshot,sibling_order FROM temp.transfer_swap_checkpoints;
         DROP TABLE temp.transfer_swap_baselines;
         DROP TABLE temp.transfer_swap_checkpoints;",
    )?;
    Ok(())
}

fn set_workspace(
    tx: &Transaction<'_>,
    before: &Workspace,
    mut next: Workspace,
    previous: Option<String>,
) -> Result<Workspace, StorageError> {
    next.revision = before
        .revision
        .checked_add(1)
        .ok_or(StorageError::RevisionLimit)?;
    tx.execute(
        "UPDATE workspace SET snapshot=?1, previous=?2 WHERE singleton=1",
        params![serde_json::to_string(&next)?, previous],
    )?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_rolls_back_on_storage_failure_and_swaps_complete_history() {
        let mut store = Store::in_memory(true).unwrap();
        let initial = store.workspace().unwrap();
        let project = initial.projects[0].id.as_str();
        let tree = &initial.projects[0].trees[0];
        let positions = vec![Offset {
            tree_id: tree.id.clone(),
            node_id: tree.nodes[0].id.clone(),
            x: 250,
            y: -90,
        }];
        assert!(!store.transfer_recovery().unwrap().available);
        assert!(matches!(
            store.recover_transfer(0, vec![]),
            Err(StorageError::NoTransferRecovery)
        ));
        store.set_baseline(project, &tree.id).unwrap();
        let changed = store
            .mutate_with_checkpoint(0, project, &tree.id, Some(&tree.nodes[0].id), |mut w| {
                w.projects[0].trees[0].nodes[0].notes = "Unpublished local note".into();
                Ok(w)
            })
            .unwrap();
        let original_cp_id = store.checkpoints(project, &tree.id).unwrap()[0].id.clone();
        let portable = store.export_transfer(1, positions.clone()).unwrap();
        let preview = store.preview_transfer(portable.clone()).unwrap();
        assert_eq!(preview.base_revision, 1);
        assert_eq!(preview.current, preview.incoming);
        assert_eq!(store.workspace().unwrap(), changed);
        assert!(!store.transfer_recovery().unwrap().available);

        // Fail the write after backup and old history changes have been staged.
        store
            .0
            .execute_batch(
                "CREATE TEMP TRIGGER transfer_test_fail BEFORE UPDATE ON workspace
             BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;",
            )
            .unwrap();
        assert!(
            store
                .import_transfer(1, portable.clone(), positions.clone())
                .is_err()
        );
        assert_eq!(store.workspace().unwrap(), changed);
        assert!(!store.transfer_recovery().unwrap().available);
        assert_eq!(
            store.checkpoints(project, &tree.id).unwrap()[0].id,
            original_cp_id
        );
        store
            .0
            .execute_batch("DROP TRIGGER transfer_test_fail;")
            .unwrap();

        let imported = store
            .import_transfer(1, portable.clone(), positions.clone())
            .unwrap();
        assert_eq!(imported.workspace.revision, 2);
        assert_eq!(imported.workspace.projects, changed.projects);
        assert_eq!(imported.positions, positions);
        assert_eq!(imported.recovery.counts, Some(Summary::new(&changed)));
        assert!(store.export_data(project, &tree.id).unwrap().1.is_none());
        assert!(store.checkpoints(project, &tree.id).unwrap().is_empty());
        assert!(matches!(store.undo(2), Err(StorageError::NoUndo)));
        assert!(matches!(
            store.recover_transfer(1, positions.clone()),
            Err(StorageError::Conflict)
        ));

        // Failed recovery must roll back the swap and its temporary staging too.
        store
            .0
            .execute_batch(
                "CREATE TEMP TRIGGER transfer_test_fail BEFORE UPDATE ON workspace
             BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;",
            )
            .unwrap();
        assert!(store.recover_transfer(2, positions.clone()).is_err());
        assert!(store.checkpoints(project, &tree.id).unwrap().is_empty());
        store
            .0
            .execute_batch("DROP TRIGGER transfer_test_fail;")
            .unwrap();
        let restored = store.recover_transfer(2, positions.clone()).unwrap();
        assert_eq!(restored.workspace.revision, 3);
        assert_eq!(restored.positions, positions);
        assert_eq!(
            store.export_data(project, &tree.id).unwrap().1.as_ref(),
            Some(tree)
        );
        assert_eq!(
            store.checkpoints(project, &tree.id).unwrap()[0].id,
            original_cp_id
        );
        assert_eq!(store.undo(3).unwrap().projects, initial.projects);
    }
}
