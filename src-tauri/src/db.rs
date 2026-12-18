use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::models::*;

const FTS_CREATE: &str = r#"
CREATE VIRTUAL TABLE file_fts USING fts5(
    path UNINDEXED,
    name,
    content,
    tokenize = 'unicode61 remove_diacritics 0'
);
"#;

pub struct Database {
    conn: Mutex<Connection>,
    pub path: PathBuf,
}

impl Database {
    pub fn new(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)
            .with_context(|| format!("Failed to open database at {}", path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "mmap_size", 268_435_456_i64)?;
        Self::init(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
        })
    }

    fn init(conn: &mut Connection) -> Result<()> {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS files (
                id INTEGER PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                ext TEXT NOT NULL,
                size INTEGER NOT NULL DEFAULT 0,
                created_at TEXT,
                modified_at TEXT,
                hash TEXT,
                indexed_at TEXT,
                is_image INTEGER NOT NULL DEFAULT 0,
                ocr_text TEXT,
                content TEXT,
                error TEXT
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS file_fts USING fts5(
                path UNINDEXED,
                name,
                content,
                tokenize = 'unicode61 remove_diacritics 0'
            );

            CREATE TABLE IF NOT EXISTS search_history (
                id INTEGER PRIMARY KEY,
                query_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                result_count INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS saved_searches (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                query_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS indexing_errors (
                id INTEGER PRIMARY KEY,
                path TEXT NOT NULL,
                message TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            "#,
        )?;

        // Upgrade databases created by earlier versions without losing indexed
        // file metadata. Adding a column that already exists is a no-op.
        for (column, definition) in [
            ("size", "INTEGER NOT NULL DEFAULT 0"),
            ("created_at", "TEXT"),
            ("modified_at", "TEXT"),
            ("hash", "TEXT"),
            ("indexed_at", "TEXT"),
            ("is_image", "INTEGER NOT NULL DEFAULT 0"),
            ("ocr_text", "TEXT"),
            ("content", "TEXT"),
            ("error", "TEXT"),
        ] {
            if !Self::table_has_column(conn, "files", column)? {
                conn.execute(
                    &format!("ALTER TABLE files ADD COLUMN {column} {definition}"),
                    [],
                )?;
            }
        }
        // Redundant indexes from earlier versions slow down bulk indexing.
        conn.execute_batch(
            "DROP INDEX IF EXISTS idx_files_path;
             DROP INDEX IF EXISTS idx_files_ext;
             DROP INDEX IF EXISTS idx_files_modified;",
        )?;

        let fts_sql: Option<String> = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='file_fts'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let needs_fts_rebuild = match fts_sql.as_deref() {
            Some(sql) => {
                !sql.contains("name") || !sql.contains("content") || sql.contains("_norm")
            }
            None => true,
        };
        if needs_fts_rebuild {
            Self::rebuild_fts(conn)?;
        }
        Ok(())
    }

    fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if name == column {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn rebuild_fts(conn: &mut Connection) -> Result<()> {
        let tx = conn.transaction()?;
        tx.execute_batch("DROP TABLE IF EXISTS file_fts;")?;
        tx.execute_batch(FTS_CREATE)?;
        let rows: Vec<(String, String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT path, name, COALESCE(content,''), COALESCE(ocr_text,'') FROM files",
            )?;
            let mapped = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    combined_content(&row.get::<_, String>(2)?, &row.get::<_, String>(3)?),
                ))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (path, name, content) in rows {
            tx.execute(
                "INSERT INTO file_fts(path,name,content) VALUES(?1,?2,?3)",
                params![path, name, content],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn upsert_file(
        &self,
        meta: &FileMeta,
        fingerprint: &str,
        content: &str,
        ocr_text: Option<&str>,
        is_image: bool,
    ) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let now = now_iso();
        let extension = meta.extension.to_lowercase();
        tx.execute(
            r#"INSERT INTO files(path,name,ext,size,created_at,modified_at,hash,indexed_at,is_image,ocr_text,content,error)
               VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,NULL)
               ON CONFLICT(path) DO UPDATE SET
                   name=excluded.name,
                   ext=excluded.ext,
                   size=excluded.size,
                   created_at=excluded.created_at,
                   modified_at=excluded.modified_at,
                   hash=excluded.hash,
                   indexed_at=excluded.indexed_at,
                   is_image=excluded.is_image,
                   ocr_text=excluded.ocr_text,
                   content=excluded.content,
                   error=NULL"#,
            params![
                meta.path,
                meta.name,
                extension,
                meta.size as i64,
                meta.created,
                meta.modified,
                fingerprint,
                now,
                if is_image { 1i64 } else { 0i64 },
                ocr_text,
                content
            ],
        )?;
        tx.execute("DELETE FROM file_fts WHERE path=?1", params![meta.path])?;
        let combined = combined_content(content, ocr_text.unwrap_or(""));
        tx.execute(
            "INSERT INTO file_fts(path,name,content) VALUES(?1,?2,?3)",
            params![meta.path, meta.name, combined],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_file(&self, path: &str) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM files WHERE path=?1", params![path])?;
        tx.execute("DELETE FROM file_fts WHERE path=?1", params![path])?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_file_fingerprint(&self, path: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT hash FROM files WHERE path=?1")?;
        let result = stmt
            .query_row(params![path], |row| row.get::<_, Option<String>>(0))
            .optional()?;
        Ok(result.flatten())
    }

    pub fn indexed_count(&self) -> Result<u64> {
        let conn = self.conn.lock();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    pub fn get_index_stats(&self) -> Result<IndexStats> {
        let conn = self.conn.lock();
        let total_indexed: i64 = conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
        let errors: i64 =
            conn.query_row("SELECT COUNT(*) FROM indexing_errors", [], |r| r.get(0))?;
        let last_indexed_at: Option<String> = conn
            .query_row("SELECT MAX(indexed_at) FROM files", [], |r| r.get(0))
            .optional()?
            .flatten();
        drop(conn);
        Ok(IndexStats {
            total_indexed: total_indexed.max(0) as u64,
            pending: 0,
            errors: errors.max(0) as u64,
            last_indexed_at,
            db_size_bytes: self.disk_size(),
            watched_folders: Vec::new(),
        })
    }

    fn disk_size(&self) -> u64 {
        let main = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let mut wal = self.path.as_os_str().to_os_string();
        wal.push("-wal");
        let wal_size = std::fs::metadata(wal).map(|m| m.len()).unwrap_or(0);
        main.saturating_add(wal_size)
    }

    pub fn log_error(&self, path: &str, message: &str) {
        let conn = self.conn.lock();
        let _ = conn.execute(
            "INSERT INTO indexing_errors(path,message,created_at) VALUES(?1,?2,?3)",
            params![path, message, now_iso()],
        );
    }

    pub fn clear_errors(&self) -> Result<()> {
        self.conn.lock().execute("DELETE FROM indexing_errors", [])?;
        Ok(())
    }

    /// Full-text query joined with file metadata in a single SQLite query.
    pub fn search_fts(
        &self,
        fts_query: &str,
        limit: usize,
    ) -> Result<Vec<(SearchResultItem, String)>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            r#"SELECT f.path, f.name, f.ext, f.size, f.modified_at, f.created_at,
                      snippet(file_fts, 2, '[[', ']]', ' … ', 24)
               FROM file_fts
               JOIN files f ON f.path = file_fts.path
               WHERE file_fts MATCH ?1
               ORDER BY rank
               LIMIT ?2"#,
        )?;
        let limit = limit.min(i64::MAX as usize) as i64;
        let rows = stmt.query_map(params![fts_query, limit], |row| {
            Ok((file_record_from_row(row)?, row.get::<_, String>(6)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn all_file_records(&self) -> Result<Vec<SearchResultItem>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT path,name,ext,size,modified_at,created_at FROM files ORDER BY path",
        )?;
        let rows = stmt.query_map([], file_record_from_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_file_record(&self, path: &str) -> Result<Option<SearchResultItem>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT path,name,ext,size,modified_at,created_at FROM files WHERE path=?1",
        )?;
        let result = stmt
            .query_row(params![path], file_record_from_row)
            .optional()?;
        Ok(result)
    }

    pub fn get_indexed_content(&self, path: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT COALESCE(content,''), COALESCE(ocr_text,'') FROM files WHERE path=?1",
        )?;
        let result = stmt
            .query_row(params![path], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .optional()?;
        Ok(result.map(|(content, ocr)| combined_content(&content, &ocr)))
    }

    pub fn all_indexed_paths(&self) -> Result<Vec<String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT path FROM files")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_history(&self, query: &SearchQuery, result_count: usize) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO search_history(query_json,created_at,result_count) VALUES(?1,?2,?3)",
            params![
                serde_json::to_string(query)?,
                now_iso(),
                result_count as i64
            ],
        )?;
        tx.execute(
            "DELETE FROM search_history WHERE id NOT IN (SELECT id FROM search_history ORDER BY id DESC LIMIT 200)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_search_history(&self, limit: i64) -> Result<Vec<SearchHistoryItem>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id,query_json,created_at,result_count FROM search_history ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit.clamp(1, 1000)], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, query_json, created_at, result_count) = row?;
            if let Ok(query) = serde_json::from_str::<SearchQuery>(&query_json) {
                out.push(SearchHistoryItem {
                    id,
                    query,
                    created_at,
                    result_count,
                });
            }
        }
        Ok(out)
    }

    pub fn clear_search_history(&self) -> Result<()> {
        self.conn.lock().execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    pub fn delete_history_item(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM search_history WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn get_saved_searches(&self) -> Result<Vec<SavedSearch>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id,name,query_json,created_at,updated_at FROM saved_searches ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, query_json, created_at, updated_at) = row?;
            if let Ok(query) = serde_json::from_str::<SearchQuery>(&query_json) {
                out.push(SavedSearch {
                    id,
                    name,
                    query,
                    created_at,
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    pub fn save_search(&self, name: &str, query: &SearchQuery) -> Result<SavedSearch> {
        let conn = self.conn.lock();
        let now = now_iso();
        conn.execute(
            "INSERT INTO saved_searches(name,query_json,created_at,updated_at) VALUES(?1,?2,?3,?4)",
            params![name, serde_json::to_string(query)?, now, now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(SavedSearch {
            id,
            name: name.to_string(),
            query: query.clone(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn delete_saved_search(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM saved_searches WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn update_saved_search(
        &self,
        id: i64,
        name: &str,
        query: &SearchQuery,
    ) -> Result<SavedSearch> {
        let conn = self.conn.lock();
        let now = now_iso();
        let changed = conn.execute(
            "UPDATE saved_searches SET name=?1, query_json=?2, updated_at=?3 WHERE id=?4",
            params![name, serde_json::to_string(query)?, now, id],
        )?;
        if changed == 0 {
            return Err(anyhow!("Saved search not found: {id}"));
        }
        let mut stmt = conn.prepare(
            "SELECT id,name,query_json,created_at,updated_at FROM saved_searches WHERE id=?1",
        )?;
        let saved = stmt.query_row(params![id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        Ok(SavedSearch {
            id: saved.0,
            name: saved.1,
            query: serde_json::from_str(&saved.2)?,
            created_at: saved.3,
            updated_at: saved.4,
        })
    }
}

fn combined_content(content: &str, ocr: &str) -> String {
    match (content.is_empty(), ocr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => content.to_string(),
        (true, false) => ocr.to_string(),
        (false, false) => format!("{content}\n{ocr}"),
    }
}

fn file_record_from_row(row: &Row<'_>) -> rusqlite::Result<SearchResultItem> {
    let size: i64 = row.get(3)?;
    Ok(SearchResultItem {
        path: row.get(0)?,
        name: row.get(1)?,
        extension: row.get(2)?,
        size: size.max(0) as u64,
        modified: row.get(4)?,
        created: row.get(5)?,
        match_count: 0,
        snippet: String::new(),
        score: 0.0,
        source: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_database_schema() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("it-tests")
            .join(format!("afs_migrate_{}_{}", std::process::id(), unique));
        std::fs::create_dir_all(&dir).expect("create dir");
        let db_path = dir.join("legacy.db");
        {
            // Minimal schema resembling the very first 0.1.0 database.
            let conn = Connection::open(&db_path).expect("legacy open");
            conn.execute_batch(
                r#"
                CREATE TABLE files (
                    id INTEGER PRIMARY KEY,
                    path TEXT NOT NULL UNIQUE,
                    name TEXT NOT NULL,
                    ext TEXT NOT NULL,
                    size INTEGER NOT NULL DEFAULT 0,
                    content TEXT,
                    hash TEXT
                );
                CREATE INDEX idx_files_path ON files(path);
                CREATE VIRTUAL TABLE file_fts USING fts5(
                    path UNINDEXED,
                    name,
                    content,
                    name_norm,
                    content_norm,
                    tokenize = 'unicode61 remove_diacritics 0'
                );
                INSERT INTO files(path,name,ext,size,content,hash)
                    VALUES('C:\fixture\yo.txt','yo.txt','txt',20,'Ёлка и ёжик','fp');
                INSERT INTO file_fts(path,name,content,name_norm,content_norm)
                    VALUES('C:\fixture\yo.txt','yo.txt','Ёлка и ёжик','yo.txt','елка и ежик');
                "#,
            )
            .expect("legacy schema");
        }

        let db = Database::new(&db_path).expect("migrate db");
        let query = "(name:\"елка\" OR name:\"ёлка\" OR content:\"елка\" OR content:\"ёлка\")";
        let rows = db.search_fts(query, 10).expect("search migrated fts");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.name, "yo.txt");
        let content = db
            .get_indexed_content("C:\\fixture\\yo.txt")
            .expect("content")
            .unwrap_or_default();
        assert!(content.contains("Ёлка"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
