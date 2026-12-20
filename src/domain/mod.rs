pub mod executor;
pub mod journal;
pub mod naming;
pub mod planner;
pub mod scan_rules;
#[cfg(test)]
mod tests;
pub mod undo;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DirRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FileRef {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub last_modified: i64,
    pub parent_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryRef {
    Dir(DirRef),
    File(FileRef),
}

impl EntryRef {
    pub fn id(&self) -> &str {
        match self {
            EntryRef::Dir(d) => &d.id,
            EntryRef::File(f) => &f.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            EntryRef::Dir(d) => &d.name,
            EntryRef::File(f) => &f.name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryInfo {
    pub entry: EntryRef,
    pub is_directory: bool,
    pub size: u64,
    pub last_modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedFile {
    pub file: FileRef,
    pub parent_dir: DirRef,
    pub ancestors: Vec<String>,
    pub siblings: Vec<FileRef>,
    pub source_volume: String,
    pub location_in_destination: Option<Vec<String>>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum ScanEvent {
    Progress(usize),
    Found(ScannedFile),
    Skipped { name: String, reason: String },
    Failed { name: String, reason: String },
}

/// Abstract storage port so the domain executor/undo can run against both
/// real Windows/OS paths and in-memory test gateways.
pub trait StorageGateway: Send + Sync {
    fn list_children(&self, dir: &DirRef) -> Result<Vec<EntryInfo>, String>;
    fn find_child_dir(
        &self,
        parent: &DirRef,
        name: &str,
        ignore_case: bool,
    ) -> Result<Option<DirRef>, String>;
    fn create_dir(&self, parent: &DirRef, name: &str) -> Result<DirRef, String>;
    fn move_file(&self, file: &FileRef, from_dir: &DirRef, to_dir: &DirRef) -> Result<FileRef, String>;
    fn copy_verified(
        &self,
        file: &FileRef,
        to_dir: &DirRef,
        target_name: &str,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<FileRef, String>;
    fn create_file(&self, dir: &DirRef, name: &str, content: &[u8]) -> Result<FileRef, String>;
    fn delete_entry(&self, entry: &EntryRef) -> Result<(), String>;
    fn volume_id_of(&self, entry: &EntryRef) -> Result<String, String>;
    fn free_bytes(&self, dir: &DirRef) -> Result<u64, String>;
    fn is_valid_dir(&self, dir: &DirRef) -> bool;
    fn recreate_dir(&self, dir: &DirRef) -> Option<DirRef>;
}
