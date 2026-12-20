pub mod casing;
pub mod noise;
pub mod normalized_key;
#[cfg(test)]
mod tests;

use casing::TitleCaseMode;
use chrono::Datelike;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ops::RangeInclusive;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathContext {
    pub ancestors: Vec<String>,
    pub source_root_name: Option<String>,
}

impl PathContext {
    #[allow(dead_code)]
    pub fn none() -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorKind {
    EpisodeMarker,
    Year,
    ResolutionFallback,
    NoiseRunFallback,
    FolderContext,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseTrace {
    pub title_range: Option<(usize, usize)>,
    pub anchor_range: Option<(usize, usize)>,
    pub anchor_kind: AnchorKind,
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParseResult {
    Movie {
        file_name: String,
        title: String,
        year: Option<i32>,
        confidence: Confidence,
        trace: ParseTrace,
    },
    Episode {
        file_name: String,
        series_title: String,
        series_year_hint: Option<i32>,
        season: i32,
        episodes: Vec<i32>,
        from_folder_context: bool,
        confidence: Confidence,
        trace: ParseTrace,
    },
    Unrecognized {
        file_name: String,
        reason: String,
        trace: ParseTrace,
    },
}

#[allow(dead_code)]
impl ParseResult {
    pub fn file_name(&self) -> &str {
        match self {
            ParseResult::Movie { file_name, .. }
            | ParseResult::Episode { file_name, .. }
            | ParseResult::Unrecognized { file_name, .. } => file_name,
        }
    }

    pub fn confidence(&self) -> Confidence {
        match self {
            ParseResult::Movie { confidence, .. } | ParseResult::Episode { confidence, .. } => {
                *confidence
            }
            ParseResult::Unrecognized { .. } => Confidence::Low,
        }
    }

    pub fn trace(&self) -> &ParseTrace {
        match self {
            ParseResult::Movie { trace, .. }
            | ParseResult::Episode { trace, .. }
            | ParseResult::Unrecognized { trace, .. } => trace,
        }
    }
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    start: usize,
    end: usize,
}

#[derive(Debug, Clone)]
struct EpisodeHit {
    start_token: usize,
    end_token: usize,
    season: i32,
    episodes: Vec<i32>,
}

struct Cleaned {
    working: String,
    tokens: Vec<Token>,
}

const MAX_EPISODE_RANGE_SPAN: i32 = 50;

static COMBINED_EPISODE_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^S(\d{1,2})[._-]?E(\d{1,3})((?:[._-]?E\d{1,3})*)(?:-(\d{1,3}))?$").unwrap()
});
static SEASON_ONLY_TOKEN_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^S(\d{1,2})$").unwrap());
static EPISODE_ONLY_TOKEN_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^E(\d{1,3})((?:[._-]?E\d{1,3})*)(?:-(\d{1,3}))?$").unwrap());
static X_EPISODE_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(\d{1,2})x(\d{2,3})$").unwrap());
static EXTRA_EPISODE_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^E(\d{1,3})$").unwrap());
static PLAIN_NUMBER_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d{1,3}$").unwrap());
static YEAR_TOKEN_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(19|20)\d{2}$").unwrap());
static EXTRA_EPISODE_NUMBER_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)E(\d{1,3})").unwrap());
static SEASON_WORD_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^Season$").unwrap());
static WHITESPACE_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static BARE_EPISODE_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(?:E|Ep|Episode)?[ ._-]*(\d{1,3})$").unwrap());
static SEASON_FOLDER_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:Season|S)[ ._-]?(\d{1,2})$|^فصل[ ._-]?([0-9۰-۹٠-٩]{1,2})$").unwrap()
});
static SEASON_IN_FOLDER_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[ ._-])S(\d{1,2})(?:[ ._-]|$)").unwrap());
static DUPLICATE_MARKER_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*\(\d{1,2}\)$").unwrap());
static COPY_MARKER_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\s*[-_ ]\s*Copy(\s*\(\d+\))?$").unwrap());
static BRACKET_PREFIX_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\s*\[[^\]]{1,40}\]\s*").unwrap());
static DOMAIN_PREFIX_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^\s*(?:www\.)?[\w-]+\.(?:com|net|org|info|ir|xyz|cc)\b[\s._-]*").unwrap()
});
static ACRONYM_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:\p{L}\.){2,}").unwrap());
static DOMAIN_LIKE_HEAD_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[\w-]+(?:\.[\w-]+)+$").unwrap());

static VIDEO_EXTENSIONS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "ts", "m2ts", "mpg", "mpeg",
        "3gp",
    ]
    .into_iter()
    .collect()
});

#[derive(Debug, Clone)]
pub struct AnchorMediaNameParser {
    pub current_year: i32,
    pub extra_noise_words: HashSet<String>,
    pub title_case_mode: TitleCaseMode,
}

impl Default for AnchorMediaNameParser {
    fn default() -> Self {
        Self {
            current_year: chrono::Utc::now().year(),
            extra_noise_words: HashSet::new(),
            title_case_mode: TitleCaseMode::Smart,
        }
    }
}

impl AnchorMediaNameParser {
    pub fn new(
        current_year: i32,
        extra_noise_words: HashSet<String>,
        title_case_mode: TitleCaseMode,
    ) -> Self {
        Self {
            current_year,
            extra_noise_words,
            title_case_mode,
        }
    }

    pub fn parse(&self, file_name: &str, context: &PathContext) -> ParseResult {
        let cleaned = self.pre_clean(file_name);
        if cleaned.tokens.is_empty() {
            return Self::unrecognized(file_name, "empty name");
        }
        if let Some(res) = self.episode_stage(file_name, context, &cleaned.tokens) {
            return res;
        }
        if let Some(res) = self.detect_movie(file_name, &cleaned.tokens) {
            return res;
        }
        if let Some(res) = self.bare_episode_stage(file_name, context, &cleaned) {
            return res;
        }
        Self::unrecognized(file_name, "no anchor found")
    }

    // ---- Stage B: episode detection -----------------------------------------

    fn episode_stage(
        &self,
        file_name: &str,
        context: &PathContext,
        tokens: &[Token],
    ) -> Option<ParseResult> {
        let hit = self.find_episode_marker(tokens);
        let Some(hit) = hit else {
            return if self.has_season_only_marker(tokens) {
                Some(Self::unrecognized(file_name, "season marker without episode"))
            } else {
                None
            };
        };
        let title_tokens = &tokens[..hit.start_token];
        let (title, year_hint) = self.extract_series_title(title_tokens);
        if let Some(title) = title {
            Some(ParseResult::Episode {
                file_name: file_name.to_string(),
                series_title: self.apply_casing(&title),
                series_year_hint: year_hint,
                season: hit.season,
                episodes: hit.episodes,
                from_folder_context: false,
                confidence: Confidence::High,
                trace: ParseTrace {
                    title_range: Self::range_of(title_tokens),
                    anchor_range: Self::range_of(&tokens[hit.start_token..=hit.end_token]),
                    anchor_kind: AnchorKind::EpisodeMarker,
                    rules: vec!["episode:marker-in-name".to_string()],
                },
            })
        } else {
            self.episode_from_context(file_name, context, Some(hit.season), hit.episodes)
                .or_else(|| {
                    Some(Self::unrecognized(
                        file_name,
                        "episode marker without series title",
                    ))
                })
        }
    }

    fn bare_episode_stage(
        &self,
        file_name: &str,
        context: &PathContext,
        cleaned: &Cleaned,
    ) -> Option<ParseResult> {
        let bare = Self::bare_episode_number(&cleaned.working)?;
        self.episode_from_context(file_name, context, None, vec![bare])
    }

    fn find_episode_marker(&self, tokens: &[Token]) -> Option<EpisodeHit> {
        for i in 0..tokens.len() {
            if let Some(hit) = self.episode_hit_at(tokens, i) {
                return Some(hit);
            }
        }
        None
    }

    fn episode_hit_at(&self, tokens: &[Token], i: usize) -> Option<EpisodeHit> {
        self.combined_episode_hit(tokens, i)
            .or_else(|| self.season_pair_hit(tokens, i))
            .or_else(|| self.x_episode_hit(&tokens[i].text, i))
            .or_else(|| self.season_words_hit(tokens, i))
    }

    fn expand_episode_range(episodes: &mut Vec<i32>, range_end_text: Option<&str>) {
        let Some(range_end) = range_end_text.and_then(|s| s.parse::<i32>().ok()) else {
            return;
        };
        let Some(&first) = episodes.first() else {
            return;
        };
        if range_end <= first || range_end - first > MAX_EPISODE_RANGE_SPAN {
            return;
        }
        for ep in first..=range_end {
            if !episodes.contains(&ep) {
                episodes.push(ep);
            }
        }
        episodes.sort();
    }

    fn combined_episode_hit(&self, tokens: &[Token], i: usize) -> Option<EpisodeHit> {
        let caps = COMBINED_EPISODE_REGEX.captures(&tokens[i].text)?;
        let season: i32 = caps.get(1)?.as_str().parse().ok()?;
        let first_ep: i32 = caps.get(2)?.as_str().parse().ok()?;
        let mut episodes = vec![first_ep];
        if let Some(extras) = caps.get(3) {
            for m in EXTRA_EPISODE_NUMBER_REGEX.captures_iter(extras.as_str()) {
                if let Ok(ep) = m[1].parse::<i32>() {
                    episodes.push(ep);
                }
            }
        }
        Self::expand_episode_range(&mut episodes, caps.get(4).map(|m| m.as_str()));
        let mut end = i;
        while end + 1 < tokens.len() {
            if let Some(extra) = EXTRA_EPISODE_REGEX.captures(&tokens[end + 1].text) {
                if let Ok(ep) = extra[1].parse::<i32>() {
                    episodes.push(ep);
                    end += 1;
                    continue;
                }
            }
            break;
        }
        Some(EpisodeHit {
            start_token: i,
            end_token: end,
            season,
            episodes,
        })
    }

    fn season_pair_hit(&self, tokens: &[Token], i: usize) -> Option<EpisodeHit> {
        let s_caps = SEASON_ONLY_TOKEN_REGEX.captures(&tokens[i].text)?;
        let next = tokens.get(i + 1)?;
        let e_caps = EPISODE_ONLY_TOKEN_REGEX.captures(&next.text)?;
        let season: i32 = s_caps[1].parse().ok()?;
        let first_ep: i32 = e_caps[1].parse().ok()?;
        let mut episodes = vec![first_ep];
        if let Some(extras) = e_caps.get(2) {
            for m in EXTRA_EPISODE_NUMBER_REGEX.captures_iter(extras.as_str()) {
                if let Ok(ep) = m[1].parse::<i32>() {
                    episodes.push(ep);
                }
            }
        }
        Self::expand_episode_range(&mut episodes, e_caps.get(3).map(|m| m.as_str()));
        Some(EpisodeHit {
            start_token: i,
            end_token: i + 1,
            season,
            episodes,
        })
    }

    fn x_episode_hit(&self, text: &str, i: usize) -> Option<EpisodeHit> {
        let caps = X_EPISODE_REGEX.captures(text)?;
        let season: i32 = caps[1].parse().ok()?;
        let ep: i32 = caps[2].parse().ok()?;
        Some(EpisodeHit {
            start_token: i,
            end_token: i,
            season,
            episodes: vec![ep],
        })
    }

    fn season_words_hit(&self, tokens: &[Token], i: usize) -> Option<EpisodeHit> {
        if !tokens[i].text.eq_ignore_ascii_case("Season") {
            return None;
        }
        if i + 3 >= tokens.len() {
            return None;
        }
        let season_tok = &tokens[i + 1];
        let label_tok = &tokens[i + 2];
        let ep_tok = &tokens[i + 3];
        let shape_ok = PLAIN_NUMBER_REGEX.is_match(&season_tok.text)
            && Self::is_episode_label(&label_tok.text)
            && PLAIN_NUMBER_REGEX.is_match(&ep_tok.text);
        if shape_ok {
            Some(EpisodeHit {
                start_token: i,
                end_token: i + 3,
                season: season_tok.text.parse().ok()?,
                episodes: vec![ep_tok.text.parse().ok()?],
            })
        } else {
            None
        }
    }

    fn is_episode_label(text: &str) -> bool {
        text.eq_ignore_ascii_case("Episode")
            || text.eq_ignore_ascii_case("Ep")
            || text.eq_ignore_ascii_case("E")
    }

    fn has_season_only_marker(&self, tokens: &[Token]) -> bool {
        (0..tokens.len()).any(|i| self.season_only_at(tokens, i) || self.season_word_only_at(tokens, i))
    }

    fn season_only_at(&self, tokens: &[Token], i: usize) -> bool {
        if !SEASON_ONLY_TOKEN_REGEX.is_match(&tokens[i].text) {
            return false;
        }
        match tokens.get(i + 1) {
            None => true,
            Some(next) => !EPISODE_ONLY_TOKEN_REGEX.is_match(&next.text),
        }
    }

    fn season_word_only_at(&self, tokens: &[Token], i: usize) -> bool {
        if !SEASON_WORD_REGEX.is_match(&tokens[i].text) {
            return false;
        }
        let Some(next) = tokens.get(i + 1) else {
            return false;
        };
        if !PLAIN_NUMBER_REGEX.is_match(&next.text) {
            return false;
        }
        match tokens.get(i + 2) {
            None => true,
            Some(after) => !Self::is_episode_label(&after.text),
        }
    }

    fn extract_series_title(&self, title_tokens: &[Token]) -> (Option<String>, Option<i32>) {
        if title_tokens.is_empty() {
            return (None, None);
        }
        let last = &title_tokens[title_tokens.len() - 1];
        let year = self.year_value(&last.text);
        if let Some(y) = year {
            if title_tokens.len() > 1 {
                return (Self::join_tokens(&title_tokens[..title_tokens.len() - 1]), Some(y));
            }
        }
        (Self::join_tokens(title_tokens), None)
    }

    // ---- Stage C: movie detection -------------------------------------------

    fn year_search_bound(&self, tokens: &[Token]) -> usize {
        let mut run_start: Option<usize> = None;
        let mut run_len = 0;
        for (idx, token) in tokens.iter().enumerate() {
            if noise::is_resolution(&token.text) {
                return idx;
            }
            if noise::is_year_guard_noise(&token.text) {
                if run_len == 0 {
                    run_start = Some(idx);
                }
                run_len += 1;
                if run_len >= 2 {
                    return run_start.unwrap_or(idx);
                }
            } else {
                run_len = 0;
                run_start = None;
            }
        }
        usize::MAX
    }

    fn detect_movie(&self, file_name: &str, tokens: &[Token]) -> Option<ParseResult> {
        self.movie_by_year(file_name, tokens)
            .or_else(|| self.movie_by_resolution(file_name, tokens))
            .or_else(|| self.movie_by_noise_run(file_name, tokens))
    }

    fn movie_by_year(&self, file_name: &str, tokens: &[Token]) -> Option<ParseResult> {
        let noise_start = self.year_search_bound(tokens);
        let year_idx = (0..tokens.len())
            .filter(|&idx| idx > 0 && idx < noise_start && self.year_value(&tokens[idx].text).is_some())
            .last()?;
        let title = Self::join_tokens(&tokens[..year_idx])?;
        Some(ParseResult::Movie {
            file_name: file_name.to_string(),
            title: self.apply_casing(&title),
            year: self.year_value(&tokens[year_idx].text),
            confidence: Confidence::High,
            trace: ParseTrace {
                title_range: Self::range_of(&tokens[..year_idx]),
                anchor_range: Self::range_of(&tokens[year_idx..=year_idx]),
                anchor_kind: AnchorKind::Year,
                rules: vec!["movie:last-year-before-noise".to_string()],
            },
        })
    }

    fn movie_by_resolution(&self, file_name: &str, tokens: &[Token]) -> Option<ParseResult> {
        let res_idx = tokens.iter().position(|t| noise::is_resolution(&t.text))?;
        if res_idx == 0 {
            return None;
        }
        let title = Self::join_tokens(&tokens[..res_idx])?;
        Some(ParseResult::Movie {
            file_name: file_name.to_string(),
            title: self.apply_casing(&title),
            year: None,
            confidence: Confidence::Medium,
            trace: ParseTrace {
                title_range: Self::range_of(&tokens[..res_idx]),
                anchor_range: Self::range_of(&tokens[res_idx..=res_idx]),
                anchor_kind: AnchorKind::ResolutionFallback,
                rules: vec!["movie:resolution-fallback".to_string()],
            },
        })
    }

    fn movie_by_noise_run(&self, file_name: &str, tokens: &[Token]) -> Option<ParseResult> {
        let extra: HashSet<String> = self
            .extra_noise_words
            .iter()
            .map(|w| w.to_lowercase())
            .collect();
        let mut run_start = 0usize;
        let mut run_len = 0usize;
        for (i, tok) in tokens.iter().enumerate() {
            if noise::is_noise(&tok.text, &extra) {
                if run_len == 0 {
                    run_start = i;
                }
                run_len += 1;
                if run_len >= 2 {
                    break;
                }
            } else {
                run_len = 0;
            }
        }
        if run_len < 2 || run_start == 0 {
            return None;
        }
        let title = Self::join_tokens(&tokens[..run_start])?;
        Some(ParseResult::Movie {
            file_name: file_name.to_string(),
            title: self.apply_casing(&title),
            year: None,
            confidence: Confidence::Medium,
            trace: ParseTrace {
                title_range: Self::range_of(&tokens[..run_start]),
                anchor_range: Self::range_of(&tokens[run_start..run_start + 2]),
                anchor_kind: AnchorKind::NoiseRunFallback,
                rules: vec!["movie:noise-run-fallback".to_string()],
            },
        })
    }

    // ---- Stage E: folder context --------------------------------------------

    fn bare_episode_number(working: &str) -> Option<i32> {
        let trimmed = working.trim();
        if trimmed.is_empty() {
            return None;
        }
        let caps = BARE_EPISODE_REGEX.captures(trimmed)?;
        caps[1].parse().ok()
    }

    fn episode_from_context(
        &self,
        file_name: &str,
        context: &PathContext,
        season_from_name: Option<i32>,
        episodes: Vec<i32>,
    ) -> Option<ParseResult> {
        let mut season = season_from_name;
        let mut title: Option<String> = None;
        let mut used_root = false;
        for folder in &context.ancestors {
            let (s, t) = self.scan_ancestor_folder(folder, season);
            season = s;
            if t.is_some() {
                title = t;
                break;
            }
        }
        if title.is_none() {
            if let Some(root) = &context.source_root_name {
                title = self.clean_folder_title(root);
                used_root = true;
                if season.is_none() {
                    season = self.season_from_folder_name(root);
                }
            }
        }
        let resolved_title = title?;
        let resolved_season = season?;
        Some(ParseResult::Episode {
            file_name: file_name.to_string(),
            series_title: self.apply_casing(&resolved_title),
            series_year_hint: None,
            season: resolved_season,
            episodes,
            from_folder_context: true,
            confidence: if used_root {
                Confidence::Low
            } else {
                Confidence::Medium
            },
            trace: ParseTrace {
                title_range: None,
                anchor_range: None,
                anchor_kind: AnchorKind::FolderContext,
                rules: vec!["episode:folder-context".to_string()],
            },
        })
    }

    fn scan_ancestor_folder(
        &self,
        folder: &str,
        season_in: Option<i32>,
    ) -> (Option<i32>, Option<String>) {
        if let Some(caps) = SEASON_FOLDER_REGEX.captures(folder.trim()) {
            let s = season_in.or_else(|| Self::season_from_season_folder_match(&caps));
            return (s, None);
        }
        let mut season = season_in;
        if let Some(folder_title) = self.clean_folder_title(folder) {
            if season.is_none() {
                season = self.season_from_folder_name(folder);
            }
            return (season, Some(folder_title));
        }
        if season.is_none() {
            season = self.season_from_folder_name(folder);
        }
        (season, None)
    }

    fn season_from_season_folder_match(caps: &regex::Captures<'_>) -> Option<i32> {
        let digits = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        normalized_key::fold_digits(digits).parse().ok()
    }

    fn season_from_folder_name(&self, folder: &str) -> Option<i32> {
        if let Some(caps) = SEASON_FOLDER_REGEX.captures(folder.trim()) {
            return Self::season_from_season_folder_match(&caps);
        }
        let tokens = Self::tokenize(folder);
        for tok in &tokens {
            if let Some(caps) = SEASON_ONLY_TOKEN_REGEX.captures(&tok.text) {
                return caps[1].parse().ok();
            }
        }
        SEASON_IN_FOLDER_REGEX
            .captures(folder)
            .and_then(|c| c[1].parse().ok())
    }

    fn clean_folder_title(&self, folder: &str) -> Option<String> {
        let tokens = Self::tokenize(folder);
        if tokens.is_empty() {
            return None;
        }
        let mut cut = tokens.len();
        for (i, tok) in tokens.iter().enumerate() {
            if self.is_title_cut_token(&tok.text, i) {
                cut = i;
                break;
            }
        }
        let title_tokens = &tokens[..cut];
        if title_tokens.is_empty() {
            return None;
        }
        if SEASON_FOLDER_REGEX.is_match(folder.trim()) {
            return None;
        }
        Self::join_tokens(title_tokens)
    }

    fn is_title_cut_token(&self, text: &str, index: usize) -> bool {
        COMBINED_EPISODE_REGEX.is_match(text)
            || SEASON_ONLY_TOKEN_REGEX.is_match(text)
            || (self.year_value(text).is_some() && index > 0)
            || noise::is_resolution(text)
    }

    // ---- Stage A: pre-clean & tokenize --------------------------------------

    fn pre_clean(&self, file_name: &str) -> Cleaned {
        let mut name = file_name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(file_name)
            .to_string();

        // 1. Strip known video extension
        if let Some(dot) = name.rfind('.') {
            if dot > 0 {
                let ext = name[dot + 1..].to_lowercase();
                if VIDEO_EXTENSIONS.contains(ext.as_str()) {
                    name.truncate(dot);
                }
            }
        }

        // 2. Downloader duplicate markers
        name = DUPLICATE_MARKER_REGEX.replace(&name, "").into_owned();
        name = COPY_MARKER_REGEX.replace(&name, "").into_owned();

        // 3. Leading promo prefixes
        let stripped_bracket = BRACKET_PREFIX_REGEX.replace(&name, "").into_owned();
        if stripped_bracket != name && self.has_any_anchor(&stripped_bracket) {
            name = stripped_bracket;
        }
        name = self.strip_domain_prefix(&name);

        // 4. Unicode NFC
        name = name.nfc().collect();
        let tokens = Self::tokenize(&name);
        Cleaned {
            working: name,
            tokens,
        }
    }

    fn strip_domain_prefix(&self, name: &str) -> String {
        if name.len() >= 4 && name[..4].eq_ignore_ascii_case("www.") {
            let stripped = DOMAIN_PREFIX_REGEX.replace(name, "").into_owned();
            if stripped != name
                && !stripped.trim().is_empty()
                && self.has_anchor_after_title_token(&stripped)
            {
                return stripped;
            }
            return name.to_string();
        }
        if let Some(dash_index) = name.find(" - ") {
            if dash_index > 0 {
                let head = name[..dash_index].trim();
                if DOMAIN_LIKE_HEAD_REGEX.is_match(head) {
                    let stripped = &name[dash_index + 3..];
                    if !stripped.trim().is_empty() && self.has_anchor_after_title_token(stripped) {
                        return stripped.to_string();
                    }
                }
            }
        }
        name.to_string()
    }

    fn has_any_anchor(&self, s: &str) -> bool {
        let tokens = Self::tokenize(s);
        if self.find_episode_marker(&tokens).is_some() {
            return true;
        }
        tokens.iter().any(|t| self.year_value(&t.text).is_some())
    }

    fn has_anchor_after_title_token(&self, s: &str) -> bool {
        let tokens = Self::tokenize(s);
        let ep_idx = self.find_episode_marker(&tokens).map(|h| h.start_token);
        let year_idx = tokens
            .iter()
            .position(|t| self.year_value(&t.text).is_some());
        let anchor_idx = match (ep_idx, year_idx) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        anchor_idx.is_some_and(|idx| idx >= 1)
    }

    fn tokenize(s: &str) -> Vec<Token> {
        let protected_spans: Vec<RangeInclusive<usize>> = ACRONYM_REGEX
            .find_iter(s)
            .filter_map(|m| {
                let start_char = s[..m.start()].chars().count();
                let end_char = s[..m.end()].chars().count();
                if end_char >= 2 && start_char <= end_char - 2 {
                    Some(start_char..=(end_char - 2))
                } else {
                    None
                }
            })
            .collect();

        let replaced = s.replace(" - ", " . ");
        let chars: Vec<char> = replaced.chars().collect();
        let mut tokens = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            if Self::is_separator_at(&chars, i, &protected_spans) {
                i += 1;
                continue;
            }
            let mut j = i;
            while j < chars.len() && !Self::is_separator_at(&chars, j, &protected_spans) {
                j += 1;
            }
            let text: String = chars[i..j].iter().collect();
            let trimmed = text.trim_matches('-');
            if !trimmed.is_empty() {
                let lead_dashes = text.chars().take_while(|&c| c == '-').count();
                let trimmed_len = trimmed.chars().count();
                tokens.push(Token {
                    text: trimmed.to_string(),
                    start: i + lead_dashes,
                    end: i + lead_dashes + trimmed_len,
                });
            }
            i = j;
        }
        tokens
    }

    fn is_separator_at(
        chars: &[char],
        pos: usize,
        protected_spans: &[RangeInclusive<usize>],
    ) -> bool {
        let c = chars[pos];
        let is_sep = matches!(c, ' ' | '\t' | '.' | '_' | '[' | ']' | '(' | ')' | '{' | '}');
        is_sep && !protected_spans.iter().any(|span| span.contains(&pos))
    }

    // ---- Helpers ------------------------------------------------------------

    fn year_value(&self, token: &str) -> Option<i32> {
        if !YEAR_TOKEN_REGEX.is_match(token) {
            return None;
        }
        let val: i32 = token.parse().ok()?;
        if (1900..=self.current_year + 1).contains(&val) {
            Some(val)
        } else {
            None
        }
    }

    fn join_tokens(tokens: &[Token]) -> Option<String> {
        if tokens.is_empty() {
            return None;
        }
        let raw = tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let squashed = WHITESPACE_REGEX.replace_all(&raw, " ");
        let trimmed = squashed.trim_matches(|c| matches!(c, ' ' | '-' | '–' | '_' | '.'));
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }

    fn range_of(tokens: &[Token]) -> Option<(usize, usize)> {
        let first = tokens.first()?;
        let last = tokens.last()?;
        Some((first.start, last.end.saturating_sub(1)))
    }

    fn apply_casing(&self, title: &str) -> String {
        casing::apply(title, self.title_case_mode)
    }

    fn unrecognized(file_name: &str, reason: &str) -> ParseResult {
        ParseResult::Unrecognized {
            file_name: file_name.to_string(),
            reason: reason.to_string(),
            trace: ParseTrace {
                title_range: None,
                anchor_range: None,
                anchor_kind: AnchorKind::None,
                rules: vec![format!("unrecognized:{reason}")],
            },
        }
    }
}
