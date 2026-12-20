use crate::data::db::SqliteStore;
use crate::data::file_store::{dir_ref_of, DesktopStorageGateway};
use crate::data::metadata::{ApiKeys, DesktopMetadataService, MetadataQuery, RatingSourcePreference};
use crate::data::poster::download_posters_for_run;
use crate::data::settings::SourceEntry;
use crate::domain::executor::{ExecutionProgress, ExecutionReport, OrganizeExecutor};
use crate::domain::naming::NamingOptions;
use crate::domain::planner::{
    ConflictChoice, DestinationSnapshot, ExistingFileInfo, ItemType, MetadataInfo, OrganizePlanner,
    PlanInput, PlannedItem, TitleOverride,
};
use crate::domain::scan_rules::{self, ScanDisposition, ScanSettings};
use crate::domain::undo::{UndoExecutor, UndoReport};
use crate::domain::{DirRef, EntryRef, ScannedFile, StorageGateway};
use crate::parser::{casing::TitleCaseMode, normalized_key, AnchorMediaNameParser, ParseResult, PathContext};
use chrono::{Datelike, Utc};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct SessionPlan {
    pub items: Vec<PlannedItem>,
    pub videos_found: usize,
    pub scanned_entries: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
    pub issue_samples: Vec<String>,
    pub destination_name: String,
    pub destination_free_bytes: Option<u64>,
    pub metadata_enriched_count: usize,
}

#[derive(Debug, Clone)]
pub struct ScanContext {
    pub found: Vec<ScannedFile>,
    pub parse_results: HashMap<String, ParseResult>,
    pub recently_modified: HashSet<String>,
    pub destination: PathBuf,
    pub scanned_entries: usize,
    pub skipped: usize,
    pub failed: usize,
    pub issues: Vec<String>,
}

#[derive(Clone)]
pub struct OrganizeSession {
    pub gateway: DesktopStorageGateway,
    pub store: SqliteStore,
    pub metadata: DesktopMetadataService,
}

impl OrganizeSession {
    pub fn new(store: SqliteStore) -> Self {
        let metadata = DesktopMetadataService::new(store.clone());
        Self {
            gateway: DesktopStorageGateway::new(),
            store,
            metadata,
        }
    }

    pub async fn scan_and_plan(
        &self,
        sources: &[SourceEntry],
        destination: &Path,
        scan_settings: &ScanSettings,
        naming: &NamingOptions,
        api_keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres: bool,
        cancel_flag: &AtomicBool,
    ) -> Result<(ScanContext, SessionPlan), String> {
        // Ensure destination root exists (F-02)
        std::fs::create_dir_all(destination)
            .map_err(|e| format!("Cannot prepare destination folder: {e}"))?;

        let now = Utc::now().timestamp_millis();
        let mut exclude = HashSet::new();
        for src in sources {
            if destination.starts_with(&src.path) {
                exclude.insert(destination.to_path_buf());
            }
        }

        let mut found = Vec::new();
        let mut root_names: HashMap<String, String> = HashMap::new();
        let mut recently_modified = HashSet::new();
        let mut scanned_entries = 0usize;
        let mut skipped = 0usize;
        let mut failed = 0usize;
        let mut issues = Vec::new();

        for src in sources {
            let depth = scan_rules::effective_depth(src.max_depth, scan_settings.max_depth);
            let recursive = src.include_subfolders && scan_settings.include_subfolders;
            let root_name = src
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| src.path.to_string_lossy().to_string());

            let res = self.gateway.scan_source_cancellable(
                &src.path,
                recursive,
                depth,
                &exclude,
                cancel_flag,
            )?;
            scanned_entries += res.scanned_entries;
            skipped += res.skipped;
            failed += res.failed;
            for iss in res.issues {
                if issues.len() < 20 {
                    issues.push(iss);
                }
            }

            for item in res.found {
                match scan_rules::classify(
                    &item.file.name,
                    item.file.size,
                    item.file.last_modified,
                    now,
                    scan_settings,
                ) {
                    ScanDisposition::Video => {
                        root_names.insert(item.file.id.clone(), root_name.clone());
                        found.push(item);
                    }
                    ScanDisposition::RecentlyModified => {
                        recently_modified.insert(item.file.id.clone());
                        root_names.insert(item.file.id.clone(), root_name.clone());
                        found.push(item);
                    }
                    _ => {}
                }
            }
        }

        let parser = AnchorMediaNameParser::new(
            Utc::now().year(),
            HashSet::new(),
            TitleCaseMode::Smart,
        );
        let mut parse_results = HashMap::new();
        for scanned in &found {
            let ctx = PathContext {
                ancestors: scanned.ancestors.clone(),
                source_root_name: root_names.get(&scanned.file.id).cloned(),
            };
            parse_results.insert(
                scanned.file.id.clone(),
                parser.parse(&scanned.file.name, &ctx),
            );
        }

        let context = ScanContext {
            found,
            parse_results,
            recently_modified,
            destination: destination.to_path_buf(),
            scanned_entries,
            skipped,
            failed,
            issues,
        };

        let plan = self
            .plan_from_context(
                &context,
                &HashMap::new(),
                &HashMap::new(),
                scan_settings,
                naming,
                api_keys,
                rating_pref,
                normalize_genres,
            )
            .await?;

        Ok((context, plan))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn plan_from_context(
        &self,
        context: &ScanContext,
        session_overrides: &HashMap<String, ParseResult>,
        conflict_choices: &HashMap<String, ConflictChoice>,
        scan_settings: &ScanSettings,
        naming: &NamingOptions,
        api_keys: &ApiKeys,
        rating_pref: RatingSourcePreference,
        normalize_genres: bool,
    ) -> Result<SessionPlan, String> {
        let mut effective_parses = context.parse_results.clone();
        for (id, ov) in session_overrides {
            effective_parses.insert(id.clone(), ov.clone());
        }

        let persisted_overrides: Vec<TitleOverride> =
            self.store.load_title_overrides().unwrap_or_default();
        let after_overrides =
            OrganizePlanner::apply_persisted_overrides(&effective_parses, &persisted_overrides);

        let dest_ref = dir_ref_of(&context.destination);
        let snapshot = self.build_destination_snapshot(&dest_ref);

        let metadata_by_key: HashMap<String, MetadataInfo> =
            if api_keys.has_tmdb() || api_keys.has_omdb() {
                let queries = build_queries(&after_overrides);
                if queries.is_empty() {
                    HashMap::new()
                } else {
                    self.metadata
                        .lookup_all(&queries, api_keys, rating_pref, normalize_genres)
                        .await
                }
            } else {
                HashMap::new()
            };
        let enriched_count = metadata_by_key.len();

        let planned = OrganizePlanner::plan(&PlanInput {
            items: context.found.clone(),
            parse_results: effective_parses,
            metadata_by_key,
            naming: naming.clone(),
            overrides: persisted_overrides,
            destination: snapshot.clone(),
            conflict_choices: conflict_choices.clone(),
            recently_modified_ids: context.recently_modified.clone(),
            scan_settings: scan_settings.clone(),
        });

        Ok(SessionPlan {
            items: planned,
            videos_found: context.found.len(),
            scanned_entries: context.scanned_entries,
            skipped_count: context.skipped,
            failed_count: context.failed,
            issue_samples: context.issues.clone(),
            destination_name: dest_ref.name,
            destination_free_bytes: snapshot.free_bytes,
            metadata_enriched_count: enriched_count,
        })
    }

    pub async fn execute_plan(
        &self,
        items: &[PlannedItem],
        destination: &Path,
        download_posters: bool,
        cancel_flag: &AtomicBool,
        mut on_progress: impl FnMut(ExecutionProgress),
    ) -> Result<ExecutionReport, String> {
        let dest_ref = dir_ref_of(destination);
        let run_id = Uuid::new_v4().to_string();
        let exec = OrganizeExecutor::new(&self.gateway, &self.store, dest_ref.clone());
        let report = exec.execute(&run_id, items, "", cancel_flag, &mut on_progress)?;

        if download_posters && !report.cancelled && report.done > 0 {
            let _ = download_posters_for_run(
                &self.gateway,
                &self.store,
                &report.run_id,
                items,
                &dest_ref,
            )
            .await;
        }

        Ok(report)
    }

    pub fn undo_run(&self, run_id: &str) -> Result<UndoReport, String> {
        use crate::domain::journal::JournalStore;
        let Some(run) = self.store.run(run_id)? else {
            return Ok(UndoReport {
                run_id: run_id.to_string(),
                moved_back: 0,
                problems: vec!["run not found".to_string()],
                removed_dirs: 0,
            });
        };
        let dest_ref = DirRef {
            id: run.destination_id,
            name: run.destination_name,
        };
        UndoExecutor::new(&self.gateway, &self.store, dest_ref).undo(run_id)
    }

    fn build_destination_snapshot(&self, destination: &DirRef) -> DestinationSnapshot {
        let mut folders = HashSet::new();
        let mut files = HashSet::new();
        let mut file_details = HashMap::new();

        fn walk(
            gw: &DesktopStorageGateway,
            dir: &DirRef,
            prefix: &str,
            depth: usize,
            folders: &mut HashSet<String>,
            files: &mut HashSet<String>,
            file_details: &mut HashMap<String, ExistingFileInfo>,
        ) {
            let children = gw.list_children(dir).unwrap_or_default();
            for child in children {
                let name = child.entry.name().to_string();
                let rel = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                if child.is_directory {
                    folders.insert(rel.clone());
                    if depth < 3 {
                        if let EntryRef::Dir(sub) = child.entry {
                            walk(gw, &sub, &rel, depth + 1, folders, files, file_details);
                        }
                    }
                } else {
                    files.insert(rel.clone());
                    file_details.insert(
                        rel,
                        ExistingFileInfo {
                            size: child.size,
                            last_modified: child.last_modified,
                        },
                    );
                }
            }
        }

        walk(
            &self.gateway,
            destination,
            "",
            0,
            &mut folders,
            &mut files,
            &mut file_details,
        );

        DestinationSnapshot {
            folders,
            files,
            file_details,
            volume: self
                .gateway
                .volume_id_of(&EntryRef::Dir(destination.clone()))
                .unwrap_or_else(|_| "default".to_string()),
            free_bytes: self.gateway.free_bytes(destination).ok(),
        }
    }
}

fn build_queries(results: &HashMap<String, ParseResult>) -> Vec<MetadataQuery> {
    let mut seen = HashSet::new();
    let mut queries = Vec::new();
    for res in results.values() {
        match res {
            ParseResult::Movie { title, year, .. } => {
                let key = normalized_key::movie_key(title, *year);
                if seen.insert((ItemType::Movie, key.clone(), *year)) {
                    queries.push(MetadataQuery {
                        item_type: ItemType::Movie,
                        title: title.clone(),
                        year: *year,
                        key,
                    });
                }
            }
            ParseResult::Episode {
                series_title,
                series_year_hint,
                ..
            } => {
                let key = normalized_key::series_key(series_title);
                if seen.insert((ItemType::Episode, key.clone(), *series_year_hint)) {
                    queries.push(MetadataQuery {
                        item_type: ItemType::Episode,
                        title: series_title.clone(),
                        year: *series_year_hint,
                        key,
                    });
                }
            }
            ParseResult::Unrecognized { .. } => {}
        }
    }
    queries
}
