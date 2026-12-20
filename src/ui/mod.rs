pub mod preview;
pub mod run_views;
pub mod settings;
pub mod setup;
pub mod widgets;

use crate::data::db::SqliteStore;
use crate::data::metadata::{ApiKeys, MetadataCandidate, RatingSourcePreference};
use crate::data::portable::{resolve_data_dir, DataDirInfo};
use crate::data::session::{OrganizeSession, ScanContext, SessionPlan};
use crate::data::settings::{AppSettings, SettingsStore, SourceEntry};
use crate::data::updater::{self, DesktopUpdateInfo};
use crate::domain::executor::{ExecutionProgress, ExecutionReport};
use crate::domain::journal::{close_interrupted_run, JournalStore, RunRecord};
use crate::domain::naming::NamingOptions;
use crate::domain::planner::{
    ConflictChoice, DestinationSnapshot, ItemType, OrganizePlanner, PlannedItem, PlannedStatus,
    TitleOverride,
};
use crate::domain::scan_rules::ScanSettings;
use crate::domain::undo::UndoReport;
use crate::i18n::{Language, Strings};
use crate::parser::{normalized_key, AnchorKind, Confidence, ParseResult, ParseTrace};
use crate::theme::{self, ThemeMode};
use crate::ui::widgets::{hrow, txt, txt_dir, txt_dir_bold};
use crate::APP_VERSION;
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, horizontal_rule, row, Space};
use iced::{Element, Event, Length, Subscription, Task, Theme};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Scanning,
    Preview,
    Running,
    Report,
    History,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(String, String, String, u64, Option<String>), // version, tag, asset, size, sha_url
    Downloading(String),
    Downloaded(PathBuf),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct InspectorDraft {
    pub item_id: String,
    pub is_episode: bool,
    pub title: String,
    pub year: String,
    pub season: String,
    pub episodes: String,
    pub save_permanently: bool,
    pub searching_metadata: bool,
    pub candidates: Vec<MetadataCandidate>,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Navigation
    GoPhase(Phase),
    ToggleLanguage,
    ToggleTheme,

    // Setup & Sources
    PickSourceFolder,
    SourceFolderPicked(Option<PathBuf>),
    RemoveSource(usize),
    SourceDepthDelta(usize, i32),
    SourceToggleSubfolders(usize),
    PickDestinationFolder,
    DestinationFolderPicked(Option<PathBuf>),
    RevealPath(PathBuf),
    FileDropped(PathBuf),
    CloseInterruptedRun(String),

    // Scan & Preview
    StartScan,
    CancelCurrentWork,
    ScanCompleted(Result<(ScanContext, SessionPlan), String>),
    PreviewQueryChanged(String),
    PreviewStatusFilter(Option<PlannedStatus>),
    ToggleItemSelected(String),
    SelectAllReady,
    DeselectAll,
    InspectItem(String),

    // Inspector Edit & Conflict Resolution
    DraftSetEpisode(bool),
    DraftTitleChanged(String),
    DraftYearChanged(String),
    DraftSeasonChanged(String),
    DraftEpisodesChanged(String),
    DraftToggleSavePermanently(bool),
    ApplyInspectorOverride,
    SearchMetadataCandidates,
    MetadataCandidatesLoaded(Vec<MetadataCandidate>),
    PickMetadataCandidate(usize),
    SetConflictChoice(String, Option<ConflictChoice>),
    ReplanCompleted(Result<SessionPlan, String>),

    // Execution & Report
    StartExecute,
    TickProgress,
    ExecuteCompleted(Result<ExecutionReport, String>),
    RetryFailedItems,
    RequestUndo(String),
    CancelUndoConfirm,
    ConfirmUndo(String),
    UndoCompleted(Result<UndoReport, String>),

    // Settings
    ToggleSettingsSection(String),
    TmdbKeyChanged(String),
    OmdbKeyChanged(String),
    TestTmdbKey,
    TestOmdbKey,
    TmdbTestDone(Result<String, String>),
    OmdbTestDone(Result<String, String>),
    SetLanguage(Language),
    SetTheme(ThemeMode),
    UpdateScanSettings(ScanSettings),
    UpdateNamingOptions(NamingOptions),
    SetDownloadPosters(bool),
    SetRatingImdbOnly(bool),
    SetNormalizeGenres(bool),
    ClearMetadataCache,
    ClearSavedOverrides,

    // Updates
    CheckForUpdates,
    UpdateCheckDone(Result<Option<DesktopUpdateInfo>, String>),
    DownloadUpdate,
    UpdateDownloadDone(Result<PathBuf, String>),

    // Global events
    DismissError,
}

pub struct CineSortApp {
    pub data_dir: DataDirInfo,
    pub settings_store: SettingsStore,
    pub settings: AppSettings,
    pub store: SqliteStore,
    pub session: OrganizeSession,

    pub phase: Phase,
    pub error: Option<String>,
    pub info_banner: Option<String>,

    // Decrypted keys in memory
    pub tmdb_key: String,
    pub omdb_key: String,
    pub testing_tmdb: bool,
    pub testing_omdb: bool,
    pub tmdb_test_result: Option<String>,
    pub omdb_test_result: Option<String>,

    // Scan & Preview state
    pub scan_context: Option<ScanContext>,
    pub plan: Option<SessionPlan>,
    pub deselected: HashSet<String>,
    pub session_overrides: HashMap<String, ParseResult>,
    pub conflict_choices: HashMap<String, ConflictChoice>,
    pub preview_query: String,
    pub preview_status: Option<PlannedStatus>,
    pub inspected_id: Option<String>,
    pub inspector_draft: Option<InspectorDraft>,

    // Execution & Undo state
    pub cancel_flag: Arc<AtomicBool>,
    pub live_progress: Arc<Mutex<Option<ExecutionProgress>>>,
    pub current_progress: Option<ExecutionProgress>,
    pub report: Option<ExecutionReport>,
    pub last_executed_items: Vec<PlannedItem>,
    pub undo_report: Option<UndoReport>,
    pub pending_undo_confirm: Option<String>,
    pub undo_in_flight: bool,

    // History & interrupted runs
    pub history: Vec<RunRecord>,
    pub unfinished_runs: Vec<RunRecord>,

    // Settings UI
    pub open_settings_section: String,
    pub cache_count: usize,
    pub overrides_count: usize,
    pub update_state: UpdateUiState,
    pub pending_update_info: Option<DesktopUpdateInfo>,
}

impl CineSortApp {
    pub fn new() -> (Self, Task<Message>) {
        let data_dir = resolve_data_dir();
        let settings_store = SettingsStore::new(&data_dir.path);
        let settings = settings_store.load();
        let tmdb_key = settings_store.decrypt_tmdb(&settings);
        let omdb_key = settings_store.decrypt_omdb(&settings);

        let db_path = data_dir.path.join("cinesort.db");
        let store = SqliteStore::open(&db_path)
            .unwrap_or_else(|_| SqliteStore::open_in_memory().expect("in-memory sqlite"));
        let session = OrganizeSession::new(store.clone());

        let history = store.recent_runs(50).unwrap_or_default();
        let unfinished_runs = store.unfinished_runs().unwrap_or_default();
        let cache_count = store.metadata_cache_count();
        let overrides_count = store.load_title_overrides().map(|v| v.len()).unwrap_or(0);

        let now = chrono::Utc::now().timestamp_millis();
        let auto_update = updater::is_auto_check_due(settings.last_update_check_at, now);

        let app = Self {
            data_dir,
            settings_store,
            settings,
            store,
            session,
            phase: Phase::Setup,
            error: None,
            info_banner: None,
            tmdb_key,
            omdb_key,
            testing_tmdb: false,
            testing_omdb: false,
            tmdb_test_result: None,
            omdb_test_result: None,
            scan_context: None,
            plan: None,
            deselected: HashSet::new(),
            session_overrides: HashMap::new(),
            conflict_choices: HashMap::new(),
            preview_query: String::new(),
            preview_status: None,
            inspected_id: None,
            inspector_draft: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            live_progress: Arc::new(Mutex::new(None)),
            current_progress: None,
            report: None,
            last_executed_items: Vec::new(),
            undo_report: None,
            pending_undo_confirm: None,
            undo_in_flight: false,
            history,
            unfinished_runs,
            open_settings_section: "appearance".to_string(),
            cache_count,
            overrides_count,
            update_state: UpdateUiState::Idle,
            pending_update_info: None,
        };

        let init_task = if auto_update {
            Task::perform(
                async { updater::fetch_latest_newer_than(APP_VERSION).await },
                Message::UpdateCheckDone,
            )
        } else {
            Task::none()
        };

        (app, init_task)
    }

    pub fn title(&self) -> String {
        let s = Strings(self.settings.language);
        format!("{} v{}", s.app_title(), APP_VERSION)
    }

    pub fn theme(&self) -> Theme {
        theme::iced_theme(self.settings.theme_mode)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events = iced::event::listen_with(|event, _status, _id| match event {
            Event::Window(iced::window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
            Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) => Some(Message::CancelUndoConfirm),
            Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Character(c),
                modifiers,
                ..
            }) if modifiers.control() => match c.as_str() {
                "1" => Some(Message::GoPhase(Phase::Setup)),
                "2" => Some(Message::GoPhase(Phase::Preview)),
                "3" => Some(Message::GoPhase(Phase::History)),
                "4" => Some(Message::GoPhase(Phase::Settings)),
                "t" | "T" => Some(Message::ToggleTheme),
                "l" | "L" => Some(Message::ToggleLanguage),
                _ => None,
            },
            _ => None,
        });

        if self.phase == Phase::Running {
            Subscription::batch([
                events,
                iced::time::every(Duration::from_millis(120)).map(|_| Message::TickProgress),
            ])
        } else {
            events
        }
    }

    pub fn can_scan(&self) -> bool {
        !self.settings.sources.is_empty() && self.settings.destination.is_some()
    }

    pub fn api_keys(&self) -> ApiKeys {
        ApiKeys {
            tmdb_key: (!self.tmdb_key.trim().is_empty()).then(|| self.tmdb_key.trim().to_string()),
            omdb_key: (!self.omdb_key.trim().is_empty()).then(|| self.omdb_key.trim().to_string()),
        }
    }

    pub fn rating_pref(&self) -> RatingSourcePreference {
        if self.settings.rating_imdb_only {
            RatingSourcePreference::ImdbOnly
        } else {
            RatingSourcePreference::Any
        }
    }

    pub fn free_space_shortfall(&self) -> Option<u64> {
        let plan = self.plan.as_ref()?;
        let free = plan.destination_free_bytes?;
        let items: Vec<PlannedItem> = plan
            .items
            .iter()
            .cloned()
            .map(|mut i| {
                i.selected = !self.deselected.contains(&i.id) && i.status == PlannedStatus::Ready;
                i
            })
            .collect();
        OrganizePlanner::free_space_shortfall(
            &items,
            &DestinationSnapshot {
                free_bytes: Some(free),
                ..Default::default()
            },
        )
    }

    fn persist_settings(&self) {
        let _ = self.settings_store.save(&self.settings);
    }

    fn refresh_history(&mut self) {
        self.history = self.store.recent_runs(50).unwrap_or_default();
        self.unfinished_runs = self.store.unfinished_runs().unwrap_or_default();
        self.cache_count = self.store.metadata_cache_count();
        self.overrides_count = self.store.load_title_overrides().map(|v| v.len()).unwrap_or(0);
    }

    fn sync_inspector_draft(&mut self, item_id: Option<&str>) {
        let Some(id) = item_id else {
            self.inspector_draft = None;
            return;
        };
        let Some(item) = self
            .plan
            .as_ref()
            .and_then(|p| p.items.iter().find(|i| i.id == id))
        else {
            self.inspector_draft = None;
            return;
        };
        let draft = match &item.effective {
            Some(ParseResult::Movie { title, year, .. }) => InspectorDraft {
                item_id: item.id.clone(),
                is_episode: false,
                title: title.clone(),
                year: year.map(|y| y.to_string()).unwrap_or_default(),
                season: "1".to_string(),
                episodes: "1".to_string(),
                save_permanently: true,
                searching_metadata: false,
                candidates: Vec::new(),
            },
            Some(ParseResult::Episode {
                series_title,
                series_year_hint,
                season,
                episodes,
                ..
            }) => InspectorDraft {
                item_id: item.id.clone(),
                is_episode: true,
                title: series_title.clone(),
                year: series_year_hint.map(|y| y.to_string()).unwrap_or_default(),
                season: season.to_string(),
                episodes: episodes
                    .iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                save_permanently: true,
                searching_metadata: false,
                candidates: Vec::new(),
            },
            _ => InspectorDraft {
                item_id: item.id.clone(),
                is_episode: false,
                title: String::new(),
                year: String::new(),
                season: "1".to_string(),
                episodes: "1".to_string(),
                save_permanently: true,
                searching_metadata: false,
                candidates: Vec::new(),
            },
        };
        self.inspector_draft = Some(draft);
    }

    fn trigger_replan(&self) -> Task<Message> {
        let Some(ctx) = self.scan_context.clone() else {
            return Task::none();
        };
        let session = self.session.clone();
        let overrides = self.session_overrides.clone();
        let conflicts = self.conflict_choices.clone();
        let scan_settings = self.settings.scan_settings.clone();
        let naming = self.settings.naming_options.clone();
        let keys = self.api_keys();
        let rating_pref = self.rating_pref();
        let norm = self.settings.normalize_genres;
        Task::perform(
            async move {
                session
                    .plan_from_context(
                        &ctx,
                        &overrides,
                        &conflicts,
                        &scan_settings,
                        &naming,
                        &keys,
                        rating_pref,
                        norm,
                    )
                    .await
            },
            Message::ReplanCompleted,
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::DismissError => {
                self.error = None;
                self.info_banner = None;
                Task::none()
            }
            Message::GoPhase(p) => {
                if p == Phase::Preview && self.plan.is_none() {
                    return Task::none();
                }
                if p == Phase::History || p == Phase::Settings || p == Phase::Setup {
                    self.refresh_history();
                }
                self.phase = p;
                Task::none()
            }
            Message::ToggleLanguage => {
                self.settings.language = self.settings.language.toggle();
                self.persist_settings();
                Task::none()
            }
            Message::ToggleTheme => {
                self.settings.theme_mode = self.settings.theme_mode.toggle();
                self.persist_settings();
                Task::none()
            }
            Message::SetLanguage(lang) => {
                self.settings.language = lang;
                self.persist_settings();
                Task::none()
            }
            Message::SetTheme(mode) => {
                self.settings.theme_mode = mode;
                self.persist_settings();
                Task::none()
            }

            // ---- Sources & Destination ----
            Message::PickSourceFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("Select source folder")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::SourceFolderPicked,
            ),
            Message::SourceFolderPicked(Some(path)) => {
                self.add_source(path);
                Task::none()
            }
            Message::SourceFolderPicked(None) => Task::none(),
            Message::FileDropped(path) => {
                if path.is_dir() {
                    self.add_source(path);
                } else if let Some(parent) = path.parent() {
                    if parent.is_dir() {
                        self.add_source(parent.to_path_buf());
                    }
                }
                Task::none()
            }
            Message::RemoveSource(idx) => {
                if idx < self.settings.sources.len() {
                    self.settings.sources.remove(idx);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::SourceDepthDelta(idx, delta) => {
                if let Some(src) = self.settings.sources.get_mut(idx) {
                    let current = src.max_depth.unwrap_or(self.settings.scan_settings.max_depth) as i32;
                    let next = (current + delta).clamp(1, 10) as usize;
                    src.max_depth = Some(next);
                    self.persist_settings();
                }
                Task::none()
            }
            Message::SourceToggleSubfolders(idx) => {
                if let Some(src) = self.settings.sources.get_mut(idx) {
                    src.include_subfolders = !src.include_subfolders;
                    self.persist_settings();
                }
                Task::none()
            }
            Message::PickDestinationFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("Select destination library folder")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::DestinationFolderPicked,
            ),
            Message::DestinationFolderPicked(Some(path)) => {
                self.settings.destination = Some(path);
                self.persist_settings();
                Task::none()
            }
            Message::DestinationFolderPicked(None) => Task::none(),
            Message::RevealPath(path) => {
                let target = if path.is_file() {
                    path.parent().unwrap_or(&path).to_path_buf()
                } else {
                    path
                };
                let _ = open::that(target);
                Task::none()
            }
            Message::CloseInterruptedRun(run_id) => {
                let _ = close_interrupted_run(
                    &self.store,
                    &run_id,
                    chrono::Utc::now().timestamp_millis(),
                );
                self.refresh_history();
                Task::none()
            }

            // ---- Scan & Preview ----
            Message::StartScan => {
                let Some(dest) = self.settings.destination.clone() else {
                    return Task::none();
                };
                self.phase = Phase::Scanning;
                self.error = None;
                self.info_banner = None;
                self.session_overrides.clear();
                self.conflict_choices.clear();
                self.preview_query.clear();
                self.preview_status = None;
                self.cancel_flag.store(false, Ordering::Relaxed);

                let session = self.session.clone();
                let sources = self.settings.sources.clone();
                let scan_settings = self.settings.scan_settings.clone();
                let naming = self.settings.naming_options.clone();
                let keys = self.api_keys();
                let rating_pref = self.rating_pref();
                let norm = self.settings.normalize_genres;
                let cancel = self.cancel_flag.clone();

                Task::perform(
                    async move {
                        session
                            .scan_and_plan(
                                &sources,
                                &dest,
                                &scan_settings,
                                &naming,
                                &keys,
                                rating_pref,
                                norm,
                                &cancel,
                            )
                            .await
                    },
                    Message::ScanCompleted,
                )
            }
            Message::CancelCurrentWork => {
                self.cancel_flag.store(true, Ordering::Relaxed);
                Task::none()
            }
            Message::ScanCompleted(Ok((ctx, plan))) => {
                self.deselected.clear();
                for item in &plan.items {
                    if !item.selected {
                        self.deselected.insert(item.id.clone());
                    }
                }
                let first_id = plan.items.first().map(|i| i.id.clone());
                self.scan_context = Some(ctx);
                self.plan = Some(plan);
                self.inspected_id = first_id.clone();
                self.sync_inspector_draft(first_id.as_deref());
                self.cache_count = self.store.metadata_cache_count();
                self.phase = Phase::Preview;
                Task::none()
            }
            Message::ScanCompleted(Err(e)) => {
                self.error = Some(e);
                self.phase = Phase::Setup;
                Task::none()
            }
            Message::PreviewQueryChanged(q) => {
                self.preview_query = q;
                Task::none()
            }
            Message::PreviewStatusFilter(st) => {
                self.preview_status = st;
                Task::none()
            }
            Message::ToggleItemSelected(id) => {
                if !self.deselected.remove(&id) {
                    self.deselected.insert(id);
                }
                Task::none()
            }
            Message::SelectAllReady => {
                if let Some(plan) = &self.plan {
                    for item in &plan.items {
                        if item.status == PlannedStatus::Ready {
                            self.deselected.remove(&item.id);
                        }
                    }
                }
                Task::none()
            }
            Message::DeselectAll => {
                if let Some(plan) = &self.plan {
                    for item in &plan.items {
                        self.deselected.insert(item.id.clone());
                    }
                }
                Task::none()
            }
            Message::InspectItem(id) => {
                self.inspected_id = Some(id.clone());
                self.sync_inspector_draft(Some(&id));
                Task::none()
            }

            // ---- Inspector & Overrides ----
            Message::DraftSetEpisode(is_ep) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.is_episode = is_ep;
                }
                Task::none()
            }
            Message::DraftTitleChanged(v) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.title = v;
                }
                Task::none()
            }
            Message::DraftYearChanged(v) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.year = v.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
                }
                Task::none()
            }
            Message::DraftSeasonChanged(v) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.season = v.chars().filter(|c| c.is_ascii_digit()).take(3).collect();
                }
                Task::none()
            }
            Message::DraftEpisodesChanged(v) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.episodes = v;
                }
                Task::none()
            }
            Message::DraftToggleSavePermanently(v) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.save_permanently = v;
                }
                Task::none()
            }
            Message::ApplyInspectorOverride => {
                let Some(draft) = self.inspector_draft.clone() else {
                    return Task::none();
                };
                if draft.title.trim().is_empty() {
                    return Task::none();
                }
                let Some(item) = self
                    .plan
                    .as_ref()
                    .and_then(|p| p.items.iter().find(|i| i.id == draft.item_id))
                    .cloned()
                else {
                    return Task::none();
                };
                let year = draft.year.parse::<i32>().ok();
                let trace = ParseTrace {
                    title_range: None,
                    anchor_range: None,
                    anchor_kind: AnchorKind::None,
                    rules: vec!["manual-edit".into()],
                };
                let corrected = if draft.is_episode {
                    let season = draft.season.parse::<i32>().unwrap_or(1);
                    let mut eps: Vec<i32> = draft
                        .episodes
                        .split([',', ' '])
                        .filter_map(|s| s.trim().parse::<i32>().ok())
                        .collect();
                    if eps.is_empty() {
                        eps.push(1);
                    }
                    ParseResult::Episode {
                        file_name: item.scanned.file.name.clone(),
                        series_title: draft.title.trim().to_string(),
                        series_year_hint: year,
                        season,
                        episodes: eps,
                        from_folder_context: false,
                        confidence: Confidence::High,
                        trace,
                    }
                } else {
                    ParseResult::Movie {
                        file_name: item.scanned.file.name.clone(),
                        title: draft.title.trim().to_string(),
                        year,
                        confidence: Confidence::High,
                        trace,
                    }
                };

                if draft.save_permanently {
                    // Save persistent override in SQLite for future scans
                    let raw = self
                        .scan_context
                        .as_ref()
                        .and_then(|c| c.parse_results.get(&item.id));
                    let (norm_key, ov_type) = match raw {
                        Some(ParseResult::Movie { title, year, .. }) => (
                            normalized_key::movie_key(title, *year),
                            if draft.is_episode {
                                ItemType::Episode
                            } else {
                                ItemType::Movie
                            },
                        ),
                        Some(ParseResult::Episode { series_title, .. }) => (
                            normalized_key::series_key(series_title),
                            if draft.is_episode {
                                ItemType::Episode
                            } else {
                                ItemType::Movie
                            },
                        ),
                        _ => {
                            let base = match item.scanned.file.name.rfind('.') {
                                Some(i) => &item.scanned.file.name[..i],
                                None => &item.scanned.file.name,
                            };
                            (
                                normalized_key::of(base),
                                if draft.is_episode {
                                    ItemType::Episode
                                } else {
                                    ItemType::Movie
                                },
                            )
                        }
                    };
                    let _ = self.store.save_title_override(&TitleOverride {
                        normalized_key: norm_key,
                        item_type: ov_type,
                        corrected_title: draft.title.trim().to_string(),
                        corrected_year: year,
                    });
                    self.overrides_count =
                        self.store.load_title_overrides().map(|v| v.len()).unwrap_or(0);
                }

                self.session_overrides.insert(draft.item_id, corrected);
                self.trigger_replan()
            }
            Message::SearchMetadataCandidates => {
                let Some(draft) = &mut self.inspector_draft else {
                    return Task::none();
                };
                if draft.title.trim().is_empty() {
                    return Task::none();
                }
                draft.searching_metadata = true;
                let item_type = if draft.is_episode {
                    ItemType::Episode
                } else {
                    ItemType::Movie
                };
                let title = draft.title.trim().to_string();
                let year = draft.year.parse::<i32>().ok();
                let keys = self.api_keys();
                let meta = self.session.metadata.clone();
                Task::perform(
                    async move { meta.search_candidates(item_type, &title, year, &keys).await },
                    Message::MetadataCandidatesLoaded,
                )
            }
            Message::MetadataCandidatesLoaded(cands) => {
                if let Some(d) = &mut self.inspector_draft {
                    d.searching_metadata = false;
                    d.candidates = cands;
                }
                Task::none()
            }
            Message::PickMetadataCandidate(idx) => {
                if let Some(d) = &mut self.inspector_draft {
                    if let Some(c) = d.candidates.get(idx).cloned() {
                        d.title = c.title;
                        d.year = c.year.map(|y| y.to_string()).unwrap_or_default();
                    }
                }
                Task::none()
            }
            Message::SetConflictChoice(item_id, choice) => {
                match choice {
                    Some(c) => {
                        self.conflict_choices.insert(item_id, c);
                    }
                    None => {
                        self.conflict_choices.remove(&item_id);
                    }
                }
                self.trigger_replan()
            }
            Message::ReplanCompleted(Ok(plan)) => {
                // Keep newly READY items selected automatically
                for item in &plan.items {
                    if item.status == PlannedStatus::Ready
                        && (self.session_overrides.contains_key(&item.id)
                            || self.conflict_choices.contains_key(&item.id))
                    {
                        self.deselected.remove(&item.id);
                    }
                }
                self.plan = Some(plan);
                let id = self.inspected_id.clone();
                self.sync_inspector_draft(id.as_deref());
                self.cache_count = self.store.metadata_cache_count();
                Task::none()
            }
            Message::ReplanCompleted(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }

            // ---- Execute & Report ----
            Message::StartExecute => {
                let Some(dest) = self.settings.destination.clone() else {
                    return Task::none();
                };
                let Some(plan) = &self.plan else {
                    return Task::none();
                };
                let items: Vec<PlannedItem> = plan
                    .items
                    .iter()
                    .cloned()
                    .map(|mut i| {
                        i.selected =
                            !self.deselected.contains(&i.id) && i.status == PlannedStatus::Ready;
                        i
                    })
                    .collect();
                self.launch_execution(items, dest)
            }
            Message::RetryFailedItems => {
                let Some(dest) = self.settings.destination.clone() else {
                    return Task::none();
                };
                let Some(report) = &self.report else {
                    return Task::none();
                };
                let failed_names: HashSet<&str> =
                    report.failed.iter().map(|(n, _)| n.as_str()).collect();
                let retry_items: Vec<PlannedItem> = self
                    .last_executed_items
                    .iter()
                    .filter(|i| failed_names.contains(i.scanned.file.name.as_str()))
                    .cloned()
                    .map(|mut i| {
                        i.selected = true;
                        i
                    })
                    .collect();
                if retry_items.is_empty() {
                    return Task::none();
                }
                self.launch_execution(retry_items, dest)
            }
            Message::TickProgress => {
                self.current_progress = self.live_progress.lock().unwrap().clone();
                Task::none()
            }
            Message::ExecuteCompleted(Ok(report)) => {
                self.report = Some(report);
                self.undo_report = None;
                self.current_progress = None;
                self.phase = Phase::Report;
                self.refresh_history();
                Task::none()
            }
            Message::ExecuteCompleted(Err(e)) => {
                self.error = Some(e);
                self.phase = Phase::Preview;
                Task::none()
            }

            // ---- Undo ----
            Message::RequestUndo(run_id) => {
                self.pending_undo_confirm = Some(run_id);
                Task::none()
            }
            Message::CancelUndoConfirm => {
                self.pending_undo_confirm = None;
                Task::none()
            }
            Message::ConfirmUndo(run_id) => {
                self.pending_undo_confirm = None;
                if self.undo_in_flight {
                    return Task::none();
                }
                self.undo_in_flight = true;
                let session = self.session.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || session.undo_run(&run_id))
                            .await
                            .map_err(|e| e.to_string())?
                    },
                    Message::UndoCompleted,
                )
            }
            Message::UndoCompleted(res) => {
                self.undo_in_flight = false;
                match res {
                    Ok(rep) => {
                        self.undo_report = Some(rep);
                        self.refresh_history();
                    }
                    Err(e) => self.error = Some(e),
                }
                Task::none()
            }

            // ---- Settings ----
            Message::ToggleSettingsSection(sec) => {
                if self.open_settings_section == sec {
                    self.open_settings_section.clear();
                } else {
                    self.open_settings_section = sec;
                }
                Task::none()
            }
            Message::TmdbKeyChanged(val) => {
                self.tmdb_key = val.clone();
                self.settings_store.set_tmdb_key(&mut self.settings, &val);
                self.persist_settings();
                Task::none()
            }
            Message::OmdbKeyChanged(val) => {
                self.omdb_key = val.clone();
                self.settings_store.set_omdb_key(&mut self.settings, &val);
                self.persist_settings();
                Task::none()
            }
            Message::TestTmdbKey => {
                if self.testing_tmdb || self.tmdb_key.trim().is_empty() {
                    return Task::none();
                }
                self.testing_tmdb = true;
                self.tmdb_test_result = None;
                let meta = self.session.metadata.clone();
                let key = self.tmdb_key.clone();
                Task::perform(
                    async move { meta.test_tmdb_key(&key).await },
                    Message::TmdbTestDone,
                )
            }
            Message::TmdbTestDone(res) => {
                self.testing_tmdb = false;
                self.tmdb_test_result = Some(match res {
                    Ok(ok) => ok,
                    Err(err) => err,
                });
                Task::none()
            }
            Message::TestOmdbKey => {
                if self.testing_omdb || self.omdb_key.trim().is_empty() {
                    return Task::none();
                }
                self.testing_omdb = true;
                self.omdb_test_result = None;
                let meta = self.session.metadata.clone();
                let key = self.omdb_key.clone();
                Task::perform(
                    async move { meta.test_omdb_key(&key).await },
                    Message::OmdbTestDone,
                )
            }
            Message::OmdbTestDone(res) => {
                self.testing_omdb = false;
                self.omdb_test_result = Some(match res {
                    Ok(ok) => ok,
                    Err(err) => err,
                });
                Task::none()
            }
            Message::UpdateScanSettings(scan) => {
                self.settings.scan_settings = scan;
                self.persist_settings();
                Task::none()
            }
            Message::UpdateNamingOptions(naming) => {
                self.settings.naming_options = naming;
                self.persist_settings();
                Task::none()
            }
            Message::SetDownloadPosters(v) => {
                self.settings.download_posters = v;
                self.persist_settings();
                Task::none()
            }
            Message::SetRatingImdbOnly(v) => {
                self.settings.rating_imdb_only = v;
                self.persist_settings();
                Task::none()
            }
            Message::SetNormalizeGenres(v) => {
                self.settings.normalize_genres = v;
                self.persist_settings();
                Task::none()
            }
            Message::ClearMetadataCache => {
                let _ = self.store.clear_metadata_cache();
                self.cache_count = 0;
                self.info_banner = Some(
                    Strings(self.settings.language)
                        .t("کش متادیتا با موفقیت پاک شد.", "Metadata cache cleared.")
                        .to_string(),
                );
                Task::none()
            }
            Message::ClearSavedOverrides => {
                let _ = self.store.clear_title_overrides();
                self.overrides_count = 0;
                self.info_banner = Some(
                    Strings(self.settings.language)
                        .t("اصلاحات ذخیره شده پاک شدند.", "Saved title overrides cleared.")
                        .to_string(),
                );
                Task::none()
            }

            // ---- Updates ----
            Message::CheckForUpdates => {
                if matches!(
                    self.update_state,
                    UpdateUiState::Checking | UpdateUiState::Downloading(_)
                ) {
                    return Task::none();
                }
                self.update_state = UpdateUiState::Checking;
                Task::perform(
                    async { updater::fetch_latest_newer_than(APP_VERSION).await },
                    Message::UpdateCheckDone,
                )
            }
            Message::UpdateCheckDone(res) => {
                let now = chrono::Utc::now().timestamp_millis();
                self.settings.last_update_check_at = now;
                self.persist_settings();
                match res {
                    Ok(Some(info)) => {
                        self.update_state = UpdateUiState::Available(
                            info.version.clone(),
                            info.tag.clone(),
                            info.asset_name.clone(),
                            info.size_bytes,
                            info.sha256_url.clone(),
                        );
                        self.pending_update_info = Some(info);
                    }
                    Ok(None) => {
                        self.update_state = UpdateUiState::UpToDate;
                        self.pending_update_info = None;
                    }
                    Err(e) => {
                        self.update_state = UpdateUiState::Error(e);
                    }
                }
                Task::none()
            }
            Message::DownloadUpdate => {
                let Some(info) = self.pending_update_info.clone() else {
                    return Task::none();
                };
                self.update_state = UpdateUiState::Downloading(info.asset_name.clone());
                let updates_dir = self.data_dir.path.join("updates");
                Task::perform(
                    async move { updater::download_verified_update(&info, &updates_dir).await },
                    Message::UpdateDownloadDone,
                )
            }
            Message::UpdateDownloadDone(res) => {
                match res {
                    Ok(path) => self.update_state = UpdateUiState::Downloaded(path),
                    Err(e) => self.update_state = UpdateUiState::Error(e),
                }
                Task::none()
            }
        }
    }

    fn add_source(&mut self, path: PathBuf) {
        if !path.is_dir() {
            self.error = Some(format!("Not a directory: {}", path.display()));
            return;
        }
        if !self.settings.sources.iter().any(|s| s.path == path) {
            self.settings.sources.push(SourceEntry {
                path,
                max_depth: None,
                include_subfolders: true,
            });
            self.persist_settings();
        }
    }

    fn launch_execution(&mut self, items: Vec<PlannedItem>, dest: PathBuf) -> Task<Message> {
        self.last_executed_items = items.clone();
        self.phase = Phase::Running;
        self.error = None;
        self.current_progress = None;
        *self.live_progress.lock().unwrap() = None;
        self.cancel_flag.store(false, Ordering::Relaxed);

        let session = self.session.clone();
        let download_posters = self.settings.download_posters;
        let cancel = self.cancel_flag.clone();
        let progress_slot = self.live_progress.clone();

        Task::perform(
            async move {
                session
                    .execute_plan(&items, &dest, download_posters, &cancel, |p| {
                        *progress_slot.lock().unwrap() = Some(p);
                    })
                    .await
            },
            Message::ExecuteCompleted,
        )
    }

    pub fn view(&self) -> Element<'_, Message> {
        let p = theme::palette(self.settings.theme_mode);
        let s = Strings(self.settings.language);
        let is_rtl = self.settings.language.is_rtl();

        let rail = self.view_nav_rail(p, &s);
        let main_body: Element<'_, Message> = match self.phase {
            Phase::Setup => setup::view(self, p, &s),
            Phase::Scanning => run_views::view_scanning(self, p, &s),
            Phase::Preview => preview::view(self, p, &s),
            Phase::Running => run_views::view_running(self, p, &s),
            Phase::Report => run_views::view_report(self, p, &s),
            Phase::History => run_views::view_history(self, p, &s),
            Phase::Settings => settings::view(self, p, &s),
        };

        let content_col = column![
            self.view_banners(p, is_rtl),
            container(main_body)
                .style(theme::page_bg_style(p))
                .width(Length::Fill)
                .height(Length::Fill)
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        // In Persian (RTL), put navigation rail on the right; in English (LTR), on the left!
        let layout = if is_rtl {
            row![content_col, rail]
        } else {
            row![rail, content_col]
        };

        container(layout)
            .style(theme::page_bg_style(p))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_banners(&self, p: theme::AtelierPalette, is_rtl: bool) -> Element<'_, Message> {
        let mut col = column![].spacing(6);
        if let Some(err) = &self.error {
            col = col.push(
                container(
                    hrow(
                        is_rtl,
                        vec![
                            txt_dir(err, is_rtl).size(13).color(p.error).into(),
                            button(txt("✕").size(12))
                                .style(theme::outlined_button(p))
                                .padding([4, 10])
                                .on_press(Message::DismissError)
                                .into(),
                        ],
                    )
                    .spacing(8),
                )
                .style(theme::error_card_style(p, 10.0))
                .padding([8, 14])
                .width(Length::Fill),
            );
        }
        if let Some(info) = &self.info_banner {
            col = col.push(
                container(
                    hrow(
                        is_rtl,
                        vec![
                            txt_dir(info, is_rtl).size(13).color(p.success).into(),
                            button(txt("✕").size(12))
                                .style(theme::outlined_button(p))
                                .padding([4, 10])
                                .on_press(Message::DismissError)
                                .into(),
                        ],
                    )
                    .spacing(8),
                )
                .style(theme::card_style(p, 10.0))
                .padding([8, 14])
                .width(Length::Fill),
            );
        }
        col.into()
    }

    fn view_nav_rail(&self, p: theme::AtelierPalette, s: &Strings) -> Element<'_, Message> {
        let is_rtl = self.settings.language.is_rtl();
        let locked = matches!(self.phase, Phase::Scanning | Phase::Running);
        let nav_item = |label: &'static str, target: Phase, enabled: bool| {
            let active = self.phase == target;
            let btn = button(txt_dir_bold(label, is_rtl).size(14))
                .width(Length::Fill)
                .padding([11, 14])
                .style(theme::nav_button(p, active));
            if enabled && !locked {
                btn.on_press(Message::GoPhase(target))
            } else {
                btn
            }
        };

        let badge = if self.data_dir.is_portable {
            s.portable_badge()
        } else {
            s.local_badge()
        };

        let rail_content = column![
            column![
                txt_dir_bold("CineSort", is_rtl).size(22).color(p.primary),
                txt_dir(format!("v{} · {}", APP_VERSION, badge), is_rtl)
                    .size(11)
                    .color(p.text_muted),
            ]
            .spacing(3)
            .width(Length::Fill),
            horizontal_rule(1),
            nav_item(s.nav_setup(), Phase::Setup, true),
            nav_item(s.nav_preview(), Phase::Preview, self.plan.is_some()),
            nav_item(s.nav_history(), Phase::History, true),
            nav_item(s.nav_settings(), Phase::Settings, true),
            Space::with_height(Length::Fill),
            horizontal_rule(1),
            row![
                button(
                    txt(self.settings.language.toggle().label())
                        .size(12)
                        .width(Length::Fill)
                        .align_x(Horizontal::Center)
                )
                .style(theme::outlined_button(p))
                .padding([7, 10])
                .width(Length::Fill)
                .on_press(Message::ToggleLanguage),
                button(txt(match self.settings.theme_mode {
                    ThemeMode::Dark => "◐",
                    ThemeMode::StandardDark => "☾",
                    ThemeMode::Light => "☀",
                })
                .size(13))
                .style(theme::outlined_button(p))
                .padding([7, 12])
                .on_press(Message::ToggleTheme),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .padding(16)
        .width(Length::Fixed(220.0))
        .height(Length::Fill);

        container(rail_content)
            .style(theme::surface_style(p))
            .height(Length::Fill)
            .into()
    }
}
