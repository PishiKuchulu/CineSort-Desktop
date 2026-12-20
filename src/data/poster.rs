use crate::domain::journal::{JournalStore, OperationRecord, OperationState};
use crate::domain::planner::{ItemType, PlannedItem};
use crate::domain::{DirRef, StorageGateway};
use std::collections::HashMap;
use std::time::Duration;
use url::Url;
use uuid::Uuid;

pub const MAX_POSTER_BYTES: usize = 4 * 1024 * 1024;
const ALLOWED_HOSTS: [&str; 2] = ["image.tmdb.org", "m.media-amazon.com"];
const POSTER_FILE_NAME: &str = "poster.jpg";

pub fn is_allowed_poster_url(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw) else {
        return false;
    };
    if u.scheme() != "https" {
        return false;
    }
    let Some(host) = u.host_str() else {
        return false;
    };
    ALLOWED_HOSTS.iter().any(|h| h.eq_ignore_ascii_case(host))
}

pub fn has_image_magic(bytes: &[u8]) -> bool {
    let is_jpeg = bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF;
    let is_png = bytes.len() >= 4
        && bytes[0] == 0x89
        && bytes[1] == 0x50
        && bytes[2] == 0x4E
        && bytes[3] == 0x47;
    is_jpeg || is_png
}

pub async fn fetch_poster_bytes(url: &str) -> Option<Vec<u8>> {
    let effective = url.replace("image.tmdb.org/t/p/w185/", "image.tmdb.org/t/p/w500/");
    if !is_allowed_poster_url(&effective) {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("CineSort-Desktop-Rust")
        .build()
        .ok()?;
    let resp = client.get(&effective).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    if !is_allowed_poster_url(resp.url().as_str()) {
        return None;
    }
    if let Some(len) = resp.content_length() {
        if len as usize > MAX_POSTER_BYTES {
            return None;
        }
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_POSTER_BYTES || !has_image_magic(&bytes) {
        return None;
    }
    Some(bytes.to_vec())
}

pub async fn download_posters_for_run(
    gateway: &dyn StorageGateway,
    journal: &dyn JournalStore,
    run_id: &str,
    items: &[PlannedItem],
    destination_root: &DirRef,
) -> usize {
    let Ok(ops) = journal.operations_of(run_id) else {
        return 0;
    };
    let mut ops_by_item: HashMap<&str, Vec<&OperationRecord>> = HashMap::new();
    for op in &ops {
        ops_by_item.entry(&op.item_id).or_default().push(op);
    }

    struct PosterTarget {
        segments: Vec<String>,
        url: String,
        item_id: String,
        created_dirs: Vec<String>,
    }

    let mut by_folder: HashMap<String, PosterTarget> = HashMap::new();
    for item in items {
        let Some(item_ops) = ops_by_item.get(item.id.as_str()) else {
            continue;
        };
        if item_ops.is_empty() || item_ops.iter().any(|o| o.state != OperationState::Done) {
            continue;
        }
        let Some(url) = item.metadata.as_ref().and_then(|m| m.poster_url.as_ref()) else {
            continue;
        };
        let folder_segments = if item.item_type == Some(ItemType::Episode) {
            item.target_segments
                .get(..item.target_segments.len().saturating_sub(1))
                .unwrap_or(&[])
                .to_vec()
        } else {
            item.target_segments.clone()
        };
        if folder_segments.is_empty() {
            continue;
        }
        let created_dirs = item_ops
            .iter()
            .find(|o| !o.is_companion && !o.is_poster)
            .map(|o| o.created_dirs.clone())
            .unwrap_or_default();
        let key = folder_segments.join("/");
        by_folder.entry(key).or_insert(PosterTarget {
            segments: folder_segments,
            url: url.clone(),
            item_id: item.id.clone(),
            created_dirs,
        });
    }

    let mut saved_count = 0usize;
    for target in by_folder.into_values() {
        let mut dir = Some(destination_root.clone());
        for seg in &target.segments {
            dir = match dir {
                Some(d) => gateway.find_child_dir(&d, seg, true).ok().flatten(),
                None => None,
            };
        }
        let Some(folder) = dir else {
            continue;
        };
        let already_exists = gateway
            .list_children(&folder)
            .unwrap_or_default()
            .iter()
            .any(|c| !c.is_directory && c.entry.name().eq_ignore_ascii_case(POSTER_FILE_NAME));
        if already_exists {
            continue;
        }
        let Some(bytes) = fetch_poster_bytes(&target.url).await else {
            continue;
        };
        let Ok(created) = gateway.create_file(&folder, POSTER_FILE_NAME, &bytes) else {
            continue;
        };
        let _ = journal.insert_operation(&OperationRecord {
            id: Uuid::new_v4().to_string(),
            run_id: run_id.to_string(),
            item_id: target.item_id,
            source_parent_id: folder.id.clone(),
            source_parent_name: folder.name.clone(),
            source_file_id: created.id,
            file_name: POSTER_FILE_NAME.to_string(),
            final_name: POSTER_FILE_NAME.to_string(),
            destination_parent_id: folder.id,
            destination_segments: target.segments,
            state: OperationState::Done,
            bytes_total: bytes.len() as u64,
            bytes_done: bytes.len() as u64,
            is_companion: false,
            is_poster: true,
            failure_reason: None,
            created_dirs: target.created_dirs,
            cross_volume: false,
        });
        saved_count += 1;
    }
    saved_count
}
