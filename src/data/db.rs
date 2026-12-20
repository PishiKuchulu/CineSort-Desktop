use crate::domain::journal::{JournalStore, OperationRecord, OperationState, RunRecord};
use crate::domain::planner::{ItemType, TitleOverride};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Persistent SQLite store (statically bundled via `rusqlite`):
/// - Journal (`runs`, `operations`) for resume & undo
/// - Persistent `title_overrides` (fixes Kotlin desktop gap where edits were session-only!)
/// - Persistent `metadata_cache` (fixes Kotlin desktop gap where cache was in-memory only!)
#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone)]
pub struct CachedMetadataRow {
    pub cache_key: String,
    pub payload_json: String,
    pub fetched_at: i64,
    pub negative: bool,
}

impl SqliteStore {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| e.to_string())?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS runs (
                id TEXT PRIMARY KEY,
                started_at INTEGER NOT NULL,
                finished_at INTEGER,
                options_snapshot TEXT NOT NULL DEFAULT '',
                total_items INTEGER NOT NULL DEFAULT 0,
                undone INTEGER NOT NULL DEFAULT 0,
                destination_id TEXT NOT NULL DEFAULT '',
                destination_name TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS operations (
                id TEXT PRIMARY KEY,
                run_id TEXT NOT NULL,
                item_id TEXT NOT NULL,
                source_parent_id TEXT NOT NULL,
                source_parent_name TEXT NOT NULL,
                source_file_id TEXT NOT NULL DEFAULT '',
                file_name TEXT NOT NULL,
                final_name TEXT NOT NULL,
                destination_parent_id TEXT NOT NULL,
                destination_segments_json TEXT NOT NULL,
                state TEXT NOT NULL,
                bytes_total INTEGER NOT NULL DEFAULT 0,
                bytes_done INTEGER NOT NULL DEFAULT 0,
                is_companion INTEGER NOT NULL DEFAULT 0,
                is_poster INTEGER NOT NULL DEFAULT 0,
                failure_reason TEXT,
                created_dirs_json TEXT NOT NULL DEFAULT '[]',
                cross_volume INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_ops_run ON operations(run_id);

            CREATE TABLE IF NOT EXISTS title_overrides (
                normalized_key TEXT PRIMARY KEY,
                item_type TEXT NOT NULL,
                corrected_title TEXT NOT NULL,
                corrected_year INTEGER
            );

            CREATE TABLE IF NOT EXISTS metadata_cache (
                cache_key TEXT PRIMARY KEY,
                payload_json TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                negative INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_meta_fetched ON metadata_cache(fetched_at);
            ",
        )
        .map_err(|e| e.to_string())
    }

    // ---- Title overrides (persistent F-07) ----

    pub fn save_title_override(&self, ov: &TitleOverride) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let type_str = match ov.item_type {
            ItemType::Movie => "MOVIE",
            ItemType::Episode => "EPISODE",
        };
        conn.execute(
            "INSERT INTO title_overrides (normalized_key, item_type, corrected_title, corrected_year)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(normalized_key) DO UPDATE SET
               item_type = excluded.item_type,
               corrected_title = excluded.corrected_title,
               corrected_year = excluded.corrected_year",
            params![ov.normalized_key, type_str, ov.corrected_title, ov.corrected_year],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_title_overrides(&self) -> Result<Vec<TitleOverride>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT normalized_key, item_type, corrected_title, corrected_year FROM title_overrides",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                let type_str: String = row.get(1)?;
                let item_type = if type_str == "EPISODE" {
                    ItemType::Episode
                } else {
                    ItemType::Movie
                };
                Ok(TitleOverride {
                    normalized_key: row.get(0)?,
                    item_type,
                    corrected_title: row.get(2)?,
                    corrected_year: row.get(3)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    pub fn clear_title_overrides(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM title_overrides", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---- Persistent metadata cache ----

    pub fn read_metadata_cache(&self, key: &str) -> Result<Option<CachedMetadataRow>, String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT cache_key, payload_json, fetched_at, negative FROM metadata_cache WHERE cache_key = ?1",
            params![key],
            |row| {
                Ok(CachedMetadataRow {
                    cache_key: row.get(0)?,
                    payload_json: row.get(1)?,
                    fetched_at: row.get(2)?,
                    negative: row.get::<_, i32>(3)? != 0,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn write_metadata_cache(&self, row: &CachedMetadataRow) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO metadata_cache (cache_key, payload_json, fetched_at, negative)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(cache_key) DO UPDATE SET
               payload_json = excluded.payload_json,
               fetched_at = excluded.fetched_at,
               negative = excluded.negative",
            params![
                row.cache_key,
                row.payload_json,
                row.fetched_at,
                if row.negative { 1 } else { 0 }
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn prune_metadata_cache(
        &self,
        now_ms: i64,
        success_ttl_ms: i64,
        negative_ttl_ms: i64,
        max_rows: usize,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let success_cutoff = now_ms - success_ttl_ms;
        let negative_cutoff = now_ms - negative_ttl_ms;
        conn.execute(
            "DELETE FROM metadata_cache WHERE fetched_at < ?1 OR (negative = 1 AND fetched_at < ?2)",
            params![success_cutoff, negative_cutoff],
        )
        .map_err(|e| e.to_string())?;

        conn.execute(
            "DELETE FROM metadata_cache WHERE cache_key IN (
                SELECT cache_key FROM metadata_cache ORDER BY fetched_at DESC LIMIT -1 OFFSET ?1
            )",
            params![max_rows as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn clear_metadata_cache(&self) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap();
        let n = conn
            .execute("DELETE FROM metadata_cache", [])
            .map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn metadata_cache_count(&self) -> usize {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM metadata_cache", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }
}

impl JournalStore for SqliteStore {
    fn create_run(&self, run: &RunRecord) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO runs
             (id, started_at, finished_at, options_snapshot, total_items, undone, destination_id, destination_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run.id,
                run.started_at,
                run.finished_at,
                run.options_snapshot,
                run.total_items as i64,
                if run.undone { 1 } else { 0 },
                run.destination_id,
                run.destination_name
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn insert_operation(&self, op: &OperationRecord) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let segs_json = serde_json::to_string(&op.destination_segments).unwrap_or_else(|_| "[]".into());
        let dirs_json = serde_json::to_string(&op.created_dirs).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "INSERT OR REPLACE INTO operations
             (id, run_id, item_id, source_parent_id, source_parent_name, source_file_id, file_name, final_name,
              destination_parent_id, destination_segments_json, state, bytes_total, bytes_done,
              is_companion, is_poster, failure_reason, created_dirs_json, cross_volume)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
            params![
                op.id,
                op.run_id,
                op.item_id,
                op.source_parent_id,
                op.source_parent_name,
                op.source_file_id,
                op.file_name,
                op.final_name,
                op.destination_parent_id,
                segs_json,
                op.state.as_str(),
                op.bytes_total as i64,
                op.bytes_done as i64,
                if op.is_companion { 1 } else { 0 },
                if op.is_poster { 1 } else { 0 },
                op.failure_reason,
                dirs_json,
                if op.cross_volume { 1 } else { 0 }
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn update_operation(&self, op: &OperationRecord) -> Result<(), String> {
        self.insert_operation(op)
    }

    fn operations_of(&self, run_id: &str) -> Result<Vec<OperationRecord>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, run_id, item_id, source_parent_id, source_parent_name, source_file_id,
                        file_name, final_name, destination_parent_id, destination_segments_json,
                        state, bytes_total, bytes_done, is_companion, is_poster, failure_reason,
                        created_dirs_json, cross_volume
                 FROM operations WHERE run_id = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![run_id], |row| {
                let segs_str: String = row.get(9)?;
                let state_str: String = row.get(10)?;
                let dirs_str: String = row.get(16)?;
                Ok(OperationRecord {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    item_id: row.get(2)?,
                    source_parent_id: row.get(3)?,
                    source_parent_name: row.get(4)?,
                    source_file_id: row.get(5)?,
                    file_name: row.get(6)?,
                    final_name: row.get(7)?,
                    destination_parent_id: row.get(8)?,
                    destination_segments: serde_json::from_str(&segs_str).unwrap_or_default(),
                    state: OperationState::from_str(&state_str),
                    bytes_total: row.get::<_, i64>(11)?.max(0) as u64,
                    bytes_done: row.get::<_, i64>(12)?.max(0) as u64,
                    is_companion: row.get::<_, i32>(13)? != 0,
                    is_poster: row.get::<_, i32>(14)? != 0,
                    failure_reason: row.get(15)?,
                    created_dirs: serde_json::from_str(&dirs_str).unwrap_or_default(),
                    cross_volume: row.get::<_, i32>(17)? != 0,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    fn run(&self, id: &str) -> Result<Option<RunRecord>, String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, started_at, finished_at, options_snapshot, total_items, undone, destination_id, destination_name
             FROM runs WHERE id = ?1",
            params![id],
            |row| {
                Ok(RunRecord {
                    id: row.get(0)?,
                    started_at: row.get(1)?,
                    finished_at: row.get(2)?,
                    options_snapshot: row.get(3)?,
                    total_items: row.get::<_, i64>(4)?.max(0) as usize,
                    undone: row.get::<_, i32>(5)? != 0,
                    destination_id: row.get(6)?,
                    destination_name: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    fn recent_runs(&self, limit: usize) -> Result<Vec<RunRecord>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, started_at, finished_at, options_snapshot, total_items, undone, destination_id, destination_name
                 FROM runs ORDER BY started_at DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(RunRecord {
                    id: row.get(0)?,
                    started_at: row.get(1)?,
                    finished_at: row.get(2)?,
                    options_snapshot: row.get(3)?,
                    total_items: row.get::<_, i64>(4)?.max(0) as usize,
                    undone: row.get::<_, i32>(5)? != 0,
                    destination_id: row.get(6)?,
                    destination_name: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    fn mark_run_finished(&self, run_id: &str, finished_at: i64) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE runs SET finished_at = ?1 WHERE id = ?2",
            params![finished_at, run_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn mark_run_undone(&self, run_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE runs SET undone = 1 WHERE id = ?1", params![run_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn unfinished_runs(&self) -> Result<Vec<RunRecord>, String> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, started_at, finished_at, options_snapshot, total_items, undone, destination_id, destination_name
                 FROM runs WHERE finished_at IS NULL ORDER BY started_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RunRecord {
                    id: row.get(0)?,
                    started_at: row.get(1)?,
                    finished_at: row.get(2)?,
                    options_snapshot: row.get(3)?,
                    total_items: row.get::<_, i64>(4)?.max(0) as usize,
                    undone: row.get::<_, i32>(5)? != 0,
                    destination_id: row.get(6)?,
                    destination_name: row.get(7)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }
}
