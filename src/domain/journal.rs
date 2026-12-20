use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OperationState {
    Pending,
    DirsReady,
    Moving,
    Copying,
    Verified,
    Done,
    Failed,
    Skipped,
    Undone,
}

impl OperationState {
    pub fn is_non_final(self) -> bool {
        matches!(
            self,
            Self::Pending | Self::DirsReady | Self::Moving | Self::Copying | Self::Verified
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::DirsReady => "DIRS_READY",
            Self::Moving => "MOVING",
            Self::Copying => "COPYING",
            Self::Verified => "VERIFIED",
            Self::Done => "DONE",
            Self::Failed => "FAILED",
            Self::Skipped => "SKIPPED",
            Self::Undone => "UNDONE",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "PENDING" => Self::Pending,
            "DIRS_READY" => Self::DirsReady,
            "MOVING" => Self::Moving,
            "COPYING" => Self::Copying,
            "VERIFIED" => Self::Verified,
            "DONE" => Self::Done,
            "FAILED" => Self::Failed,
            "SKIPPED" => Self::Skipped,
            "UNDONE" => Self::Undone,
            _ => Self::Failed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationRecord {
    pub id: String,
    pub run_id: String,
    pub item_id: String,
    pub source_parent_id: String,
    pub source_parent_name: String,
    pub source_file_id: String,
    pub file_name: String,
    pub final_name: String,
    pub destination_parent_id: String,
    pub destination_segments: Vec<String>,
    pub state: OperationState,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub is_companion: bool,
    pub is_poster: bool,
    pub failure_reason: Option<String>,
    pub created_dirs: Vec<String>,
    pub cross_volume: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub options_snapshot: String,
    pub total_items: usize,
    pub undone: bool,
    pub destination_id: String,
    pub destination_name: String,
}

pub const INTERRUPTED_REASON: &str = "interrupted";

pub trait JournalStore: Send + Sync {
    fn create_run(&self, run: &RunRecord) -> Result<(), String>;
    fn insert_operation(&self, op: &OperationRecord) -> Result<(), String>;
    fn update_operation(&self, op: &OperationRecord) -> Result<(), String>;
    fn operations_of(&self, run_id: &str) -> Result<Vec<OperationRecord>, String>;
    fn run(&self, id: &str) -> Result<Option<RunRecord>, String>;
    fn recent_runs(&self, limit: usize) -> Result<Vec<RunRecord>, String>;
    fn mark_run_finished(&self, run_id: &str, finished_at: i64) -> Result<(), String>;
    fn mark_run_undone(&self, run_id: &str) -> Result<(), String>;
    fn unfinished_runs(&self) -> Result<Vec<RunRecord>, String>;
}

pub fn close_interrupted_run(
    journal: &dyn JournalStore,
    run_id: &str,
    finished_at: i64,
) -> Result<(), String> {
    let ops = journal.operations_of(run_id)?;
    for mut op in ops {
        if op.state.is_non_final() {
            op.state = OperationState::Failed;
            op.failure_reason = Some(INTERRUPTED_REASON.to_string());
            journal.update_operation(&op)?;
        }
    }
    journal.mark_run_finished(run_id, finished_at)
}

#[allow(dead_code)]
#[derive(Default)]
pub struct InMemoryJournalStore {
    runs: Mutex<HashMap<String, RunRecord>>,
    ops: Mutex<Vec<OperationRecord>>,
}

impl JournalStore for InMemoryJournalStore {
    fn create_run(&self, run: &RunRecord) -> Result<(), String> {
        self.runs
            .lock()
            .unwrap()
            .entry(run.id.clone())
            .or_insert_with(|| run.clone());
        Ok(())
    }

    fn insert_operation(&self, op: &OperationRecord) -> Result<(), String> {
        self.ops.lock().unwrap().push(op.clone());
        Ok(())
    }

    fn update_operation(&self, op: &OperationRecord) -> Result<(), String> {
        let mut ops = self.ops.lock().unwrap();
        if let Some(pos) = ops.iter().position(|o| o.id == op.id) {
            ops[pos] = op.clone();
        } else {
            ops.push(op.clone());
        }
        Ok(())
    }

    fn operations_of(&self, run_id: &str) -> Result<Vec<OperationRecord>, String> {
        Ok(self
            .ops
            .lock()
            .unwrap()
            .iter()
            .filter(|o| o.run_id == run_id)
            .cloned()
            .collect())
    }

    fn run(&self, id: &str) -> Result<Option<RunRecord>, String> {
        Ok(self.runs.lock().unwrap().get(id).cloned())
    }

    fn recent_runs(&self, limit: usize) -> Result<Vec<RunRecord>, String> {
        let mut list: Vec<RunRecord> = self.runs.lock().unwrap().values().cloned().collect();
        list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        list.truncate(limit);
        Ok(list)
    }

    fn mark_run_finished(&self, run_id: &str, finished_at: i64) -> Result<(), String> {
        if let Some(r) = self.runs.lock().unwrap().get_mut(run_id) {
            r.finished_at = Some(finished_at);
        }
        Ok(())
    }

    fn mark_run_undone(&self, run_id: &str) -> Result<(), String> {
        if let Some(r) = self.runs.lock().unwrap().get_mut(run_id) {
            r.undone = true;
        }
        Ok(())
    }

    fn unfinished_runs(&self) -> Result<Vec<RunRecord>, String> {
        Ok(self
            .runs
            .lock()
            .unwrap()
            .values()
            .filter(|r| r.finished_at.is_none())
            .cloned()
            .collect())
    }
}
