use crate::domain::{DirRef, EntryInfo, EntryRef, FileRef, ScannedFile, StorageGateway};
use sha2::{Digest, Sha256};
use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

pub const PART_SUFFIX: &str = ".cinesort-part";
const BUFFER_SIZE: usize = 256 * 1024;

#[derive(Debug, Default)]
pub struct SourceScanOutput {
    pub found: Vec<ScannedFile>,
    pub scanned_entries: usize,
    pub skipped: usize,
    pub failed: usize,
    pub issues: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct DesktopStorageGateway;

impl DesktopStorageGateway {
    pub fn new() -> Self {
        Self
    }

    #[allow(dead_code)]
    pub fn scan_source(
        &self,
        root: &Path,
        recursive: bool,
        max_depth: usize,
        exclude: &HashSet<PathBuf>,
    ) -> Result<SourceScanOutput, String> {
        self.scan_source_cancellable(root, recursive, max_depth, exclude, &AtomicBool::new(false))
    }

    pub fn scan_source_cancellable(
        &self,
        root: &Path,
        recursive: bool,
        max_depth: usize,
        exclude: &HashSet<PathBuf>,
        cancel_flag: &AtomicBool,
    ) -> Result<SourceScanOutput, String> {
        if !root.is_dir() {
            return Err(format!("not a directory: {}", root.display()));
        }
        let mut out = SourceScanOutput::default();
        let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
        queue.push_back((root.to_path_buf(), 0));
        let mut dir_order: Vec<PathBuf> = Vec::new();
        let mut files_by_dir: std::collections::HashMap<PathBuf, Vec<PathBuf>> =
            std::collections::HashMap::new();

        while let Some((dir, depth)) = queue.pop_front() {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err("Scan cancelled".to_string());
            }
            if !files_by_dir.contains_key(&dir) {
                files_by_dir.insert(dir.clone(), Vec::new());
                dir_order.push(dir.clone());
            }
            let read_dir = match fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(e) => {
                    out.failed += 1;
                    if out.issues.len() < 20 {
                        out.issues.push(format!("{} — {e}", dir.display()));
                    }
                    continue;
                }
            };
            let mut entries: Vec<PathBuf> = Vec::new();
            for entry in read_dir {
                match entry {
                    Ok(e) => entries.push(e.path()),
                    Err(e) => {
                        out.failed += 1;
                        if out.issues.len() < 20 {
                            out.issues.push(format!("{} — {e}", dir.display()));
                        }
                    }
                }
            }
            entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
            for child in entries {
                out.scanned_entries += 1;
                let meta = match fs::symlink_metadata(&child) {
                    Ok(m) => m,
                    Err(_) => {
                        out.skipped += 1;
                        continue;
                    }
                };
                // Avoid symlink loops
                if meta.file_type().is_symlink() {
                    out.skipped += 1;
                    continue;
                }
                if meta.is_dir() {
                    if is_excluded(&child, exclude) {
                        continue;
                    }
                    if recursive && depth + 1 <= max_depth {
                        queue.push_back((child, depth + 1));
                    }
                } else if meta.is_file() {
                    if let Some(list) = files_by_dir.get_mut(&dir) {
                        list.push(child);
                    }
                }
            }
        }

        let volume = volume_id_for_path(root);
        for dir_path in dir_order {
            let Some(file_paths) = files_by_dir.get(&dir_path) else {
                continue;
            };
            if file_paths.is_empty() {
                continue;
            }
            let siblings: Vec<FileRef> = file_paths.iter().map(|p| file_ref_of(p)).collect();
            let ancestors = ancestors_of(root, &dir_path);
            let parent_ref = dir_ref_of(&dir_path);
            for file_path in file_paths {
                let file = file_ref_of(file_path);
                let other_siblings: Vec<FileRef> = siblings
                    .iter()
                    .filter(|s| s.id != file.id)
                    .cloned()
                    .collect();
                out.found.push(ScannedFile {
                    file,
                    parent_dir: parent_ref.clone(),
                    ancestors: ancestors.clone(),
                    siblings: other_siblings,
                    source_volume: volume.clone(),
                    location_in_destination: None,
                });
            }
        }

        Ok(out)
    }

    pub fn copy_verified_path(
        &self,
        source: &Path,
        target: &Path,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        if target.exists() {
            return Err(format!("destination already exists: {}", target.display()));
        }
        let source_size = fs::metadata(source)
            .map_err(|e| format!("cannot stat source {}: {e}", source.display()))?
            .len();
        let partial_name = format!(
            "{}{PART_SUFFIX}",
            target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
        );
        let partial = target.with_file_name(partial_name);
        let _ = fs::remove_file(&partial);

        let result: Result<(), String> = (|| {
            let mut input =
                File::open(source).map_err(|e| format!("open source failed: {e}"))?;
            let mut output =
                File::create(&partial).map_err(|e| format!("create partial failed: {e}"))?;
            let mut source_hasher = Sha256::new();
            let mut buf = vec![0u8; BUFFER_SIZE];
            let mut copied = 0u64;
            loop {
                let read = input
                    .read(&mut buf)
                    .map_err(|e| format!("read source failed: {e}"))?;
                if read == 0 {
                    break;
                }
                output
                    .write_all(&buf[..read])
                    .map_err(|e| format!("write partial failed: {e}"))?;
                source_hasher.update(&buf[..read]);
                copied += read as u64;
                on_progress(copied);
            }
            output
                .sync_all()
                .map_err(|e| format!("sync partial failed: {e}"))?;
            drop(output);

            if copied != source_size {
                return Err(format!(
                    "size mismatch: copied {copied} of {source_size} bytes"
                ));
            }
            let written_size = fs::metadata(&partial)
                .map_err(|e| format!("stat partial failed: {e}"))?
                .len();
            if written_size != source_size {
                return Err(format!(
                    "size mismatch on disk: wrote {written_size} of {source_size} bytes"
                ));
            }

            let copied_hash = sha256_of_file(&partial)?;
            let expected_hash = source_hasher.finalize();
            if copied_hash.as_slice() != expected_hash.as_slice() {
                return Err("content SHA-256 mismatch: copied bytes are corrupt".to_string());
            }

            fs::rename(&partial, target).map_err(|e| format!("finalize rename failed: {e}"))?;
            Ok(())
        })();

        if result.is_err() {
            let _ = fs::remove_file(&partial);
        }
        result
    }
}

impl StorageGateway for DesktopStorageGateway {
    fn list_children(&self, dir: &DirRef) -> Result<Vec<EntryInfo>, String> {
        let path = Path::new(&dir.id);
        if !path.is_dir() {
            return Ok(Vec::new());
        }
        let mut children = Vec::new();
        let read_dir = fs::read_dir(path).map_err(|e| e.to_string())?;
        for entry in read_dir.flatten() {
            let p = entry.path();
            let is_dir = p.is_dir();
            let (size, last_modified) = if is_dir {
                (0, 0)
            } else {
                (size_or_zero(&p), last_modified_or_zero(&p))
            };
            let entry_ref = if is_dir {
                EntryRef::Dir(dir_ref_of(&p))
            } else {
                EntryRef::File(file_ref_of(&p))
            };
            children.push(EntryInfo {
                entry: entry_ref,
                is_directory: is_dir,
                size,
                last_modified,
            });
        }
        children.sort_by(|a, b| a.entry.name().cmp(b.entry.name()));
        Ok(children)
    }

    fn find_child_dir(
        &self,
        parent: &DirRef,
        name: &str,
        ignore_case: bool,
    ) -> Result<Option<DirRef>, String> {
        let path = Path::new(&parent.id);
        if !path.is_dir() {
            return Ok(None);
        }
        let read_dir = fs::read_dir(path).map_err(|e| e.to_string())?;
        for entry in read_dir.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let child_name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let matches = if ignore_case {
                child_name.eq_ignore_ascii_case(name)
            } else {
                child_name == name
            };
            if matches {
                return Ok(Some(dir_ref_of(&p)));
            }
        }
        Ok(None)
    }

    fn create_dir(&self, parent: &DirRef, name: &str) -> Result<DirRef, String> {
        let target = Path::new(&parent.id).join(name);
        if target.is_file() {
            return Err(format!("a file with that name exists: {}", target.display()));
        }
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        Ok(dir_ref_of(&target))
    }

    fn move_file(
        &self,
        file: &FileRef,
        _from_dir: &DirRef,
        to_dir: &DirRef,
    ) -> Result<FileRef, String> {
        let source = Path::new(&file.id);
        let target_dir = Path::new(&to_dir.id);
        if !source.is_file() {
            return Err(format!("source is not a file: {}", source.display()));
        }
        if volume_id_for_path(source) != volume_id_for_path(target_dir) {
            return Err("cross-volume move requires verified copy".to_string());
        }
        fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
        let target = target_dir.join(&file.name);
        if target.exists() {
            return Err(format!("destination already exists: {}", target.display()));
        }
        match fs::rename(source, &target) {
            Ok(()) => Ok(file_ref_of(&target)),
            Err(_) => {
                // Fallback if rename fails on weird mount/junction
                self.copy_verified_path(source, &target, &mut |_| {})?;
                fs::remove_file(source).map_err(|e| e.to_string())?;
                Ok(file_ref_of(&target))
            }
        }
    }

    fn copy_verified(
        &self,
        file: &FileRef,
        to_dir: &DirRef,
        target_name: &str,
        on_progress: &mut dyn FnMut(u64),
    ) -> Result<FileRef, String> {
        let source = Path::new(&file.id);
        let target_dir = Path::new(&to_dir.id);
        fs::create_dir_all(target_dir).map_err(|e| e.to_string())?;
        let target = target_dir.join(target_name);
        self.copy_verified_path(source, &target, on_progress)?;
        Ok(file_ref_of(&target))
    }

    fn create_file(&self, dir: &DirRef, name: &str, content: &[u8]) -> Result<FileRef, String> {
        let target = Path::new(&dir.id).join(name);
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| e.to_string())?;
        f.write_all(content).map_err(|e| e.to_string())?;
        Ok(file_ref_of(&target))
    }

    fn delete_entry(&self, entry: &EntryRef) -> Result<(), String> {
        let path = Path::new(entry.id());
        if path.parent().is_none() {
            return Err(format!("refusing to delete filesystem root: {}", path.display()));
        }
        if !path.exists() {
            return Ok(());
        }
        if path.is_dir() {
            fs::remove_dir(path).map_err(|e| e.to_string())?;
        } else {
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn volume_id_of(&self, entry: &EntryRef) -> Result<String, String> {
        Ok(volume_id_for_path(Path::new(entry.id())))
    }

    fn free_bytes(&self, dir: &DirRef) -> Result<u64, String> {
        free_space_bytes(Path::new(&dir.id))
    }

    fn is_valid_dir(&self, dir: &DirRef) -> bool {
        Path::new(&dir.id).is_dir()
    }

    fn recreate_dir(&self, dir: &DirRef) -> Option<DirRef> {
        let path = Path::new(&dir.id);
        fs::create_dir_all(path).ok()?;
        Some(dir_ref_of(path))
    }
}

pub fn dir_ref_of(path: &Path) -> DirRef {
    DirRef {
        id: path.to_string_lossy().to_string(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string()),
    }
}

pub fn file_ref_of(path: &Path) -> FileRef {
    FileRef {
        id: path.to_string_lossy().to_string(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        size: size_or_zero(path),
        last_modified: last_modified_or_zero(path),
        parent_id: path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
    }
}

fn size_or_zero(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn last_modified_or_zero(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_excluded(candidate: &Path, exclude: &HashSet<PathBuf>) -> bool {
    if exclude.is_empty() {
        return false;
    }
    let cand_norm = normalize_compare_path(candidate);
    exclude
        .iter()
        .any(|ex| normalize_compare_path(ex) == cand_norm)
}

fn normalize_compare_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    {
        s.trim_end_matches('\\').to_lowercase()
    }
    #[cfg(not(windows))]
    {
        s.trim_end_matches('/').to_string()
    }
}

fn ancestors_of(root: &Path, dir: &Path) -> Vec<String> {
    if dir == root {
        return Vec::new();
    }
    let Ok(rel) = dir.strip_prefix(root) else {
        return Vec::new();
    };
    let mut parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    parts.reverse();
    parts
}

fn sha256_of_file(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("open for hash failed: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUFFER_SIZE];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read for hash failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_vec())
}

#[cfg(windows)]
pub fn volume_id_for_path(path: &Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;

    let mut anchor = path;
    while !anchor.exists() {
        match anchor.parent() {
            Some(p) => anchor = p,
            None => break,
        }
    }
    let wide: Vec<u16> = anchor
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut out = vec![0u16; 260];
    let ok = unsafe { GetVolumePathNameW(wide.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    if ok != 0 {
        let len = out.iter().position(|&c| c == 0).unwrap_or(out.len());
        return String::from_utf16_lossy(&out[..len]).to_lowercase();
    }
    // Fallback to drive prefix
    path.components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .unwrap_or_else(|| "default".to_string())
}

#[cfg(not(windows))]
pub fn volume_id_for_path(path: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let mut anchor = path;
    while !anchor.exists() {
        match anchor.parent() {
            Some(p) => anchor = p,
            None => break,
        }
    }
    fs::metadata(anchor)
        .map(|m| m.dev().to_string())
        .unwrap_or_else(|_| "default".to_string())
}

#[cfg(windows)]
pub fn free_space_bytes(path: &Path) -> Result<u64, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut anchor = path;
    while !anchor.exists() {
        match anchor.parent() {
            Some(p) => anchor = p,
            None => break,
        }
    }
    let wide: Vec<u16> = anchor
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_available: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Ok(free_available)
    } else {
        Err("GetDiskFreeSpaceExW failed".to_string())
    }
}

#[cfg(not(windows))]
pub fn free_space_bytes(_path: &Path) -> Result<u64, String> {
    Ok(u64::MAX)
}
