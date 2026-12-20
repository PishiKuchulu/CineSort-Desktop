use crate::data::db::{CachedMetadataRow, SqliteStore};
use crate::domain::planner::{ItemType, MetadataInfo, RatingSource};
use crate::parser::normalized_key;
use chrono::{TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;

pub const TMDB_BASE_URL: &str = "https://api.themoviedb.org/3";
pub const OMDB_BASE_URL: &str = "https://www.omdbapi.com";
pub const POSTER_BASE_URL: &str = "https://image.tmdb.org/t/p/w185";

const SUCCESS_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const DEGRADED_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const NEGATIVE_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MAX_CACHE_ROWS: usize = 5000;
const CIRCUIT_FAILURE_THRESHOLD: usize = 3;
const MAX_CONCURRENCY: usize = 4;

#[derive(Debug, Clone, Default)]
pub struct ApiKeys {
    pub tmdb_key: Option<String>,
    pub omdb_key: Option<String>,
}

impl ApiKeys {
    pub fn normalized(&self) -> Self {
        Self {
            tmdb_key: self
                .tmdb_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
            omdb_key: self
                .omdb_key
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from),
        }
    }

    pub fn has_tmdb(&self) -> bool {
        self.tmdb_key.as_deref().is_some_and(|s| !s.trim().is_empty())
    }

    pub fn has_omdb(&self) -> bool {
        self.omdb_key.as_deref().is_some_and(|s| !s.trim().is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatingSourcePreference {
    Any,
    ImdbOnly,
}

impl RatingSourcePreference {
    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "ANY",
            Self::ImdbOnly => "IMDB_ONLY",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MetadataQuery {
    pub item_type: ItemType,
    pub title: String,
    pub year: Option<i32>,
    pub key: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct MetadataCandidate {
    pub title: String,
    pub year: Option<i32>,
    pub poster_url: Option<String>,
    pub rating: Option<f64>,
    pub provider: String,
}

// ---- Title similarity & matcher (spec 9.3) ---------------------------------

pub const ACCEPT_THRESHOLD: f64 = 0.85;
pub const FILL_YEAR_THRESHOLD: f64 = 0.90;
pub const SUBSET_SCORE_CAP: f64 = 0.90;

pub fn normalize_title(title: &str) -> String {
    let lowered = title.to_lowercase();
    let kept: String = lowered
        .nfkd()
        .filter(|&c| !normalized_key::is_combining_mark(c))
        .map(|c| {
            let folded = normalized_key::fold_char(c);
            if folded.is_alphanumeric() {
                folded
            } else {
                ' '
            }
        })
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn title_similarity(a: &str, b: &str) -> f64 {
    let na = normalize_title(a);
    let nb = normalize_title(b);
    if na.is_empty() || nb.is_empty() {
        return if na == nb { 1.0 } else { 0.0 };
    }
    if na == nb {
        return 1.0;
    }
    let lev = lev_ratio(&na, &nb);
    let ts = token_set_ratio(&na, &nb);
    let score = lev.max(ts);
    if is_strict_token_subset(&na, &nb) || is_strict_token_subset(&nb, &na) {
        score.min(SUBSET_SCORE_CAP)
    } else {
        score
    }
}

fn is_strict_token_subset(a: &str, b: &str) -> bool {
    let ta: Vec<&str> = a.split_whitespace().collect();
    let tb: Vec<&str> = b.split_whitespace().collect();
    if ta.len() >= tb.len() {
        return false;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for t in tb {
        *counts.entry(t).or_insert(0) += 1;
    }
    for t in ta {
        match counts.get_mut(t) {
            Some(c) if *c > 0 => *c -= 1,
            _ => return false,
        }
    }
    true
}

fn lev_ratio(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let max_len = ac.len().max(bc.len());
    if max_len == 0 {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=bc.len()).collect();
    let mut curr = vec![0usize; bc.len() + 1];
    for (i, &ca) in ac.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    1.0 - (prev[bc.len()] as f64 / max_len as f64)
}

fn token_set_ratio(a: &str, b: &str) -> f64 {
    let ta: Vec<&str> = a.split_whitespace().collect();
    let tb: Vec<&str> = b.split_whitespace().collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let mut intersection = Vec::new();
    let mut rest_a = ta.clone();
    let mut rest_b = tb.clone();
    for tok in &ta {
        if let Some(pos) = rest_b.iter().position(|x| x == tok) {
            rest_b.remove(pos);
            intersection.push(*tok);
            if let Some(pa) = rest_a.iter().position(|x| x == tok) {
                rest_a.remove(pa);
            }
        }
    }
    intersection.sort_unstable();
    let core = intersection.join(" ");
    let mut comb_a = intersection.clone();
    comb_a.extend(rest_a.iter().copied());
    comb_a.sort_unstable();
    let comb_a = comb_a.join(" ");
    let mut comb_b = intersection;
    comb_b.extend(rest_b.iter().copied());
    comb_b.sort_unstable();
    let comb_b = comb_b.join(" ");

    if rest_b.is_empty() && !rest_a.is_empty() {
        return lev_ratio(&comb_a, &comb_b);
    }
    lev_ratio(&core, &comb_a)
        .max(lev_ratio(&core, &comb_b))
        .max(lev_ratio(&comb_a, &comb_b))
}

#[derive(Debug, Clone)]
pub struct MatchCandidate {
    pub title: String,
    pub year: Option<i32>,
    pub popularity: f64,
}

pub fn year_compatible(query_year: Option<i32>, cand_year: Option<i32>) -> bool {
    match (query_year, cand_year) {
        (Some(q), Some(c)) => (q - c).abs() <= 1,
        _ => true,
    }
}

pub fn best_match_index(
    query_title: &str,
    query_year: Option<i32>,
    candidates: &[MatchCandidate],
) -> Option<usize> {
    let mut best_idx = None;
    let mut best_score = f64::NEG_INFINITY;
    let mut best_pop = f64::NEG_INFINITY;
    for (idx, c) in candidates.iter().enumerate() {
        if !year_compatible(query_year, c.year) {
            continue;
        }
        let sim = title_similarity(query_title, &c.title);
        if sim < ACCEPT_THRESHOLD {
            continue;
        }
        if sim > best_score || (sim == best_score && c.popularity > best_pop) {
            best_idx = Some(idx);
            best_score = sim;
            best_pop = c.popularity;
        }
    }
    best_idx
}

pub fn fill_year_candidate<'a>(
    query_title: &str,
    candidates: &'a [MatchCandidate],
) -> Option<&'a MatchCandidate> {
    let strong: Vec<&MatchCandidate> = candidates
        .iter()
        .filter(|c| c.year.is_some() && title_similarity(query_title, &c.title) >= FILL_YEAR_THRESHOLD)
        .collect();
    if strong.len() == 1 {
        Some(strong[0])
    } else {
        None
    }
}

// ---- Genre normalization (spec 9.5) ----------------------------------------

pub fn normalize_genres(genres: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in genres {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "TV Movie" {
            continue;
        }
        let mapped: &[&str] = match trimmed {
            "Science Fiction" => &["Sci-Fi"],
            "Action & Adventure" => &["Action", "Adventure"],
            "Sci-Fi & Fantasy" => &["Sci-Fi", "Fantasy"],
            "War & Politics" => &["War", "Politics"],
            other => {
                if !out.iter().any(|g| g == other) {
                    out.push(other.to_string());
                }
                continue;
            }
        };
        for m in mapped {
            if !out.iter().any(|g| g == m) {
                out.push((*m).to_string());
            }
        }
    }
    out
}

pub fn normalize_genres_csv(csv: Option<&str>, normalize: bool) -> Vec<String> {
    let Some(csv) = csv else {
        return Vec::new();
    };
    if csv.trim().is_empty() || csv.trim() == "N/A" {
        return Vec::new();
    }
    let parts: Vec<String> = csv
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if normalize {
        normalize_genres(&parts)
    } else {
        parts
    }
}

// ---- DTOs ------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct TmdbSearchResponse {
    #[serde(default)]
    results: Vec<TmdbSearchItem>,
}

#[derive(Debug, Deserialize)]
struct TmdbSearchItem {
    id: i64,
    title: Option<String>,
    name: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    #[serde(default)]
    popularity: f64,
    vote_average: Option<f64>,
    poster_path: Option<String>,
}

impl TmdbSearchItem {
    fn display_title(&self) -> String {
        self.title
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_default()
    }
    fn year(&self) -> Option<i32> {
        let d = self.release_date.as_deref().or(self.first_air_date.as_deref())?;
        d.get(0..4)?.parse().ok()
    }
}

#[derive(Debug, Deserialize)]
struct TmdbGenre {
    name: String,
}

#[derive(Debug, Deserialize)]
struct TmdbExternalIds {
    imdb_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TmdbDetails {
    title: Option<String>,
    name: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    #[serde(default)]
    genres: Vec<TmdbGenre>,
    vote_average: Option<f64>,
    imdb_id: Option<String>,
    external_ids: Option<TmdbExternalIds>,
    poster_path: Option<String>,
}

impl TmdbDetails {
    fn year(&self) -> Option<i32> {
        let d = self.release_date.as_deref().or(self.first_air_date.as_deref())?;
        d.get(0..4)?.parse().ok()
    }
    fn resolved_imdb_id(&self) -> Option<&str> {
        self.imdb_id
            .as_deref()
            .or_else(|| self.external_ids.as_ref().and_then(|e| e.imdb_id.as_deref()))
    }
}

#[derive(Debug, Deserialize)]
struct OmdbTitleResponse {
    #[serde(rename = "Response")]
    response: Option<String>,
    #[serde(rename = "Error")]
    error: Option<String>,
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "Year")]
    year: Option<String>,
    #[serde(rename = "Genre")]
    genre: Option<String>,
    #[serde(rename = "imdbRating")]
    imdb_rating: Option<String>,
    #[serde(rename = "Poster")]
    poster: Option<String>,
}

impl OmdbTitleResponse {
    fn is_success(&self) -> bool {
        self.response
            .as_deref()
            .is_some_and(|r| r.eq_ignore_ascii_case("True"))
    }
    fn year_value(&self) -> Option<i32> {
        self.year.as_deref()?.get(0..4)?.parse().ok()
    }
    fn rating_value(&self) -> Option<f64> {
        let s = self.imdb_rating.as_deref()?;
        if s == "N/A" {
            return None;
        }
        s.parse::<f64>().ok().filter(|&v| v > 0.0)
    }
}

#[derive(Debug, Deserialize)]
struct OmdbSearchResponse {
    #[serde(rename = "Response")]
    response: Option<String>,
    #[serde(rename = "Error")]
    error: Option<String>,
    #[serde(rename = "Search", default)]
    search: Vec<OmdbSearchItem>,
}

#[derive(Debug, Deserialize)]
struct OmdbSearchItem {
    #[serde(rename = "Title")]
    title: Option<String>,
    #[serde(rename = "Year")]
    year: Option<String>,
    #[serde(rename = "imdbID")]
    imdb_id: Option<String>,
    #[serde(rename = "Poster")]
    poster: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedPayload {
    genres: Vec<String>,
    rating: Option<f64>,
    rating_source: Option<RatingSource>,
    year: Option<i32>,
    poster_url: Option<String>,
    matched_title: Option<String>,
    degraded: bool,
}

// ---- Service ---------------------------------------------------------------

#[derive(Clone)]
pub struct DesktopMetadataService {
    client: reqwest::Client,
    store: SqliteStore,
    consecutive_failures: Arc<AtomicUsize>,
    omdb_exhausted_until: Arc<AtomicI64>,
}

enum LookupResult {
    Found(MetadataInfo),
    NotFound,
    Unavailable,
}

impl DesktopMetadataService {
    pub fn new(store: SqliteStore) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .user_agent("CineSort-Desktop-Rust")
            .build()
            .expect("reqwest client");
        Self {
            client,
            store,
            consecutive_failures: Arc::new(AtomicUsize::new(0)),
            omdb_exhausted_until: Arc::new(AtomicI64::new(0)),
        }
    }

    pub fn reset_circuit(&self) {
        self.consecutive_failures.store(0, Ordering::Relaxed);
    }

    fn circuit_open(&self) -> bool {
        self.consecutive_failures.load(Ordering::Relaxed) >= CIRCUIT_FAILURE_THRESHOLD
    }

    fn omdb_exhausted(&self) -> bool {
        Utc::now().timestamp_millis() < self.omdb_exhausted_until.load(Ordering::Relaxed)
    }

    fn mark_omdb_exhausted(&self) {
        let tomorrow = Utc::now().date_naive().succ_opt().unwrap();
        let next_midnight = Utc
            .from_utc_datetime(&tomorrow.and_hms_opt(0, 0, 0).unwrap())
            .timestamp_millis();
        self.omdb_exhausted_until
            .store(next_midnight, Ordering::Relaxed);
    }

    pub async fn test_tmdb_key(&self, key: &str) -> Result<String, String> {
        let k = key.trim();
        if k.is_empty() {
            return Err("TMDB key is empty".into());
        }
        let resp = self
            .tmdb_get(k, "/search/movie", &[("query", "Inception"), ("year", "2010")])
            .await?;
        let status = resp.status();
        if status.is_success() {
            Ok("TMDB key is valid".into())
        } else if status.as_u16() == 401 || status.as_u16() == 403 {
            Err(format!("TMDB key rejected (HTTP {})", status.as_u16()))
        } else {
            Err(format!("TMDB request failed (HTTP {})", status.as_u16()))
        }
    }

    pub async fn test_omdb_key(&self, key: &str) -> Result<String, String> {
        let k = key.trim();
        if k.is_empty() {
            return Err("OMDb key is empty".into());
        }
        let resp = self
            .client
            .get(OMDB_BASE_URL)
            .query(&[
                ("apikey", k),
                ("t", "Inception"),
                ("y", "2010"),
                ("type", "movie"),
            ])
            .send()
            .await
            .map_err(|e| format!("OMDb request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("OMDb request failed (HTTP {})", resp.status().as_u16()));
        }
        let body: OmdbTitleResponse = resp.json().await.map_err(|e| e.to_string())?;
        if body.is_success() {
            Ok("OMDb key is valid".into())
        } else {
            Err(format!(
                "OMDb error: {}",
                body.error.unwrap_or_else(|| "unknown".into())
            ))
        }
    }

    pub async fn search_candidates(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
    ) -> Vec<MetadataCandidate> {
        let keys = keys.normalized();
        if keys.has_tmdb() {
            if let Ok(list) = self.tmdb_candidates(item_type, title, year, &keys).await {
                if !list.is_empty() || !keys.has_omdb() {
                    return list;
                }
            }
        }
        if keys.has_omdb() {
            if let Ok(list) = self.omdb_candidates(item_type, title, year, &keys).await {
                return list;
            }
        }
        Vec::new()
    }

    pub async fn lookup_all(
        &self,
        queries: &[MetadataQuery],
        keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres_flag: bool,
    ) -> HashMap<String, MetadataInfo> {
        let clean = keys.normalized();
        if !clean.has_tmdb() && !clean.has_omdb() {
            return HashMap::new();
        }
        let _ = self.store.prune_metadata_cache(
            Utc::now().timestamp_millis(),
            SUCCESS_TTL_MS,
            NEGATIVE_TTL_MS,
            MAX_CACHE_ROWS,
        );
        self.reset_circuit();

        let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENCY));
        let mut handles = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for q in queries {
            if !seen.insert((q.item_type, q.key.clone(), q.year)) {
                continue;
            }
            let svc = self.clone();
            let sem = semaphore.clone();
            let q = q.clone();
            let k = clean.clone();
            handles.push(tokio::spawn(async move {
                let _permit = sem.acquire().await.ok()?;
                let info = svc
                    .enrich(q.item_type, &q.title, q.year, &k, rating_pref, normalize_genres_flag)
                    .await?;
                Some((q.key, info))
            }));
        }

        let mut out = HashMap::new();
        for h in handles {
            if let Ok(Some((k, v))) = h.await {
                out.insert(k, v);
            }
        }
        out
    }

    pub async fn enrich(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres_flag: bool,
    ) -> Option<MetadataInfo> {
        let provider_label = match (keys.has_tmdb(), keys.has_omdb()) {
            (true, true) => "TMDB_OMDB",
            (true, false) => "TMDB",
            (false, true) => "OMDB",
            (false, false) => return None,
        };
        let norm = match item_type {
            ItemType::Movie => normalized_key::movie_key(title, year),
            ItemType::Episode => normalized_key::series_key(title),
        };
        let cache_key = format!(
            "{:?}|{}|{}|{}|{}",
            item_type,
            norm,
            year.map(|y| y.to_string()).unwrap_or_default(),
            provider_label,
            rating_pref.as_str()
        );

        let now = Utc::now().timestamp_millis();
        if let Ok(Some(row)) = self.store.read_metadata_cache(&cache_key) {
            if row.negative {
                if now - row.fetched_at <= NEGATIVE_TTL_MS {
                    return None;
                }
            } else if let Ok(payload) = serde_json::from_str::<CachedPayload>(&row.payload_json) {
                let ttl = if payload.degraded {
                    DEGRADED_TTL_MS
                } else {
                    SUCCESS_TTL_MS
                };
                if now - row.fetched_at <= ttl {
                    return Some(MetadataInfo {
                        genres: payload.genres,
                        rating: payload.rating,
                        rating_source: payload.rating_source,
                        year: payload.year,
                        poster_url: payload.poster_url,
                        matched_title: payload.matched_title,
                    });
                }
            }
        }

        if self.circuit_open() {
            return None;
        }

        let res = self
            .lookup_live(item_type, title, year, keys, rating_pref, normalize_genres_flag)
            .await;

        match res {
            LookupResult::Found(info) => {
                let degraded = (info.rating.is_some()
                    && info.rating_source == Some(RatingSource::Tmdb)
                    && keys.has_omdb())
                    || (info.poster_url.is_some()
                        && info.rating.is_none()
                        && info.genres.is_empty());
                let payload = CachedPayload {
                    genres: info.genres.clone(),
                    rating: info.rating,
                    rating_source: info.rating_source,
                    year: info.year,
                    poster_url: info.poster_url.clone(),
                    matched_title: info.matched_title.clone(),
                    degraded,
                };
                if let Ok(json) = serde_json::to_string(&payload) {
                    let _ = self.store.write_metadata_cache(&CachedMetadataRow {
                        cache_key,
                        payload_json: json,
                        fetched_at: now,
                        negative: false,
                    });
                }
                Some(info)
            }
            LookupResult::NotFound => {
                let _ = self.store.write_metadata_cache(&CachedMetadataRow {
                    cache_key,
                    payload_json: String::new(),
                    fetched_at: now,
                    negative: true,
                });
                None
            }
            LookupResult::Unavailable => None,
        }
    }

    async fn lookup_live(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres_flag: bool,
    ) -> LookupResult {
        if !keys.has_tmdb() {
            return if keys.has_omdb() {
                self.omdb_answer(item_type, title, year, keys, normalize_genres_flag)
                    .await
            } else {
                LookupResult::NotFound
            };
        }
        let tmdb_res = self
            .tmdb_lookup(item_type, title, year, keys, rating_pref, normalize_genres_flag)
            .await;
        match tmdb_res {
            Ok(LookupResult::Found(info)) => {
                self.consecutive_failures.store(0, Ordering::Relaxed);
                return LookupResult::Found(info);
            }
            Ok(LookupResult::NotFound) => {
                self.consecutive_failures.store(0, Ordering::Relaxed);
                if !keys.has_omdb() {
                    return LookupResult::NotFound;
                }
                let omdb_res = self
                    .omdb_answer(item_type, title, year, keys, normalize_genres_flag)
                    .await;
                if matches!(omdb_res, LookupResult::Found(_)) {
                    return omdb_res;
                }
                LookupResult::NotFound
            }
            Ok(LookupResult::Unavailable) | Err(_) => {
                self.consecutive_failures.fetch_add(1, Ordering::Relaxed);
                if !keys.has_omdb() {
                    return LookupResult::Unavailable;
                }
                self.omdb_answer(item_type, title, year, keys, normalize_genres_flag)
                    .await
            }
        }
    }

    async fn omdb_answer(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
        normalize_genres_flag: bool,
    ) -> LookupResult {
        match self
            .omdb_lookup(item_type, title, year, keys, normalize_genres_flag)
            .await
        {
            Ok(res) => {
                if !matches!(res, LookupResult::Unavailable) {
                    self.consecutive_failures.store(0, Ordering::Relaxed);
                }
                res
            }
            Err(_) => {
                self.consecutive_failures.fetch_add(1, Ordering::Relaxed);
                LookupResult::Unavailable
            }
        }
    }

    async fn tmdb_get(
        &self,
        key: &str,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::Response, String> {
        let url = format!("{TMDB_BASE_URL}{path}");
        let mut req = self.client.get(&url).query(query);
        if key.starts_with("eyJ") {
            req = req.bearer_auth(key);
        } else {
            req = req.query(&[("api_key", key)]);
        }
        req.send().await.map_err(|e| e.to_string())
    }

    async fn tmdb_lookup(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres_flag: bool,
    ) -> Result<LookupResult, String> {
        let key = keys.tmdb_key.as_deref().unwrap_or("");
        let search_path = if item_type == ItemType::Movie {
            "/search/movie"
        } else {
            "/search/tv"
        };
        let year_str = year.map(|y| y.to_string());
        let mut params = vec![("query", title)];
        if let Some(ref ys) = year_str {
            let param_name = if item_type == ItemType::Movie {
                "year"
            } else {
                "first_air_date_year"
            };
            params.push((param_name, ys.as_str()));
        }

        let mut search: TmdbSearchResponse = self
            .tmdb_get(key, search_path, &params)
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;

        let mut candidates: Vec<MatchCandidate> = search
            .results
            .iter()
            .map(|r| MatchCandidate {
                title: r.display_title(),
                year: r.year(),
                popularity: r.popularity,
            })
            .collect();
        let mut best_idx = best_match_index(title, year, &candidates);
        if best_idx.is_none() && year.is_some() {
            search = self
                .tmdb_get(key, search_path, &[("query", title)])
                .await?
                .error_for_status()
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            candidates = search
                .results
                .iter()
                .map(|r| MatchCandidate {
                    title: r.display_title(),
                    year: r.year(),
                    popularity: r.popularity,
                })
                .collect();
            best_idx = best_match_index(title, year, &candidates);
        }

        let Some(chosen_idx) = best_idx else {
            return Ok(LookupResult::NotFound);
        };
        let chosen = &search.results[chosen_idx];
        let details_path = if item_type == ItemType::Movie {
            format!("/movie/{}", chosen.id)
        } else {
            format!("/tv/{}", chosen.id)
        };
        let details_query: &[(&str, &str)] = if item_type == ItemType::Episode {
            &[("append_to_response", "external_ids")]
        } else {
            &[]
        };
        let details: TmdbDetails = self
            .tmdb_get(key, &details_path, details_query)
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;

        let raw_genres: Vec<String> = details.genres.iter().map(|g| g.name.clone()).collect();
        let genres = if normalize_genres_flag {
            normalize_genres(&raw_genres)
        } else {
            raw_genres
        };
        let tmdb_rating = details.vote_average.filter(|&v| v > 0.0);
        let matched_title = details
            .title
            .clone()
            .or_else(|| details.name.clone())
            .unwrap_or_else(|| chosen.display_title());
        let matched_year = details.year().or_else(|| chosen.year());
        let poster_path = details
            .poster_path
            .as_deref()
            .or(chosen.poster_path.as_deref());

        let mut rating: Option<f64> = None;
        let mut rating_source: Option<RatingSource> = None;
        if let (Some(omdb_key), Some(imdb_id)) = (keys.omdb_key.as_deref(), details.resolved_imdb_id())
        {
            if !self.omdb_exhausted() {
                if let Ok(resp) = self
                    .client
                    .get(OMDB_BASE_URL)
                    .query(&[("apikey", omdb_key), ("i", imdb_id)])
                    .send()
                    .await
                {
                    if let Ok(omdb) = resp.json::<OmdbTitleResponse>().await {
                        if omdb
                            .error
                            .as_deref()
                            .is_some_and(|e| e.to_lowercase().contains("request limit reached"))
                        {
                            self.mark_omdb_exhausted();
                        } else if let Some(r) = omdb.rating_value() {
                            rating = Some(r);
                            rating_source = Some(RatingSource::Imdb);
                        }
                    }
                }
            }
        }
        if rating.is_none() && rating_pref != RatingSourcePreference::ImdbOnly {
            if let Some(tr) = tmdb_rating {
                rating = Some(tr);
                rating_source = Some(RatingSource::Tmdb);
            }
        }

        let filled_year = year.or_else(|| {
            fill_year_candidate(title, &candidates)
                .and_then(|c| c.year)
                .or_else(|| {
                    matched_year.filter(|_| title_similarity(title, &matched_title) >= FILL_YEAR_THRESHOLD)
                })
        });

        Ok(LookupResult::Found(MetadataInfo {
            genres,
            rating,
            rating_source,
            year: filled_year,
            poster_url: poster_path.map(|p| format!("{POSTER_BASE_URL}{p}")),
            matched_title: Some(matched_title),
        }))
    }

    async fn omdb_lookup(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
        normalize_genres_flag: bool,
    ) -> Result<LookupResult, String> {
        if self.omdb_exhausted() {
            return Ok(LookupResult::Unavailable);
        }
        let key = keys.omdb_key.as_deref().unwrap_or("");
        let omdb_type = if item_type == ItemType::Movie {
            "movie"
        } else {
            "series"
        };
        let year_str = year.map(|y| y.to_string());
        let mut params = vec![("apikey", key), ("t", title), ("type", omdb_type)];
        if let Some(ref ys) = year_str {
            params.push(("y", ys.as_str()));
        }
        let direct: OmdbTitleResponse = self
            .client
            .get(OMDB_BASE_URL)
            .query(&params)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;

        if direct
            .error
            .as_deref()
            .is_some_and(|e| e.to_lowercase().contains("request limit reached"))
        {
            self.mark_omdb_exhausted();
            return Ok(LookupResult::Unavailable);
        }
        if direct
            .error
            .as_deref()
            .is_some_and(|e| e.to_lowercase().contains("invalid api key"))
        {
            return Ok(LookupResult::Unavailable);
        }
        if direct.is_success() {
            let cand_title = direct.title.as_deref().unwrap_or("");
            if title_similarity(title, cand_title) >= ACCEPT_THRESHOLD
                && year_compatible(year, direct.year_value())
            {
                return Ok(LookupResult::Found(Self::omdb_to_info(
                    &direct,
                    normalize_genres_flag,
                )));
            }
        }

        // Fallback search
        let mut s_params = vec![("apikey", key), ("s", title), ("type", omdb_type)];
        if let Some(ref ys) = year_str {
            s_params.push(("y", ys.as_str()));
        }
        let search: OmdbSearchResponse = self
            .client
            .get(OMDB_BASE_URL)
            .query(&s_params)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if search
            .error
            .as_deref()
            .is_some_and(|e| e.to_lowercase().contains("request limit reached"))
        {
            self.mark_omdb_exhausted();
            return Ok(LookupResult::Unavailable);
        }
        if !search
            .response
            .as_deref()
            .is_some_and(|r| r.eq_ignore_ascii_case("True"))
        {
            return Ok(LookupResult::NotFound);
        }
        let cands: Vec<MatchCandidate> = search
            .search
            .iter()
            .map(|s| MatchCandidate {
                title: s.title.clone().unwrap_or_default(),
                year: s.year.as_deref().and_then(|y| y.get(0..4)?.parse().ok()),
                popularity: 0.0,
            })
            .collect();
        let Some(idx) = best_match_index(title, year, &cands) else {
            return Ok(LookupResult::NotFound);
        };
        let Some(imdb_id) = search.search[idx].imdb_id.as_deref() else {
            return Ok(LookupResult::NotFound);
        };
        let details: OmdbTitleResponse = self
            .client
            .get(OMDB_BASE_URL)
            .query(&[("apikey", key), ("i", imdb_id)])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if !details.is_success() {
            return Ok(LookupResult::NotFound);
        }
        Ok(LookupResult::Found(Self::omdb_to_info(
            &details,
            normalize_genres_flag,
        )))
    }

    fn omdb_to_info(resp: &OmdbTitleResponse, normalize_genres_flag: bool) -> MetadataInfo {
        let rating = resp.rating_value();
        MetadataInfo {
            genres: normalize_genres_csv(resp.genre.as_deref(), normalize_genres_flag),
            rating,
            rating_source: rating.map(|_| RatingSource::Imdb),
            year: resp.year_value(),
            poster_url: resp.poster.clone().filter(|p| p != "N/A"),
            matched_title: resp.title.clone(),
        }
    }

    async fn tmdb_candidates(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
    ) -> Result<Vec<MetadataCandidate>, String> {
        let key = keys.tmdb_key.as_deref().unwrap_or("");
        let path = if item_type == ItemType::Movie {
            "/search/movie"
        } else {
            "/search/tv"
        };
        let ys = year.map(|y| y.to_string());
        let mut params = vec![("query", title)];
        if let Some(ref y) = ys {
            params.push((
                if item_type == ItemType::Movie {
                    "year"
                } else {
                    "first_air_date_year"
                },
                y.as_str(),
            ));
        }
        let search: TmdbSearchResponse = self
            .tmdb_get(key, path, &params)
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        Ok(search
            .results
            .into_iter()
            .take(8)
            .map(|it| MetadataCandidate {
                title: it.display_title(),
                year: it.year(),
                poster_url: it.poster_path.map(|p| format!("{POSTER_BASE_URL}{p}")),
                rating: it.vote_average.filter(|&v| v > 0.0),
                provider: "TMDB".to_string(),
            })
            .collect())
    }

    async fn omdb_candidates(
        &self,
        item_type: ItemType,
        title: &str,
        year: Option<i32>,
        keys: &ApiKeys,
    ) -> Result<Vec<MetadataCandidate>, String> {
        if self.omdb_exhausted() {
            return Ok(Vec::new());
        }
        let key = keys.omdb_key.as_deref().unwrap_or("");
        let omdb_type = if item_type == ItemType::Movie {
            "movie"
        } else {
            "series"
        };
        let ys = year.map(|y| y.to_string());
        let mut params = vec![("apikey", key), ("s", title), ("type", omdb_type)];
        if let Some(ref y) = ys {
            params.push(("y", y.as_str()));
        }
        let search: OmdbSearchResponse = self
            .client
            .get(OMDB_BASE_URL)
            .query(&params)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        Ok(search
            .search
            .into_iter()
            .take(8)
            .map(|it| MetadataCandidate {
                title: it.title.unwrap_or_default(),
                year: it.year.as_deref().and_then(|y| y.get(0..4)?.parse().ok()),
                poster_url: it.poster.filter(|p| p != "N/A"),
                rating: None,
                provider: "OMDb".to_string(),
            })
            .collect())
    }
}
