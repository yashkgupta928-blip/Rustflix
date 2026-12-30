//! SQLite persistence for settings, SMB shares, media library, and resume positions.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{
    MediaItem, MediaKind, RustflixError, SmbShare, SourceKind, SubtitleTrack, TmdbCandidate,
};

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, RustflixError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA cache_size = -2000;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS local_folders (
                path TEXT PRIMARY KEY
            );

            CREATE TABLE IF NOT EXISTS smb_shares (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                host TEXT NOT NULL,
                port INTEGER NOT NULL DEFAULT 445,
                share_name TEXT NOT NULL,
                base_path TEXT NOT NULL DEFAULT '',
                username TEXT NOT NULL DEFAULT '',
                password TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS media_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                source_kind TEXT NOT NULL,
                smb_share_id INTEGER,
                file_path TEXT NOT NULL UNIQUE,
                file_name TEXT NOT NULL,
                file_size INTEGER NOT NULL DEFAULT 0,
                media_kind TEXT NOT NULL,
                title TEXT NOT NULL,
                year INTEGER,
                season INTEGER,
                episode INTEGER,
                tmdb_id INTEGER,
                overview TEXT NOT NULL DEFAULT '',
                poster_url TEXT,
                backdrop_url TEXT,
                rating REAL,
                is_matched INTEGER NOT NULL DEFAULT 0,
                manual_match INTEGER NOT NULL DEFAULT 0,
                position_ms INTEGER NOT NULL DEFAULT 0,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                watched INTEGER NOT NULL DEFAULT 0,
                last_played_at INTEGER NOT NULL DEFAULT 0,
                subtitles_json TEXT NOT NULL DEFAULT '[]'
            );

            CREATE INDEX IF NOT EXISTS idx_media_last_played ON media_items(last_played_at DESC);
            CREATE INDEX IF NOT EXISTS idx_media_kind ON media_items(media_kind, is_matched);
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, RustflixError> {
        let conn = self.conn.lock().unwrap();
        let val = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn add_local_folder(&self, path: &str) -> Result<(), RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO local_folders (path) VALUES (?1)",
            params![path],
        )?;
        Ok(())
    }

    pub fn list_local_folders(&self) -> Result<Vec<String>, RustflixError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT path FROM local_folders ORDER BY path")?;
        let rows = stmt
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(rows)
    }

    pub fn add_smb_share(&self, share: &SmbShare) -> Result<i64, RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO smb_shares (name, host, port, share_name, base_path, username, password)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                share.name,
                share.host,
                share.port as i64,
                share.share_name,
                share.base_path,
                share.username,
                share.password
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn delete_smb_share(&self, share_id: i64) -> Result<(), RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM media_items WHERE smb_share_id = ?1", params![share_id])?;
        conn.execute("DELETE FROM smb_shares WHERE id = ?1", params![share_id])?;
        Ok(())
    }

    pub fn list_smb_shares(&self) -> Result<Vec<SmbShare>, RustflixError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, host, port, share_name, base_path, username, password
             FROM smb_shares ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SmbShare {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    host: r.get(2)?,
                    port: r.get::<_, i64>(3)? as u16,
                    share_name: r.get(4)?,
                    base_path: r.get(5)?,
                    username: r.get(6)?,
                    password: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_smb_share(&self, share_id: i64) -> Result<SmbShare, RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, name, host, port, share_name, base_path, username, password
             FROM smb_shares WHERE id = ?1",
            params![share_id],
            |r| {
                Ok(SmbShare {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    host: r.get(2)?,
                    port: r.get::<_, i64>(3)? as u16,
                    share_name: r.get(4)?,
                    base_path: r.get(5)?,
                    username: r.get(6)?,
                    password: r.get(7)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| RustflixError::NotFound {
            msg: format!("SMB share {share_id}"),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_discovered_file(
        &self,
        source_kind: SourceKind,
        smb_share_id: Option<i64>,
        file_path: &str,
        file_name: &str,
        file_size: i64,
        media_kind: MediaKind,
        title: &str,
        year: Option<i32>,
        season: Option<i32>,
        episode: Option<i32>,
        subtitles: &[SubtitleTrack],
    ) -> Result<(i64, bool), RustflixError> {
        let conn = self.conn.lock().unwrap();
        let subs_json = serde_json::to_string(subtitles).unwrap_or_else(|_| "[]".into());
        let existing: Option<(i64, i64, i64)> = conn
            .query_row(
                "SELECT id, is_matched, manual_match FROM media_items WHERE file_path = ?1",
                params![file_path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        if let Some((id, is_matched, manual_match)) = existing {
            conn.execute(
                "UPDATE media_items SET file_size = ?1, subtitles_json = ?2 WHERE id = ?3",
                params![file_size, subs_json, id],
            )?;
            // Needs scraping only if not already matched and not manually locked
            return Ok((id, is_matched == 0 && manual_match == 0));
        }

        conn.execute(
            "INSERT INTO media_items (
                source_kind, smb_share_id, file_path, file_name, file_size,
                media_kind, title, year, season, episode, subtitles_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                source_kind_str(&source_kind),
                smb_share_id,
                file_path,
                file_name,
                file_size,
                media_kind_str(&media_kind),
                title,
                year,
                season,
                episode,
                subs_json
            ],
        )?;
        Ok((conn.last_insert_rowid(), true))
    }

    pub fn apply_tmdb_match(
        &self,
        media_id: i64,
        candidate: &TmdbCandidate,
        manual: bool,
    ) -> Result<(), RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE media_items SET
                media_kind = ?1,
                title = ?2,
                year = ?3,
                tmdb_id = ?4,
                overview = ?5,
                poster_url = ?6,
                backdrop_url = ?7,
                rating = ?8,
                is_matched = 1,
                manual_match = ?9
             WHERE id = ?10",
            params![
                media_kind_str(&candidate.media_kind),
                candidate.title,
                candidate.year,
                candidate.tmdb_id,
                candidate.overview,
                candidate.poster_url,
                candidate.backdrop_url,
                candidate.rating,
                if manual { 1 } else { 0 },
                media_id
            ],
        )?;
        Ok(())
    }

    pub fn save_playback_progress(
        &self,
        media_id: i64,
        position_ms: i64,
        duration_ms: i64,
        now_epoch_sec: i64,
    ) -> Result<(), RustflixError> {
        let watched = duration_ms > 0 && (position_ms as f64 / duration_ms as f64) >= 0.90;
        let stored_pos = if watched { 0 } else { position_ms.max(0) };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE media_items
             SET position_ms = ?1, duration_ms = ?2, watched = ?3, last_played_at = ?4
             WHERE id = ?5",
            params![stored_pos, duration_ms, if watched { 1 } else { 0 }, now_epoch_sec, media_id],
        )?;
        Ok(())
    }

    pub fn get_media_item(&self, media_id: i64) -> Result<MediaItem, RustflixError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, source_kind, smb_share_id, file_path, file_name, file_size,
                    media_kind, title, year, season, episode, tmdb_id, overview,
                    poster_url, backdrop_url, rating, is_matched, position_ms,
                    duration_ms, watched, last_played_at, subtitles_json
             FROM media_items WHERE id = ?1",
            params![media_id],
            row_to_media_item,
        )
        .optional()?
        .ok_or_else(|| RustflixError::NotFound {
            msg: format!("Media item {media_id}"),
        })
    }

    pub fn list_all_media(&self) -> Result<Vec<MediaItem>, RustflixError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_kind, smb_share_id, file_path, file_name, file_size,
                    media_kind, title, year, season, episode, tmdb_id, overview,
                    poster_url, backdrop_url, rating, is_matched, position_ms,
                    duration_ms, watched, last_played_at, subtitles_json
             FROM media_items ORDER BY title COLLATE NOCASE ASC",
        )?;
        let rows = stmt
            .query_map([], row_to_media_item)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

fn row_to_media_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<MediaItem> {
    let source_s: String = r.get(1)?;
    let kind_s: String = r.get(6)?;
    let subs_json: String = r.get(21)?;
    let subs: Vec<SubtitleTrack> = serde_json::from_str(&subs_json).unwrap_or_default();

    Ok(MediaItem {
        id: r.get(0)?,
        source_kind: parse_source_kind(&source_s),
        smb_share_id: r.get(2)?,
        file_path: r.get(3)?,
        file_name: r.get(4)?,
        file_size: r.get(5)?,
        media_kind: parse_media_kind(&kind_s),
        title: r.get(7)?,
        year: r.get(8)?,
        season: r.get(9)?,
        episode: r.get(10)?,
        tmdb_id: r.get(11)?,
        overview: r.get(12)?,
        poster_url: r.get(13)?,
        backdrop_url: r.get(14)?,
        rating: r.get(15)?,
        is_matched: r.get::<_, i64>(16)? != 0,
        position_ms: r.get(17)?,
        duration_ms: r.get(18)?,
        watched: r.get::<_, i64>(19)? != 0,
        last_played_at: r.get(20)?,
        external_subtitles: subs,
    })
}

fn source_kind_str(s: &SourceKind) -> &'static str {
    match s {
        SourceKind::Local => "local",
        SourceKind::Smb => "smb",
        SourceKind::Upnp => "upnp",
    }
}

fn parse_source_kind(s: &str) -> SourceKind {
    match s {
        "smb" => SourceKind::Smb,
        "upnp" => SourceKind::Upnp,
        _ => SourceKind::Local,
    }
}

fn media_kind_str(k: &MediaKind) -> &'static str {
    match k {
        MediaKind::Movie => "movie",
        MediaKind::Episode => "episode",
        MediaKind::Unknown => "unknown",
    }
}

fn parse_media_kind(s: &str) -> MediaKind {
    match s {
        "movie" => MediaKind::Movie,
        "episode" => MediaKind::Episode,
        _ => MediaKind::Unknown,
    }
}
