use futures::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use url::Url;

pub const RELEASES_URL: &str =
    "https://api.github.com/repos/PishiKuchulu/CineSort-Desktop/releases?per_page=20";
pub const AUTO_CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone)]
pub struct DesktopUpdateInfo {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn parse_version(tag: &str) -> Option<[u32; 3]> {
    let core = tag.trim().trim_start_matches(['v', 'V']);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    Some([
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ])
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

pub fn is_auto_check_due(last_check_ms: i64, now_ms: i64) -> bool {
    last_check_ms <= 0 || (now_ms - last_check_ms) >= AUTO_CHECK_INTERVAL_MS
}

fn is_allowed_redirect_host(host: Option<&str>) -> bool {
    matches!(
        host,
        Some("github.com")
            | Some("objects.githubusercontent.com")
            | Some("release-assets.githubusercontent.com")
    )
}

fn require_release_url(raw: &str) -> Result<(), String> {
    let u = Url::parse(raw).map_err(|_| format!("Invalid update URL: {raw}"))?;
    if u.scheme() == "https"
        && u.host_str() == Some("github.com")
        && u.path()
            .starts_with("/PishiKuchulu/CineSort-Desktop/releases/download/")
    {
        Ok(())
    } else {
        Err(format!("Unexpected update URL host or path: {raw}"))
    }
}

pub async fn fetch_latest_newer_than(current_version: &str) -> Result<Option<DesktopUpdateInfo>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("CineSort-Desktop-Updater")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Update check failed (HTTP {})", resp.status().as_u16()));
    }
    let releases: Vec<GhRelease> = resp.json().await.map_err(|e| e.to_string())?;
    let ext = if cfg!(windows) {
        ".exe"
    } else if cfg!(target_os = "macos") {
        ".dmg"
    } else {
        ".deb"
    };

    let mut best: Option<DesktopUpdateInfo> = None;
    for rel in releases {
        if rel.draft || rel.prerelease {
            continue;
        }
        let Some(ver) = parse_version(&rel.tag_name) else {
            continue;
        };
        let ver_str = format!("{}.{}.{}", ver[0], ver[1], ver[2]);
        if !is_newer(&ver_str, current_version) {
            continue;
        }
        if let Some(ref curr) = best {
            if !is_newer(&ver_str, &curr.version) {
                continue;
            }
        }
        let Some(asset) = rel
            .assets
            .iter()
            .find(|a| a.name.to_lowercase().ends_with(ext))
        else {
            continue;
        };
        let sha_name = format!("{}.sha256", asset.name);
        let sha_url = rel
            .assets
            .iter()
            .find(|a| a.name == sha_name)
            .map(|a| a.browser_download_url.clone())
            .filter(|s| !s.is_empty());
        best = Some(DesktopUpdateInfo {
            version: ver_str,
            tag: rel.tag_name,
            asset_name: asset.name.clone(),
            download_url: asset.browser_download_url.clone(),
            size_bytes: asset.size,
            sha256_url: sha_url,
        });
    }
    Ok(best)
}

pub async fn download_verified_update(
    info: &DesktopUpdateInfo,
    updates_dir: &Path,
) -> Result<PathBuf, String> {
    require_release_url(&info.download_url)?;
    let sha_url = info
        .sha256_url
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Update has no published SHA-256 checksum — refusing download.".to_string())?;
    require_release_url(sha_url)?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("CineSort-Desktop-Updater")
        .build()
        .map_err(|e| e.to_string())?;

    let expected_text = client
        .get(sha_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| format!("Checksum fetch failed: {e}"))?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let expected = expected_text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 checksum format.".to_string());
    }

    let resp = client
        .get(&info.download_url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download failed (HTTP {})", resp.status().as_u16()));
    }
    if !is_allowed_redirect_host(resp.url().host_str()) {
        return Err(format!(
            "Update redirected to unexpected host: {:?}",
            resp.url().host_str()
        ));
    }

    fs::create_dir_all(updates_dir).map_err(|e| e.to_string())?;
    let dest = updates_dir.join(&info.asset_name);
    let part = updates_dir.join(format!("{}.part", info.asset_name));

    let mut file = File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        hasher.update(&bytes);
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);

    let actual = format!("{:x}", hasher.finalize());
    if actual != expected {
        let _ = fs::remove_file(&part);
        return Err("SHA-256 checksum mismatch — download corrupted.".to_string());
    }
    let _ = fs::remove_file(&dest);
    fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}
