use crate::domain::executor::OrganizeExecutor;
use crate::domain::journal::{JournalStore, OperationRecord, OperationState};
use crate::domain::{DirRef, EntryRef, FileRef, StorageGateway};
use std::collections::{BTreeSet, HashMap};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct UndoReport {
    pub run_id: String,
    pub moved_back: usize,
    pub problems: Vec<String>,
    pub removed_dirs: usize,
}

pub struct UndoExecutor<'a> {
    gateway: &'a dyn StorageGateway,
    journal: &'a dyn JournalStore,
    destination_root: DirRef,
}

impl<'a> UndoExecutor<'a> {
    pub fn new(
        gateway: &'a dyn StorageGateway,
        journal: &'a dyn JournalStore,
        destination_root: DirRef,
    ) -> Self {
        Self {
            gateway,
            journal,
            destination_root,
        }
    }

    pub fn undo(&self, run_id: &str) -> Result<UndoReport, String> {
        let Some(run) = self.journal.run(run_id)? else {
            return Ok(UndoReport {
                run_id: run_id.to_string(),
                moved_back: 0,
                problems: vec!["run not found".to_string()],
                removed_dirs: 0,
            });
        };
        if run.undone {
            return Ok(UndoReport {
                run_id: run_id.to_string(),
                moved_back: 0,
                problems: vec!["run already undone".to_string()],
                removed_dirs: 0,
            });
        }

        let ops: Vec<OperationRecord> = self
            .journal
            .operations_of(run_id)?
            .into_iter()
            .filter(|o| o.state == OperationState::Done)
            .collect();

        let mut problems = Vec::new();
        // Sort deepest first, with path tiebreak (review H1).
        let mut created_dirs: BTreeSet<(std::cmp::Reverse<usize>, String)> = BTreeSet::new();
        let executor = OrganizeExecutor::new(self.gateway, self.journal, self.destination_root.clone());
        let mut dir_cache = HashMap::new();
        let mut moved_back = 0usize;

        for op in ops.iter().rev() {
            if op.is_poster {
                continue;
            }
            for d in &op.created_dirs {
                created_dirs.insert((std::cmp::Reverse(d.matches('/').count()), d.clone()));
            }
            if self.undo_operation(op, &executor, &mut dir_cache, &mut problems) {
                moved_back += 1;
            }
        }

        for op in ops.iter().filter(|o| o.is_poster) {
            for d in &op.created_dirs {
                created_dirs.insert((std::cmp::Reverse(d.matches('/').count()), d.clone()));
            }
            self.undo_poster(op, &executor, &mut dir_cache, &mut problems);
        }

        let removed_dirs = self.remove_empty_created_dirs(&created_dirs, &mut problems);
        if problems.is_empty() {
            self.journal.mark_run_undone(run_id)?;
        }

        Ok(UndoReport {
            run_id: run_id.to_string(),
            moved_back,
            problems,
            removed_dirs,
        })
    }

    fn undo_operation(
        &self,
        op: &OperationRecord,
        executor: &OrganizeExecutor<'_>,
        dir_cache: &mut HashMap<String, DirRef>,
        problems: &mut Vec<String>,
    ) -> bool {
        let located = match self.locate_moved_file(op, executor, dir_cache, problems) {
            Some(l) => l,
            None => return false,
        };
        match self.move_back(op, &located.0, &located.1, problems) {
            Ok(true) => {
                let mut updated = op.clone();
                updated.state = OperationState::Undone;
                if let Err(e) = self.journal.update_operation(&updated) {
                    problems.push(format!("{}: {e}", op.final_name));
                    return false;
                }
                true
            }
            Ok(false) => false,
            Err(e) => {
                problems.push(format!("{}: {e}", op.final_name));
                false
            }
        }
    }

    fn undo_poster(
        &self,
        op: &OperationRecord,
        executor: &OrganizeExecutor<'_>,
        dir_cache: &mut HashMap<String, DirRef>,
        problems: &mut Vec<String>,
    ) {
        let res: Result<(), String> = (|| {
            if let Some(folder) = executor.resolve_dirs(&op.destination_segments, dir_cache)? {
                let children = self.gateway.list_children(&folder)?;
                if let Some(poster) = children
                    .into_iter()
                    .find(|c| !c.is_directory && c.entry.name() == op.final_name)
                {
                    self.gateway.delete_entry(&poster.entry)?;
                }
            }
            let mut updated = op.clone();
            updated.state = OperationState::Undone;
            self.journal.update_operation(&updated)?;
            Ok(())
        })();
        if let Err(e) = res {
            problems.push(format!("{}: {e}", op.final_name));
        }
    }

    fn locate_moved_file(
        &self,
        op: &OperationRecord,
        executor: &OrganizeExecutor<'_>,
        dir_cache: &mut HashMap<String, DirRef>,
        problems: &mut Vec<String>,
    ) -> Option<(FileRef, DirRef)> {
        let current_dir = match executor.resolve_dirs(&op.destination_segments, dir_cache) {
            Ok(Some(d)) => d,
            Ok(None) => {
                problems.push(format!("{}: destination folder is gone", op.final_name));
                return None;
            }
            Err(e) => {
                problems.push(format!("{}: {e}", op.final_name));
                return None;
            }
        };
        let children = match self.gateway.list_children(&current_dir) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!("{}: {e}", op.final_name));
                return None;
            }
        };
        let file = children.into_iter().find_map(|c| {
            if !c.is_directory && c.entry.name() == op.final_name {
                match c.entry {
                    EntryRef::File(f) => Some(f),
                    _ => None,
                }
            } else {
                None
            }
        });
        match file {
            Some(f) => Some((f, current_dir)),
            None => {
                problems.push(format!("{}: file no longer in destination", op.final_name));
                None
            }
        }
    }

    fn move_back(
        &self,
        op: &OperationRecord,
        file: &FileRef,
        current_dir: &DirRef,
        problems: &mut Vec<String>,
    ) -> Result<bool, String> {
        let original_parent = DirRef {
            id: op.source_parent_id.clone(),
            name: op.source_parent_name.clone(),
        };
        let live_parent = if self.gateway.is_valid_dir(&original_parent) {
            Some(original_parent)
        } else {
            self.gateway.recreate_dir(&original_parent)
        };
        let Some(live_parent) = live_parent else {
            problems.push(format!("{}: original folder is gone", op.final_name));
            return Ok(false);
        };
        let name_taken = self
            .gateway
            .list_children(&live_parent)?
            .iter()
            .any(|c| !c.is_directory && c.entry.name() == op.file_name);
        if name_taken {
            problems.push(format!("{}: original name is occupied", op.final_name));
            return Ok(false);
        }
        let same_vol = self.gateway.volume_id_of(&EntryRef::File(file.clone()))?
            == self
                .gateway
                .volume_id_of(&EntryRef::Dir(live_parent.clone()))?;
        if same_vol && op.final_name == op.file_name {
            self.gateway.move_file(file, current_dir, &live_parent)?;
        } else {
            self.gateway
                .copy_verified(file, &live_parent, &op.file_name, &mut |_| {})?;
            self.gateway.delete_entry(&EntryRef::File(file.clone()))?;
        }
        Ok(true)
    }

    fn remove_empty_created_dirs(
        &self,
        created_dirs: &BTreeSet<(std::cmp::Reverse<usize>, String)>,
        problems: &mut Vec<String>,
    ) -> usize {
        let mut removed = 0usize;
        for (_, dir_path) in created_dirs {
            let res: Result<bool, String> = (|| {
                let Some(dir) = self.resolve_from_destination(dir_path)? else {
                    return Ok(false);
                };
                if self.gateway.list_children(&dir)?.is_empty() {
                    self.gateway.delete_entry(&EntryRef::Dir(dir))?;
                    Ok(true)
                } else {
                    Ok(false)
                }
            })();
            match res {
                Ok(true) => removed += 1,
                Ok(false) => {}
                Err(e) => problems.push(format!("dir {dir_path}: {e}")),
            }
        }
        removed
    }

    fn resolve_from_destination(&self, dir_path: &str) -> Result<Option<DirRef>, String> {
        let mut current = self.destination_root.clone();
        for segment in dir_path.split('/') {
            match self.gateway.find_child_dir(&current, segment, true)? {
                Some(next) => current = next,
                None => return Ok(None),
            }
        }
        Ok(Some(current))
    }
}
