use crate::data::file_store::DesktopStorageGateway;
use crate::domain::executor::OrganizeExecutor;
use crate::domain::journal::InMemoryJournalStore;
use crate::domain::naming::{self, NamingOptions};
use crate::domain::planner::{
    ConflictChoice, DestinationSnapshot, ItemType, MetadataInfo, OrganizePlanner, PlanInput,
    PlannedItem, PlannedStatus, RatingSource, TitleOverride,
};
use crate::domain::scan_rules::{self, ScanDisposition, ScanSettings};
use crate::domain::undo::UndoExecutor;
use crate::domain::{DirRef, FileRef, ScannedFile, StorageGateway};
use crate::parser::{casing::TitleCaseMode, normalized_key, AnchorMediaNameParser, PathContext};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;

fn parser() -> AnchorMediaNameParser {
    AnchorMediaNameParser::new(2026, HashSet::new(), TitleCaseMode::Smart)
}

fn make_scanned(path: &str, ancestors: Vec<String>, size: u64) -> ScannedFile {
    let name = path.rsplit('/').next().unwrap().to_string();
    let parent = path.rsplit_once('/').map(|(p, _)| p).unwrap_or("").to_string();
    let parent_name = parent.rsplit('/').next().unwrap_or("").to_string();
    ScannedFile {
        file: FileRef {
            id: path.to_string(),
            name,
            size,
            last_modified: 0,
            parent_id: parent.clone(),
        },
        parent_dir: DirRef {
            id: parent,
            name: parent_name,
        },
        ancestors,
        siblings: Vec::new(),
        source_volume: "primary".to_string(),
        location_in_destination: None,
    }
}

fn plan_items(
    items: Vec<ScannedFile>,
    destination: DestinationSnapshot,
    naming: NamingOptions,
    metadata_by_key: HashMap<String, MetadataInfo>,
    overrides: Vec<TitleOverride>,
    conflict_choices: HashMap<String, ConflictChoice>,
) -> Vec<PlannedItem> {
    let p = parser();
    let parse_results = items
        .iter()
        .map(|it| {
            (
                it.file.id.clone(),
                p.parse(
                    &it.file.name,
                    &PathContext {
                        ancestors: it.ancestors.clone(),
                        source_root_name: None,
                    },
                ),
            )
        })
        .collect();
    OrganizePlanner::plan(&PlanInput {
        items,
        parse_results,
        metadata_by_key,
        naming,
        overrides,
        destination,
        conflict_choices,
        recently_modified_ids: HashSet::new(),
        scan_settings: ScanSettings::default(),
    })
}

#[test]
fn acceptance_planned_paths_and_decoration() {
    let movie = make_scanned(
        "/Downloads/Fall.2.Deadpoint.2026.1080p.WEB-DL.mkv",
        vec![],
        2_000_000_000,
    );
    let ep = make_scanned(
        "/Downloads/Dexter.Resurrection.S02E01.1080p.WEB-DL.mkv",
        vec![],
        1_000_000_000,
    );
    let mut meta = HashMap::new();
    meta.insert(
        normalized_key::movie_key("Fall 2 Deadpoint", Some(2026)),
        MetadataInfo {
            genres: vec!["Survival".into(), "Adventure".into(), "Drama".into(), "Thriller".into()],
            rating: Some(5.3),
            rating_source: Some(RatingSource::Imdb),
            ..Default::default()
        },
    );
    let planned = plan_items(
        vec![movie.clone(), ep.clone()],
        DestinationSnapshot {
            volume: "primary".into(),
            ..Default::default()
        },
        NamingOptions {
            movie_add_genres: true,
            movie_add_rating: true,
            ..Default::default()
        },
        meta,
        vec![],
        HashMap::new(),
    );
    assert_eq!(
        planned[0].target_segments[1],
        "Fall 2 Deadpoint (2026) (Survival, Adventure, Drama, Thriller) 5.3"
    );
    assert_eq!(
        planned[1].target_path(),
        "Tv series/Dexter Resurrection/S02/Dexter.Resurrection.S02E01.1080p.WEB-DL.mkv"
    );
}

#[test]
fn series_year_hint_unifies_folder() {
    let u = make_scanned("/Downloads/Some.Show.S01E01.1080p.WEB-DL.mkv", vec![], 100);
    let h = make_scanned("/Downloads/Some.Show.2024.S01E02.1080p.WEB-DL.mkv", vec![], 100);
    let planned = plan_items(
        vec![u, h],
        DestinationSnapshot { volume: "primary".into(), ..Default::default() },
        NamingOptions { series_add_year: true, ..Default::default() },
        HashMap::new(),
        vec![],
        HashMap::new(),
    );
    assert_eq!(planned[0].target_folder_path(), "Tv series/Some Show (2024)/S01");
    assert_eq!(planned[1].target_folder_path(), "Tv series/Some Show (2024)/S01");
}

#[test]
fn conflict_keep_both_and_skip() {
    let name = "Evolution.2001.720p.BluRay.mkv";
    let item = make_scanned(&format!("/Downloads/{name}"), vec![], 100);
    let mut files = HashSet::new();
    files.insert(format!("Movie/Evolution (2001)/{name}"));
    let dest = DestinationSnapshot {
        files,
        volume: "primary".into(),
        ..Default::default()
    };

    let unresolved = plan_items(vec![item.clone()], dest.clone(), NamingOptions::default(), HashMap::new(), vec![], HashMap::new());
    assert_eq!(unresolved[0].status, PlannedStatus::Conflict);
    assert!(!unresolved[0].selected);

    let mut choices = HashMap::new();
    choices.insert(item.file.id.clone(), ConflictChoice::KeepBoth);
    let kept = plan_items(vec![item.clone()], dest.clone(), NamingOptions::default(), HashMap::new(), vec![], choices);
    assert_eq!(kept[0].status, PlannedStatus::Ready);
    assert_eq!(kept[0].target_file_name, "Evolution.2001.720p.BluRay (1).mkv");

    let mut choices = HashMap::new();
    choices.insert(item.file.id.clone(), ConflictChoice::Skip);
    let skipped = plan_items(vec![item], dest, NamingOptions::default(), HashMap::new(), vec![], choices);
    assert_eq!(skipped[0].status, PlannedStatus::Skipped);
}

#[test]
fn remembered_movie_override_rescues_unrecognized() {
    let item = make_scanned("/Downloads/strange name.mkv", vec![], 100);
    let ov = TitleOverride {
        normalized_key: normalized_key::of("strange name"),
        item_type: ItemType::Movie,
        corrected_title: "Strange Tales".into(),
        corrected_year: Some(1999),
    };
    let planned = plan_items(
        vec![item],
        DestinationSnapshot { volume: "primary".into(), ..Default::default() },
        NamingOptions::default(),
        HashMap::new(),
        vec![ov],
        HashMap::new(),
    );
    assert_eq!(planned[0].status, PlannedStatus::Ready);
    assert_eq!(planned[0].target_segments, vec!["Movie", "Strange Tales (1999)"]);
}

#[test]
fn sanitizer_and_scan_rules() {
    assert_eq!(naming::sanitize("Movie: Title"), "Movie - Title");
    assert_eq!(naming::sanitize("A/B"), "A-B");
    assert_eq!(naming::sanitize("A*B?"), "AB");
    assert_eq!(naming::season_folder_name(1), "S01");
    assert_eq!(naming::season_folder_name(100), "S100");
    assert_eq!(
        naming::strip_decoration("Fall 2 Deadpoint (2026) (Drama) 7.1"),
        "Fall 2 Deadpoint"
    );

    let settings = ScanSettings::default();
    let now = 1_000_000;
    assert_eq!(
        scan_rules::classify("Movie.2020.1080p.mkv.part", 10, 0, now, &settings),
        ScanDisposition::IgnoredTemp
    );
    assert_eq!(
        scan_rules::classify("Movie.2020.sample.mkv", 10 * 1024 * 1024, 0, now, &settings),
        ScanDisposition::IgnoredSample
    );
    assert_eq!(
        scan_rules::classify("Movie.2020.1080p.mkv", 10, now - 30_000, now, &settings),
        ScanDisposition::RecentlyModified
    );
}

#[test]
fn real_filesystem_execute_and_undo_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let src_dir = tmp.path().join("Downloads");
    let dst_dir = tmp.path().join("Library");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(&dst_dir).unwrap();

    let video_path = src_dir.join("Alpha.2020.1080p.WEB-DL.mkv");
    let sub_path = src_dir.join("Alpha.2020.1080p.WEB-DL.fa.srt");
    std::fs::write(&video_path, b"fake-video-content-123456").unwrap();
    std::fs::write(&sub_path, b"1\n00:00:01,000 --> 00:00:02,000\nSalam\n").unwrap();

    let gateway = DesktopStorageGateway::new();
    let journal = InMemoryJournalStore::default();
    let scanned = gateway.scan_source(&src_dir, true, 5, &HashSet::new()).unwrap();
    let settings = ScanSettings::default();
    let now = chrono::Utc::now().timestamp_millis() + 1_000_000;
    let items: Vec<ScannedFile> = scanned
        .found
        .into_iter()
        .filter(|it| {
            scan_rules::classify(&it.file.name, it.file.size, it.file.last_modified, now, &settings)
                == ScanDisposition::Video
        })
        .collect();
    assert_eq!(items.len(), 1);

    let p = parser();
    let mut parse_results = HashMap::new();
    for it in &items {
        parse_results.insert(
            it.file.id.clone(),
            p.parse(&it.file.name, &PathContext { ancestors: it.ancestors.clone(), source_root_name: None }),
        );
    }
    let dest_ref = DirRef {
        id: dst_dir.to_string_lossy().to_string(),
        name: "Library".into(),
    };
    let vol = gateway.volume_id_of(&crate::domain::EntryRef::Dir(dest_ref.clone())).unwrap();
    let planned = OrganizePlanner::plan(&PlanInput {
        items,
        parse_results,
        destination: DestinationSnapshot {
            volume: vol,
            ..Default::default()
        },
        ..Default::default()
    });
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].status, PlannedStatus::Ready);
    assert_eq!(planned[0].companions.len(), 1);

    let cancel = AtomicBool::new(false);
    let exec = OrganizeExecutor::new(&gateway, &journal, dest_ref.clone());
    let report = exec.execute("run-test-1", &planned, "", &cancel, &mut |_| {}).unwrap();
    assert_eq!(report.done, 1);
    assert!(report.failed.is_empty());

    let moved_video = dst_dir.join("Movie").join("Alpha (2020)").join("Alpha.2020.1080p.WEB-DL.mkv");
    let moved_sub = dst_dir.join("Movie").join("Alpha (2020)").join("Alpha.2020.1080p.WEB-DL.fa.srt");
    assert!(moved_video.exists());
    assert!(moved_sub.exists());
    assert!(!video_path.exists());

    let undo = UndoExecutor::new(&gateway, &journal, dest_ref).undo("run-test-1").unwrap();
    assert_eq!(undo.moved_back, 2); // video + companion
    assert!(undo.problems.is_empty(), "{:?}", undo.problems);
    assert!(video_path.exists());
    assert!(sub_path.exists());
    assert!(!dst_dir.join("Movie").join("Alpha (2020)").exists());
}

#[test]
fn sqlite_store_persists_overrides_cache_and_journal() {
    use crate::data::db::{CachedMetadataRow, SqliteStore};
    use crate::domain::journal::{JournalStore, RunRecord};

    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("cinesort.db");

    {
        let store = SqliteStore::open(&db_path).unwrap();
        store
            .save_title_override(&TitleOverride {
                normalized_key: "strangename".into(),
                item_type: ItemType::Movie,
                corrected_title: "Strange Tales".into(),
                corrected_year: Some(1999),
            })
            .unwrap();
        store
            .write_metadata_cache(&CachedMetadataRow {
                cache_key: "k1".into(),
                payload_json: "{\"genres\":[\"Drama\"]}".into(),
                fetched_at: 1000,
                negative: false,
            })
            .unwrap();
        store
            .create_run(&RunRecord {
                id: "r1".into(),
                started_at: 500,
                finished_at: None,
                options_snapshot: String::new(),
                total_items: 3,
                undone: false,
                destination_id: "D:/Lib".into(),
                destination_name: "Lib".into(),
            })
            .unwrap();
    }

    // Reopen from disk to prove persistence across restarts
    let store2 = SqliteStore::open(&db_path).unwrap();
    let ovs = store2.load_title_overrides().unwrap();
    assert_eq!(ovs.len(), 1);
    assert_eq!(ovs[0].corrected_title, "Strange Tales");
    assert_eq!(store2.metadata_cache_count(), 1);
    assert_eq!(store2.unfinished_runs().unwrap().len(), 1);
}

#[test]
fn secret_cipher_encrypts_and_decrypts_keys() {
    use crate::data::settings::SecretCipher;
    let tmp = tempfile::tempdir().unwrap();
    let key_file = tmp.path().join(".secret-key");
    let cipher = SecretCipher::open(&key_file);
    let enc = cipher.encrypt("my-super-secret-tmdb-key");
    assert!(enc.starts_with("enc:v1:"));
    assert!(!enc.contains("my-super-secret"));
    assert_eq!(
        cipher.decrypt(&enc).as_deref(),
        Some("my-super-secret-tmdb-key")
    );
    // Reopen with same key file
    let cipher2 = SecretCipher::open(&key_file);
    assert_eq!(
        cipher2.decrypt(&enc).as_deref(),
        Some("my-super-secret-tmdb-key")
    );
}

#[test]
fn metadata_matching_genre_norm_poster_policy_and_updater() {
    use crate::data::metadata::{normalize_genres, title_similarity};
    use crate::data::poster::{has_image_magic, is_allowed_poster_url};
    use crate::data::updater::is_newer;

    assert!((title_similarity("Matrix", "The Matrix") - 0.90).abs() < 1e-6);
    assert!(title_similarity("Elite Force", "Elite") < 0.85);
    assert_eq!(
        normalize_genres(&[
            "Science Fiction".into(),
            "Sci-Fi & Fantasy".into(),
            "TV Movie".into(),
        ]),
        vec!["Sci-Fi".to_string(), "Fantasy".to_string()]
    );
    assert!(is_allowed_poster_url("https://image.tmdb.org/t/p/w500/abc.jpg"));
    assert!(!is_allowed_poster_url("http://image.tmdb.org/t/p/w500/abc.jpg"));
    assert!(!is_allowed_poster_url("https://image.tmdb.org@evil.com/abc.jpg"));
    assert!(has_image_magic(&[0xFF, 0xD8, 0xFF, 0xE0]));
    assert!(has_image_magic(&[0x89, 0x50, 0x4E, 0x47]));
    assert!(!has_image_magic(b"<html>not an image</html>"));
    assert!(is_newer("v2.0.1", "2.0.0"));
    assert!(!is_newer("v2.0.0", "2.0.0"));
}
