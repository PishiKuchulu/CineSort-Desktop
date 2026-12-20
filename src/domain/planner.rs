use crate::domain::naming::{self, NamingOptions, MOVIE_ROOT, SERIES_ROOT};
use crate::domain::scan_rules::{self, ScanSettings};
use crate::domain::{FileRef, ScannedFile};
use crate::parser::{normalized_key, Confidence, ParseResult};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RatingSource {
    Imdb,
    Tmdb,
    Omdb,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MetadataInfo {
    pub genres: Vec<String>,
    pub rating: Option<f64>,
    pub rating_source: Option<RatingSource>,
    pub year: Option<i32>,
    pub poster_url: Option<String>,
    pub matched_title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemType {
    Movie,
    Episode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleOverride {
    pub normalized_key: String,
    pub item_type: ItemType,
    pub corrected_title: String,
    pub corrected_year: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlannedStatus {
    Ready,
    AlreadyOrganized,
    Conflict,
    NeedsReview,
    Skipped,
    RecentlyModified,
}

impl PlannedStatus {
    pub const ALL: [PlannedStatus; 6] = [
        PlannedStatus::Ready,
        PlannedStatus::Conflict,
        PlannedStatus::NeedsReview,
        PlannedStatus::RecentlyModified,
        PlannedStatus::AlreadyOrganized,
        PlannedStatus::Skipped,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictChoice {
    Skip,
    KeepBoth,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExistingFileInfo {
    pub size: u64,
    pub last_modified: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedItem {
    pub id: String,
    pub scanned: ScannedFile,
    pub companions: Vec<FileRef>,
    pub effective: Option<ParseResult>,
    pub item_type: Option<ItemType>,
    pub target_segments: Vec<String>,
    pub target_file_name: String,
    pub status: PlannedStatus,
    pub selected: bool,
    pub warnings: Vec<String>,
    pub metadata: Option<MetadataInfo>,
    pub cross_volume: bool,
    pub skip_reason: Option<String>,
    pub existing_target: Option<ExistingFileInfo>,
}

impl PlannedItem {
    pub fn size_bytes(&self) -> u64 {
        self.scanned.file.size + self.companions.iter().map(|c| c.size).sum::<u64>()
    }

    pub fn target_path(&self) -> String {
        if self.target_segments.is_empty() {
            self.target_file_name.clone()
        } else {
            format!("{}/{}", self.target_segments.join("/"), self.target_file_name)
        }
    }

    #[allow(dead_code)]
    pub fn target_folder_path(&self) -> String {
        self.target_segments.join("/")
    }

    pub fn display_title(&self) -> String {
        match &self.effective {
            Some(ParseResult::Movie { title, year, .. }) => match year {
                Some(y) => format!("{title} ({y})"),
                None => title.clone(),
            },
            Some(ParseResult::Episode {
                series_title,
                season,
                episodes,
                ..
            }) => {
                let eps = episodes
                    .iter()
                    .map(|e| format!("{e:02}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{series_title} — S{season:02}E{eps}")
            }
            _ => self.scanned.file.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DestinationSnapshot {
    pub folders: HashSet<String>,
    pub files: HashSet<String>,
    pub file_details: HashMap<String, ExistingFileInfo>,
    pub volume: String,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct PlanInput {
    pub items: Vec<ScannedFile>,
    pub parse_results: HashMap<String, ParseResult>,
    pub metadata_by_key: HashMap<String, MetadataInfo>,
    pub naming: NamingOptions,
    pub overrides: Vec<TitleOverride>,
    pub destination: DestinationSnapshot,
    pub conflict_choices: HashMap<String, ConflictChoice>,
    pub recently_modified_ids: HashSet<String>,
    pub scan_settings: ScanSettings,
}

static FOLDER_YEAR_REGEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"\(((?:19|20)\d{2})\)").unwrap());

pub struct OrganizePlanner;

impl OrganizePlanner {
    pub fn plan(input: &PlanInput) -> Vec<PlannedItem> {
        let override_by_key: HashMap<&str, &TitleOverride> = input
            .overrides
            .iter()
            .map(|o| (o.normalized_key.as_str(), o))
            .collect();
        let companion_owners = Self::assign_companion_owners(input);
        let raw_staged: Vec<PlannedItem> = input
            .items
            .iter()
            .map(|it| Self::staged_item(it, input, &override_by_key, &companion_owners))
            .collect();
        let staged = Self::unify_folder_names(raw_staged);

        let mut target_counts: HashMap<String, usize> = HashMap::new();
        for item in &staged {
            if item.status != PlannedStatus::Skipped && item.status != PlannedStatus::NeedsReview {
                *target_counts.entry(item.target_path()).or_insert(0) += 1;
            }
        }
        let all_targets: HashSet<String> = staged.iter().map(|i| i.target_path()).collect();
        let mut handed_out: HashSet<String> = HashSet::new();

        staged
            .into_iter()
            .map(|item| {
                let inactive = matches!(
                    item.status,
                    PlannedStatus::Skipped
                        | PlannedStatus::AlreadyOrganized
                        | PlannedStatus::RecentlyModified
                        | PlannedStatus::NeedsReview
                );
                if inactive {
                    return item;
                }
                let t_path = item.target_path();
                let exists_in_dest = input.destination.files.contains(&t_path);
                let duplicated = target_counts.get(&t_path).copied().unwrap_or(0) > 1;
                if !exists_in_dest && !duplicated {
                    return item;
                }
                let mut with_ctx = item;
                if exists_in_dest {
                    with_ctx.existing_target = input.destination.file_details.get(&t_path).cloned();
                }
                let keep_both_first_dup = input.conflict_choices.get(&with_ctx.id)
                    == Some(&ConflictChoice::KeepBoth)
                    && duplicated
                    && !exists_in_dest
                    && !handed_out.contains(&t_path);
                if keep_both_first_dup {
                    handed_out.insert(t_path);
                    return with_ctx;
                }
                let orig_name = with_ctx.target_file_name.clone();
                let resolved = Self::resolve_conflict(
                    with_ctx,
                    input,
                    exists_in_dest,
                    &all_targets,
                    &handed_out,
                );
                if resolved.status == PlannedStatus::Ready && resolved.target_file_name != orig_name
                {
                    handed_out.insert(resolved.target_path());
                }
                resolved
            })
            .collect()
    }

    pub fn free_space_shortfall(
        planned: &[PlannedItem],
        destination: &DestinationSnapshot,
    ) -> Option<u64> {
        let free = destination.free_bytes?;
        let needed: u64 = planned
            .iter()
            .filter(|i| i.selected && i.status == PlannedStatus::Ready && i.cross_volume)
            .map(|i| i.size_bytes())
            .sum();
        if needed > free {
            Some(needed - free)
        } else {
            None
        }
    }

    pub fn apply_persisted_overrides(
        results: &HashMap<String, ParseResult>,
        overrides: &[TitleOverride],
    ) -> HashMap<String, ParseResult> {
        if overrides.is_empty() {
            return results.clone();
        }
        let by_key: HashMap<&str, &TitleOverride> = overrides
            .iter()
            .map(|o| (o.normalized_key.as_str(), o))
            .collect();
        results
            .iter()
            .map(|(id, raw)| (id.clone(), Self::apply_override(raw, &by_key)))
            .collect()
    }

    fn unify_key(item: &PlannedItem) -> Option<String> {
        if item.target_segments.len() < 2 {
            return None;
        }
        match &item.effective {
            Some(ParseResult::Movie { title, year, .. }) => Some(format!(
                "{}|{}|{}",
                item.target_segments[0],
                normalized_key::of(title),
                year.map(|y| y.to_string()).unwrap_or_default()
            )),
            Some(ParseResult::Episode { series_title, .. }) => Some(format!(
                "{}|{}",
                item.target_segments[0],
                normalized_key::of(series_title)
            )),
            _ => None,
        }
    }

    fn canonical_folders(items: &[PlannedItem]) -> HashMap<String, String> {
        let mut canonical = HashMap::new();
        let mut hinted_series = HashSet::new();
        for item in items {
            let Some(key) = Self::unify_key(item) else {
                continue;
            };
            let hinted = matches!(
                &item.effective,
                Some(ParseResult::Episode {
                    series_year_hint: Some(_),
                    ..
                })
            );
            if !canonical.contains_key(&key) || (hinted && !hinted_series.contains(&key)) {
                canonical.insert(key.clone(), item.target_segments[1].clone());
                if hinted {
                    hinted_series.insert(key);
                }
            }
        }
        canonical
    }

    fn unify_folder_names(items: Vec<PlannedItem>) -> Vec<PlannedItem> {
        let canonical = Self::canonical_folders(&items);
        items
            .into_iter()
            .map(|mut item| {
                if let Some(key) = Self::unify_key(&item) {
                    if let Some(folder) = canonical.get(&key) {
                        if item.target_segments[1] != *folder {
                            item.target_segments[1] = folder.clone();
                        }
                    }
                }
                item
            })
            .collect()
    }

    fn rename_companions(item: &PlannedItem, candidate: &str) -> Vec<FileRef> {
        let base = match item.scanned.file.name.rfind('.') {
            Some(i) if i > 0 => &item.scanned.file.name[..i],
            _ => return item.companions.clone(),
        };
        let new_base = match candidate.rfind('.') {
            Some(i) => &candidate[..i],
            None => candidate,
        };
        let prefix = format!("{base}.");
        item.companions
            .iter()
            .map(|c| {
                if c.name.starts_with(&prefix) {
                    let mut cloned = c.clone();
                    cloned.name = format!("{new_base}{}", &c.name[base.len()..]);
                    cloned
                } else {
                    c.clone()
                }
            })
            .collect()
    }

    fn resolve_conflict(
        mut item: PlannedItem,
        input: &PlanInput,
        exists_in_dest: bool,
        all_targets: &HashSet<String>,
        handed_out: &HashSet<String>,
    ) -> PlannedItem {
        match input.conflict_choices.get(&item.id) {
            Some(ConflictChoice::Skip) => {
                item.status = PlannedStatus::Skipped;
                item.selected = false;
                item.skip_reason = Some("conflict: skipped by user".to_string());
                item
            }
            Some(ConflictChoice::KeepBoth) => {
                let mut taken: HashSet<String> = input.destination.files.clone();
                taken.extend(all_targets.iter().cloned());
                taken.extend(handed_out.iter().cloned());
                let mut n = 1usize;
                let candidate = loop {
                    let cand = Self::suffixed_name(&item.scanned.file.name, n);
                    let path = if item.target_segments.is_empty() {
                        cand.clone()
                    } else {
                        format!("{}/{cand}", item.target_segments.join("/"))
                    };
                    if !taken.contains(&path) {
                        break cand;
                    }
                    n += 1;
                };
                if exists_in_dest || candidate != item.scanned.file.name {
                    item.companions = Self::rename_companions(&item, &candidate);
                    item.target_file_name = candidate.clone();
                    item.status = PlannedStatus::Ready;
                    item.selected = true;
                    item.warnings
                        .push(format!("conflict: kept both as {candidate}"));
                    item
                } else {
                    item.status = PlannedStatus::Conflict;
                    item.selected = false;
                    item
                }
            }
            None => {
                item.status = PlannedStatus::Conflict;
                item.selected = false;
                item
            }
        }
    }

    fn suffixed_name(name: &str, n: usize) -> String {
        match name.rfind('.') {
            Some(dot) if dot > 0 => format!("{} ({n}){}", &name[..dot], &name[dot..]),
            _ => format!("{name} ({n})"),
        }
    }

    fn assign_companion_owners(input: &PlanInput) -> HashMap<String, String> {
        if !input.scan_settings.move_companions {
            return HashMap::new();
        }
        let mut owner: HashMap<String, String> = HashMap::new();
        let mut owner_base_len: HashMap<String, usize> = HashMap::new();
        for item in &input.items {
            let base_len = match item.file.name.rfind('.') {
                Some(i) => i,
                None => item.file.name.len(),
            };
            for sibling in &item.siblings {
                if !scan_rules::is_companion_of(&sibling.name, &item.file.name, &input.scan_settings)
                {
                    continue;
                }
                let replace = match owner.get(&sibling.id) {
                    None => true,
                    Some(curr_owner) => {
                        let curr_len = owner_base_len.get(&sibling.id).copied().unwrap_or(0);
                        base_len > curr_len
                            || (base_len == curr_len && item.file.id.as_str() < curr_owner.as_str())
                    }
                };
                if replace {
                    owner.insert(sibling.id.clone(), item.file.id.clone());
                    owner_base_len.insert(sibling.id.clone(), base_len);
                }
            }
        }
        owner
    }

    fn staged_item(
        scanned: &ScannedFile,
        input: &PlanInput,
        override_by_key: &HashMap<&str, &TitleOverride>,
        companion_owners: &HashMap<String, String>,
    ) -> PlannedItem {
        let raw = input.parse_results.get(&scanned.file.id);
        let companions = if input.scan_settings.move_companions {
            scanned
                .siblings
                .iter()
                .filter(|s| {
                    scan_rules::is_companion_of(&s.name, &scanned.file.name, &input.scan_settings)
                        && companion_owners
                            .get(&s.id)
                            .is_some_and(|o| o == &scanned.file.id)
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let mut base = PlannedItem {
            id: scanned.file.id.clone(),
            scanned: scanned.clone(),
            companions,
            effective: None,
            item_type: None,
            target_segments: Vec::new(),
            target_file_name: scanned.file.name.clone(),
            status: PlannedStatus::NeedsReview,
            selected: false,
            warnings: Vec::new(),
            metadata: None,
            cross_volume: scanned.source_volume != input.destination.volume,
            skip_reason: None,
            existing_target: None,
        };

        if input.recently_modified_ids.contains(&scanned.file.id) {
            base.status = PlannedStatus::RecentlyModified;
            return base;
        }

        match raw {
            None => {
                base.warnings.push("unrecognized".to_string());
                base
            }
            Some(ParseResult::Unrecognized {
                file_name, trace, ..
            }) => {
                let base_name = match scanned.file.name.rfind('.') {
                    Some(i) => &scanned.file.name[..i],
                    None => &scanned.file.name,
                };
                let rescue_key = normalized_key::of(base_name);
                if let Some(rescue) = override_by_key.get(rescue_key.as_str()) {
                    if rescue.item_type == ItemType::Movie {
                        let rescued = ParseResult::Movie {
                            file_name: file_name.clone(),
                            title: rescue.corrected_title.clone(),
                            year: rescue.corrected_year,
                            confidence: Confidence::Medium,
                            trace: trace.clone(),
                        };
                        return Self::stage_movie(base, scanned, rescued, input);
                    }
                }
                base.warnings.push("unrecognized".to_string());
                base
            }
            Some(parsed) => {
                let effective = Self::apply_override(parsed, override_by_key);
                match effective {
                    ParseResult::Movie { .. } => Self::stage_movie(base, scanned, effective, input),
                    ParseResult::Episode { .. } => {
                        Self::stage_episode(base, scanned, effective, input)
                    }
                    ParseResult::Unrecognized { .. } => base,
                }
            }
        }
    }

    fn apply_override(
        raw: &ParseResult,
        override_by_key: &HashMap<&str, &TitleOverride>,
    ) -> ParseResult {
        match raw {
            ParseResult::Movie {
                file_name,
                title,
                year,
                confidence,
                trace,
            } => {
                let key = normalized_key::movie_key(title, *year);
                if let Some(ov) = override_by_key.get(key.as_str()) {
                    if ov.item_type == ItemType::Movie {
                        return ParseResult::Movie {
                            file_name: file_name.clone(),
                            title: ov.corrected_title.clone(),
                            year: ov.corrected_year.or(*year),
                            confidence: *confidence,
                            trace: trace.clone(),
                        };
                    }
                }
                raw.clone()
            }
            ParseResult::Episode {
                file_name,
                series_title,
                series_year_hint,
                season,
                episodes,
                from_folder_context,
                confidence,
                trace,
            } => {
                let key = normalized_key::series_key(series_title);
                if let Some(ov) = override_by_key.get(key.as_str()) {
                    if ov.item_type == ItemType::Episode {
                        return ParseResult::Episode {
                            file_name: file_name.clone(),
                            series_title: ov.corrected_title.clone(),
                            series_year_hint: ov.corrected_year.or(*series_year_hint),
                            season: *season,
                            episodes: episodes.clone(),
                            from_folder_context: *from_folder_context,
                            confidence: *confidence,
                            trace: trace.clone(),
                        };
                    }
                }
                raw.clone()
            }
            ParseResult::Unrecognized { .. } => raw.clone(),
        }
    }

    fn stage_movie(
        base: PlannedItem,
        scanned: &ScannedFile,
        movie: ParseResult,
        input: &PlanInput,
    ) -> PlannedItem {
        let (title, year) = match &movie {
            ParseResult::Movie { title, year, .. } => (title.clone(), *year),
            _ => unreachable!(),
        };
        let key = normalized_key::movie_key(&title, year);
        let metadata = input.metadata_by_key.get(&key).cloned();
        let effective_year = year.or_else(|| {
            if input.naming.fill_missing_year {
                metadata.as_ref().and_then(|m| m.year)
            } else {
                None
            }
        });
        let folder_name = naming::movie_folder_name(
            &title,
            effective_year,
            metadata.as_ref().map(|m| m.genres.as_slice()).unwrap_or(&[]),
            metadata.as_ref().and_then(|m| m.rating),
            &input.naming,
        );
        let existing = Self::find_existing_movie(&input.destination, &title, effective_year);
        let segments = vec![MOVIE_ROOT.to_string(), existing.unwrap_or(folder_name)];
        Self::finish_staging(base, scanned, movie, ItemType::Movie, segments, metadata)
    }

    fn stage_episode(
        base: PlannedItem,
        scanned: &ScannedFile,
        episode: ParseResult,
        input: &PlanInput,
    ) -> PlannedItem {
        let (series_title, year_hint, season) = match &episode {
            ParseResult::Episode {
                series_title,
                series_year_hint,
                season,
                ..
            } => (series_title.clone(), *series_year_hint, *season),
            _ => unreachable!(),
        };
        let key = normalized_key::series_key(&series_title);
        let metadata = input.metadata_by_key.get(&key).cloned();
        let folder_name = naming::series_folder_name(
            &series_title,
            year_hint,
            metadata.as_ref().map(|m| m.genres.as_slice()).unwrap_or(&[]),
            metadata.as_ref().and_then(|m| m.rating),
            &input.naming,
        );
        let existing = Self::find_existing(&input.destination, SERIES_ROOT, &key);
        let segments = vec![
            SERIES_ROOT.to_string(),
            existing.unwrap_or(folder_name),
            naming::season_folder_name(season),
        ];
        Self::finish_staging(base, scanned, episode, ItemType::Episode, segments, metadata)
    }

    fn finish_staging(
        mut base: PlannedItem,
        scanned: &ScannedFile,
        effective: ParseResult,
        item_type: ItemType,
        segments: Vec<String>,
        metadata: Option<MetadataInfo>,
    ) -> PlannedItem {
        let confidence = effective.confidence();
        let already_there = scanned
            .location_in_destination
            .as_ref()
            .is_some_and(|loc| loc == &segments);
        let empty_folder = segments.get(1).is_none_or(|s| s.trim().is_empty());
        let status = if empty_folder {
            PlannedStatus::NeedsReview
        } else if already_there {
            PlannedStatus::AlreadyOrganized
        } else if confidence == Confidence::Low {
            PlannedStatus::NeedsReview
        } else {
            PlannedStatus::Ready
        };
        if empty_folder {
            base.warnings
                .push("naming: title produces an empty folder name".to_string());
        }
        base.effective = Some(effective);
        base.item_type = Some(item_type);
        base.target_segments = segments;
        base.status = status;
        base.selected = status == PlannedStatus::Ready;
        base.metadata = metadata;
        base
    }

    fn find_existing(dest: &DestinationSnapshot, root: &str, key: &str) -> Option<String> {
        let mut candidates: Vec<&str> = dest
            .folders
            .iter()
            .filter_map(|f| {
                let parts: Vec<&str> = f.split('/').collect();
                if parts.len() == 2 && parts[0] == root {
                    Some(parts[1])
                } else {
                    None
                }
            })
            .collect();
        candidates.sort();
        candidates
            .into_iter()
            .find(|folder| naming::existing_folder_matches(folder, key))
            .map(String::from)
    }

    fn find_existing_movie(
        dest: &DestinationSnapshot,
        title: &str,
        year: Option<i32>,
    ) -> Option<String> {
        let title_key = normalized_key::of(title);
        let mut candidates: Vec<&str> = dest
            .folders
            .iter()
            .filter_map(|f| {
                let parts: Vec<&str> = f.split('/').collect();
                if parts.len() == 2 && parts[0] == MOVIE_ROOT {
                    Some(parts[1])
                } else {
                    None
                }
            })
            .collect();
        candidates.sort();
        candidates
            .into_iter()
            .find(|folder_name| {
                if !naming::existing_folder_matches(folder_name, &title_key) {
                    return false;
                }
                let folder_year = FOLDER_YEAR_REGEX
                    .captures(folder_name)
                    .and_then(|c| c[1].parse::<i32>().ok());
                match (folder_year, year) {
                    (Some(fy), Some(y)) => fy == y,
                    _ => true,
                }
            })
            .map(String::from)
    }
}
