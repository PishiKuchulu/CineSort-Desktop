use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const SAMPLE_SIZE_LIMIT: u64 = 100 * 1024 * 1024;

pub static DEFAULT_VIDEO_EXTENSIONS: Lazy<HashSet<String>> = Lazy::new(|| {
    [
        "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "ts", "m2ts", "mpg", "mpeg",
        "3gp",
    ]
    .into_iter()
    .map(String::from)
    .collect()
});

pub static DEFAULT_COMPANION_EXTENSIONS: Lazy<HashSet<String>> = Lazy::new(|| {
    ["srt", "ass", "ssa", "sub", "vtt", "idx"]
        .into_iter()
        .map(String::from)
        .collect()
});

pub static TEMP_EXTENSIONS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    ["part", "crdownload", "tmp", "download", "!ut", "aria2"]
        .into_iter()
        .collect()
});

static TOKEN_SEPARATOR_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\s._\-()\[\]]+").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    pub video_extensions: HashSet<String>,
    pub companion_extensions: HashSet<String>,
    pub ignore_samples: bool,
    pub min_file_age_seconds: i64,
    pub include_subfolders: bool,
    pub max_depth: usize,
    pub move_companions: bool,
    pub min_file_size_mb: u64,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            video_extensions: DEFAULT_VIDEO_EXTENSIONS.clone(),
            companion_extensions: DEFAULT_COMPANION_EXTENSIONS.clone(),
            ignore_samples: true,
            min_file_age_seconds: 120,
            include_subfolders: true,
            max_depth: 5,
            move_companions: true,
            min_file_size_mb: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanDisposition {
    Video,
    CompanionCandidate,
    IgnoredTemp,
    IgnoredHidden,
    IgnoredSample,
    IgnoredSmall,
    IgnoredExtension,
    RecentlyModified,
}

pub fn classify(
    name: &str,
    size: u64,
    last_modified_ms: i64,
    now_ms: i64,
    settings: &ScanSettings,
) -> ScanDisposition {
    let lower = name.to_lowercase();
    let ext = extension_of(&lower);
    let is_video = settings.video_extensions.contains(&ext);
    let is_companion = settings.companion_extensions.contains(&ext);
    let age_ms = settings.min_file_age_seconds.saturating_mul(1000);
    let min_bytes = settings.min_file_size_mb.saturating_mul(1024 * 1024);

    if name.starts_with('.') {
        return ScanDisposition::IgnoredHidden;
    }
    if lower.ends_with(".cinesort-part") || TEMP_EXTENSIONS.contains(ext.as_str()) {
        return ScanDisposition::IgnoredTemp;
    }
    if !is_video && !is_companion {
        return ScanDisposition::IgnoredExtension;
    }
    if is_video && settings.ignore_samples && size < SAMPLE_SIZE_LIMIT && has_sample_token(name) {
        return ScanDisposition::IgnoredSample;
    }
    if is_video && min_bytes > 0 && size < min_bytes {
        return ScanDisposition::IgnoredSmall;
    }
    if is_video && age_ms > 0 && last_modified_ms <= now_ms && (now_ms - last_modified_ms) < age_ms
    {
        return ScanDisposition::RecentlyModified;
    }
    if is_video {
        ScanDisposition::Video
    } else {
        ScanDisposition::CompanionCandidate
    }
}

pub fn has_sample_token(name: &str) -> bool {
    let lower = name.to_lowercase();
    TOKEN_SEPARATOR_REGEX
        .split(&lower)
        .any(|tok| tok == "sample")
}

pub fn effective_depth(source_depth: Option<usize>, settings_depth: usize) -> usize {
    source_depth
        .unwrap_or(settings_depth)
        .min(settings_depth)
        .clamp(1, 10)
}

pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(idx) if idx + 1 < name.len() => name[idx + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn is_companion_of(candidate_name: &str, video_name: &str, settings: &ScanSettings) -> bool {
    if !settings
        .companion_extensions
        .contains(&extension_of(candidate_name))
    {
        return false;
    }
    let video_base = match video_name.rfind('.') {
        Some(idx) => &video_name[..idx],
        None => video_name,
    };
    candidate_name.len() > video_base.len()
        && candidate_name.starts_with(video_base)
        && candidate_name.as_bytes().get(video_base.len()) == Some(&b'.')
}
