use crate::domain::journal::{JournalStore, OperationRecord, OperationState, RunRecord};
use crate::domain::planner::{PlannedItem, PlannedStatus};
use crate::domain::{DirRef, EntryRef, FileRef, StorageGateway};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ExecutionProgress {
    pub done_items: usize,
    pub total_items: usize,
    pub current_file_name: Option<String>,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Debug, Clone)]
pub struct ExecutionReport {
    pub run_id: String,
    pub done: usize,
    pub failed: Vec<(String, String)>,
    pub skipped: usize,
    pub cancelled: bool,
    pub destination_name: String,
    pub destination_path: String,
}

pub struct OrganizeExecutor<'a> {
    gateway: &'a dyn StorageGateway,
    journal: &'a dyn JournalStore,
    destination_root: DirRef,
}

impl<'a> OrganizeExecutor<'a> {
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

    pub fn execute(
        &self,
        run_id: &str,
        items: &[PlannedItem],
        options_snapshot: &str,
        cancel_flag: &AtomicBool,
        on_progress: &mut dyn FnMut(ExecutionProgress),
    ) -> Result<ExecutionReport, String> {
        let runnable: Vec<&PlannedItem> = items
            .iter()
            .filter(|i| i.selected && i.status == PlannedStatus::Ready)
            .collect();
        let runnable_ids: HashSet<&str> = runnable.iter().map(|i| i.id.as_str()).collect();
        let now = chrono::Utc::now().timestamp_millis();

        self.journal.create_run(&RunRecord {
            id: run_id.to_string(),
            started_at: now,
            finished_at: None,
            options_snapshot: options_snapshot.to_string(),
            total_items: runnable.len(),
            undone: false,
            destination_id: self.destination_root.id.clone(),
            destination_name: self.destination_root.name.clone(),
        })?;

        let existing_ops = self.journal.operations_of(run_id)?;
        let mut ops_index: HashMap<String, Vec<OperationRecord>> = HashMap::new();
        for op in existing_ops {
            ops_index.entry(op.item_id.clone()).or_default().push(op);
        }

        // Resume hygiene: close any stale non-final ops from an interrupted earlier attempt.
        let non_final_to_close: Vec<OperationRecord> = ops_index
            .values()
            .flatten()
            .filter(|op| runnable_ids.contains(op.item_id.as_str()) && op.state.is_non_final())
            .cloned()
            .collect();
        for mut op in non_final_to_close {
            op.state = OperationState::Failed;
            op.failure_reason = Some("interrupted before completion".to_string());
            self.update_op(&mut ops_index, op)?;
        }

        // Journal non-runnable items as SKIPPED (once).
        for item in items {
            if !runnable_ids.contains(item.id.as_str()) && !ops_index.contains_key(&item.id) {
                self.insert_op(
                    &mut ops_index,
                    OperationRecord {
                        id: Uuid::new_v4().to_string(),
                        run_id: run_id.to_string(),
                        item_id: item.id.clone(),
                        source_parent_id: item.scanned.file.parent_id.clone(),
                        source_parent_name: item.scanned.parent_dir.name.clone(),
                        source_file_id: item.scanned.file.id.clone(),
                        file_name: item.scanned.file.name.clone(),
                        final_name: item.target_file_name.clone(),
                        destination_parent_id: self.destination_root.id.clone(),
                        destination_segments: item.target_segments.clone(),
                        state: OperationState::Skipped,
                        bytes_total: item.scanned.file.size,
                        bytes_done: 0,
                        is_companion: false,
                        is_poster: false,
                        failure_reason: item.skip_reason.clone(),
                        created_dirs: Vec::new(),
                        cross_volume: item.cross_volume,
                    },
                )?;
            }
        }

        let done_ops_by_item: HashMap<String, Vec<OperationRecord>> = ops_index
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    v.iter()
                        .filter(|o| o.state == OperationState::Done)
                        .cloned()
                        .collect(),
                )
            })
            .collect();

        let bytes_total: u64 = runnable.iter().map(|i| i.size_bytes()).sum();
        let mut bytes_done = 0u64;
        let mut done = 0usize;
        let skipped = items.len().saturating_sub(runnable.len());
        let mut failed: Vec<(String, String)> = Vec::new();
        let mut dir_cache: HashMap<String, DirRef> = HashMap::new();
        let mut cancelled = false;

        for (index, item) in runnable.iter().enumerate() {
            if cancel_flag.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            on_progress(ExecutionProgress {
                done_items: index,
                total_items: runnable.len(),
                current_file_name: Some(item.scanned.file.name.clone()),
                bytes_done,
                bytes_total,
            });
            let done_for_item = done_ops_by_item
                .get(&item.id)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);
            match self.execute_item(run_id, item, &mut dir_cache, done_for_item, &mut ops_index) {
                Ok(()) => {
                    done += 1;
                    bytes_done += item.size_bytes();
                }
                Err(reason) => {
                    failed.push((item.scanned.file.name.clone(), reason.clone()));
                    let _ = self.mark_item_failed(run_id, item, &reason, &mut ops_index);
                }
            }
        }

        if !cancelled {
            self.journal
                .mark_run_finished(run_id, chrono::Utc::now().timestamp_millis())?;
        }
        on_progress(ExecutionProgress {
            done_items: done,
            total_items: runnable.len(),
            current_file_name: None,
            bytes_done,
            bytes_total,
        });

        Ok(ExecutionReport {
            run_id: run_id.to_string(),
            done,
            failed,
            skipped,
            cancelled,
            destination_name: self.destination_root.name.clone(),
            destination_path: self.destination_root.id.clone(),
        })
    }

    fn execute_item(
        &self,
        run_id: &str,
        item: &PlannedItem,
        dir_cache: &mut HashMap<String, DirRef>,
        done_ops: &[OperationRecord],
        ops_index: &mut HashMap<String, Vec<OperationRecord>>,
    ) -> Result<(), String> {
        let mut created_dirs = Vec::new();
        let target_dir = self.ensure_dirs(&item.target_segments, dir_cache, Some(&mut created_dirs))?;
        if !Self::is_already_done(done_ops, &item.scanned.file, false) {
            self.move_one(
                &item.scanned.file,
                item,
                &target_dir,
                run_id,
                &created_dirs,
                false,
                ops_index,
            )?;
        }
        for companion in &item.companions {
            if !Self::is_already_done(done_ops, companion, true) {
                self.move_one(
                    companion,
                    item,
                    &target_dir,
                    run_id,
                    &created_dirs,
                    true,
                    ops_index,
                )?;
            }
        }
        Ok(())
    }

    fn is_already_done(done_ops: &[OperationRecord], file: &FileRef, is_companion: bool) -> bool {
        done_ops.iter().any(|op| {
            op.is_companion == is_companion
                && (op.source_file_id == file.id
                    || (op.source_file_id.is_empty() && op.file_name == file.name))
        })
    }

    fn mark_item_failed(
        &self,
        run_id: &str,
        item: &PlannedItem,
        reason: &str,
        ops_index: &mut HashMap<String, Vec<OperationRecord>>,
    ) -> Result<(), String> {
        let ops = ops_index.get(&item.id).cloned().unwrap_or_default();
        let unfinished: Vec<OperationRecord> = ops
            .iter()
            .filter(|o| o.state != OperationState::Done && o.state != OperationState::Failed)
            .cloned()
            .collect();
        if unfinished.is_empty() && !ops.iter().any(|o| !o.is_companion) {
            self.insert_op(
                ops_index,
                OperationRecord {
                    id: Uuid::new_v4().to_string(),
                    run_id: run_id.to_string(),
                    item_id: item.id.clone(),
                    source_parent_id: item.scanned.file.parent_id.clone(),
                    source_parent_name: item.scanned.parent_dir.name.clone(),
                    source_file_id: item.scanned.file.id.clone(),
                    file_name: item.scanned.file.name.clone(),
                    final_name: item.target_file_name.clone(),
                    destination_parent_id: self.destination_root.id.clone(),
                    destination_segments: item.target_segments.clone(),
                    state: OperationState::Failed,
                    bytes_total: item.scanned.file.size,
                    bytes_done: 0,
                    is_companion: false,
                    is_poster: false,
                    failure_reason: Some(reason.to_string()),
                    created_dirs: Vec::new(),
                    cross_volume: item.cross_volume,
                },
            )?;
        } else {
            for mut op in unfinished {
                op.state = OperationState::Failed;
                op.failure_reason = Some(reason.to_string());
                self.update_op(ops_index, op)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn move_one(
        &self,
        file: &FileRef,
        item: &PlannedItem,
        target_dir: &DirRef,
        run_id: &str,
        created_dirs: &[String],
        is_companion: bool,
        ops_index: &mut HashMap<String, Vec<OperationRecord>>,
    ) -> Result<(), String> {
        let final_name = if is_companion {
            file.name.clone()
        } else {
            item.target_file_name.clone()
        };
        let mut op = OperationRecord {
            id: Uuid::new_v4().to_string(),
            run_id: run_id.to_string(),
            item_id: item.id.clone(),
            source_parent_id: file.parent_id.clone(),
            source_parent_name: item.scanned.parent_dir.name.clone(),
            source_file_id: file.id.clone(),
            file_name: file.name.clone(),
            final_name: final_name.clone(),
            destination_parent_id: target_dir.id.clone(),
            destination_segments: item.target_segments.clone(),
            state: OperationState::Pending,
            bytes_total: file.size,
            bytes_done: 0,
            is_companion,
            is_poster: false,
            failure_reason: None,
            created_dirs: created_dirs.to_vec(),
            cross_volume: item.cross_volume,
        };
        self.insert_op(ops_index, op.clone())?;
        op.state = OperationState::DirsReady;
        self.update_op(ops_index, op.clone())?;

        if item.cross_volume {
            op.state = OperationState::Copying;
            self.update_op(ops_index, op.clone())?;
            let mut copied_bytes = 0u64;
            self.gateway
                .copy_verified(file, target_dir, &final_name, &mut |b| copied_bytes = b)?;
            op.bytes_done = copied_bytes;
            op.state = OperationState::Verified;
            self.update_op(ops_index, op.clone())?;
            self.gateway.delete_entry(&EntryRef::File(file.clone()))?;
        } else {
            op.state = OperationState::Moving;
            self.update_op(ops_index, op.clone())?;
            if final_name == file.name {
                self.gateway
                    .move_file(file, &item.scanned.parent_dir, target_dir)?;
            } else {
                self.gateway
                    .copy_verified(file, target_dir, &final_name, &mut |_| {})?;
                self.gateway.delete_entry(&EntryRef::File(file.clone()))?;
            }
            op.state = OperationState::Verified;
            self.update_op(ops_index, op.clone())?;
        }

        op.state = OperationState::Done;
        op.bytes_done = file.size;
        self.update_op(ops_index, op)?;
        Ok(())
    }

    fn insert_op(
        &self,
        ops_index: &mut HashMap<String, Vec<OperationRecord>>,
        op: OperationRecord,
    ) -> Result<(), String> {
        self.journal.insert_operation(&op)?;
        ops_index.entry(op.item_id.clone()).or_default().push(op);
        Ok(())
    }

    fn update_op(
        &self,
        ops_index: &mut HashMap<String, Vec<OperationRecord>>,
        op: OperationRecord,
    ) -> Result<(), String> {
        self.journal.update_operation(&op)?;
        let rows = ops_index.entry(op.item_id.clone()).or_default();
        if let Some(pos) = rows.iter().position(|r| r.id == op.id) {
            rows[pos] = op;
        } else {
            rows.push(op);
        }
        Ok(())
    }

    pub fn resolve_dirs(
        &self,
        segments: &[String],
        cache: &mut HashMap<String, DirRef>,
    ) -> Result<Option<DirRef>, String> {
        let mut current = self.destination_root.clone();
        let mut path = String::new();
        for segment in segments {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(segment);
            if let Some(cached) = cache.get(&path) {
                current = cached.clone();
            } else {
                match self.gateway.find_child_dir(&current, segment, true)? {
                    Some(found) => {
                        cache.insert(path.clone(), found.clone());
                        current = found;
                    }
                    None => return Ok(None),
                }
            }
        }
        Ok(Some(current))
    }

    pub fn ensure_dirs(
        &self,
        segments: &[String],
        cache: &mut HashMap<String, DirRef>,
        mut created_dirs: Option<&mut Vec<String>>,
    ) -> Result<DirRef, String> {
        let mut current = self.destination_root.clone();
        let mut path = String::new();
        for segment in segments {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(segment);
            if let Some(cached) = cache.get(&path) {
                current = cached.clone();
                continue;
            }
            let next = match self.gateway.find_child_dir(&current, segment, true)? {
                Some(existing) => existing,
                None => {
                    if let Some(ref mut list) = created_dirs {
                        list.push(path.clone());
                    }
                    self.gateway.create_dir(&current, segment)?
                }
            };
            cache.insert(path.clone(), next.clone());
            current = next;
        }
        Ok(current)
    }
}
