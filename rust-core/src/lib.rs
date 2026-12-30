//! Rustflix Core: UniFFI entry point for Kotlin Android TV & Phone UI.

mod db;
mod models;
mod parser;
mod proxy;
mod source;
mod tmdb;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::runtime::{Builder, Runtime};

pub use models::*;

uniffi::setup_scaffolding!();

#[derive(uniffi::Object)]
pub struct RustflixCore {
    db: Arc<db::Database>,
    rt: Runtime,
    proxy_port: u16,
}

#[uniffi::export]
impl RustflixCore {
    #[uniffi::constructor]
    pub fn new(db_path: String) -> Result<Arc<Self>, RustflixError> {
        let db = Arc::new(db::Database::open(&PathBuf::from(db_path))?);
        // Keep Tokio worker pool small (2 threads) for 1-2 GB RAM devices
        let rt = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;

        let db_for_proxy = Arc::clone(&db);
        let proxy_port = rt.block_on(proxy::start_proxy_server(db_for_proxy))?;

        Ok(Arc::new(Self { db, rt, proxy_port }))
    }

    pub fn get_proxy_port(&self) -> u16 {
        self.proxy_port
    }

    // --- Settings ---

    pub fn set_tmdb_api_key(&self, api_key: String) -> Result<(), RustflixError> {
        self.db.set_setting("tmdb_api_key", api_key.trim())
    }

    pub fn get_tmdb_api_key(&self) -> Result<String, RustflixError> {
        Ok(self.db.get_setting("tmdb_api_key")?.unwrap_or_default())
    }

    // --- Sources (Local + SMB) ---

    pub fn add_local_folder(&self, path: String) -> Result<(), RustflixError> {
        self.db.add_local_folder(&path)
    }

    pub fn list_local_folders(&self) -> Result<Vec<String>, RustflixError> {
        self.db.list_local_folders()
    }

    pub fn add_smb_share(
        &self,
        name: String,
        host: String,
        port: u16,
        share_name: String,
        base_path: String,
        username: String,
        password: String,
    ) -> Result<i64, RustflixError> {
        let share = SmbShare {
            id: 0,
            name,
            host,
            port: if port == 0 { 445 } else { port },
            share_name,
            base_path,
            username,
            password,
        };
        self.db.add_smb_share(&share)
    }

    pub fn list_smb_shares(&self) -> Result<Vec<SmbShare>, RustflixError> {
        self.db.list_smb_shares()
    }

    pub fn delete_smb_share(&self, share_id: i64) -> Result<(), RustflixError> {
        self.db.delete_smb_share(share_id)
    }

    // --- Library Scanning & TMDB Scraping ---

    pub fn scan_and_scrape_all(&self) -> Result<ScanReport, RustflixError> {
        let api_key = self.get_tmdb_api_key()?;
        let tmdb_client = tmdb::TmdbClient::new(api_key).ok();

        let mut discovered = Vec::new();
        for folder in self.db.list_local_folders()? {
            if let Ok(files) = source::scan_local_folder(&PathBuf::from(folder)) {
                discovered.extend(files);
            }
        }
        for share in self.db.list_smb_shares()? {
            if let Ok(files) = self
                .rt
                .block_on(source::scan_smb_share(&share, self.proxy_port))
            {
                discovered.extend(files);
            }
        }

        let files_found = discovered.len() as u32;
        let mut newly_scraped = 0u32;

        for file in discovered {
            let parsed = parser::parse_media_filename(
                &file.file_name,
                file.parent_folder.as_deref(),
            );
            let title = if parsed.clean_title.is_empty() {
                file.file_name.clone()
            } else {
                parsed.clean_title.clone()
            };

            let (media_id, needs_scrape) = self.db.upsert_discovered_file(
                file.source_kind,
                file.smb_share_id,
                &file.file_path,
                &file.file_name,
                file.file_size,
                parsed.kind.clone(),
                &title,
                parsed.year,
                parsed.season,
                parsed.episode,
                &file.external_subtitles,
            )?;

            if needs_scrape {
                if let Some(client) = &tmdb_client {
                    if let Ok(Some(hit)) = self.rt.block_on(client.auto_match(&parsed)) {
                        self.db.apply_tmdb_match(media_id, &hit, false)?;
                        newly_scraped += 1;
                    }
                }
            }
        }

        let all = self.db.list_all_media()?;
        let unidentified_count = all.iter().filter(|m| !m.is_matched).count() as u32;

        Ok(ScanReport {
            files_found,
            newly_scraped,
            unidentified_count,
        })
    }

    // --- Manual Rematching ---

    pub fn search_tmdb_manual(
        &self,
        query: String,
        media_kind: MediaKind,
    ) -> Result<Vec<TmdbCandidate>, RustflixError> {
        let api_key = self.get_tmdb_api_key()?;
        let client = tmdb::TmdbClient::new(api_key)?;
        self.rt.block_on(client.search(&query, media_kind, None))
    }

    pub fn apply_manual_match(
        &self,
        media_id: i64,
        tmdb_id: i64,
        media_kind: MediaKind,
    ) -> Result<MediaItem, RustflixError> {
        let api_key = self.get_tmdb_api_key()?;
        let client = tmdb::TmdbClient::new(api_key)?;
        let candidate = self.rt.block_on(client.fetch_by_id(tmdb_id, media_kind))?;
        self.db.apply_tmdb_match(media_id, &candidate, true)?;
        self.db.get_media_item(media_id)
    }

    // --- Library & Playback ---

    pub fn get_library_sections(&self) -> Result<LibrarySections, RustflixError> {
        let all = self.db.list_all_media()?;

        let mut continue_watching: Vec<MediaItem> = all
            .iter()
            .filter(|m| m.position_ms > 30_000 && !m.watched)
            .cloned()
            .collect();
        continue_watching.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));

        let movies = all
            .iter()
            .filter(|m| m.is_matched && m.media_kind == MediaKind::Movie)
            .cloned()
            .collect();

        let tv_shows = all
            .iter()
            .filter(|m| m.is_matched && m.media_kind == MediaKind::Episode)
            .cloned()
            .collect();

        let unidentified = all
            .iter()
            .filter(|m| !m.is_matched)
            .cloned()
            .collect();

        Ok(LibrarySections {
            continue_watching,
            movies,
            tv_shows,
            unidentified,
        })
    }

    pub fn get_media_item(&self, media_id: i64) -> Result<MediaItem, RustflixError> {
        self.db.get_media_item(media_id)
    }

    /// Returns a playable URI for Media3: `file://...` for local files or
    /// `http://127.0.0.1:<port>/smb/<share_id>/<encoded_path>` for SMB files.
    pub fn get_playback_url(&self, media_id: i64) -> Result<String, RustflixError> {
        let item = self.db.get_media_item(media_id)?;
        match item.source_kind {
            SourceKind::Local => Ok(format!("file://{}", item.file_path)),
            SourceKind::Smb => {
                let share_id = item.smb_share_id.ok_or_else(|| RustflixError::NotFound {
                    msg: "Missing SMB share ID".into(),
                })?;
                Ok(format!(
                    "http://127.0.0.1:{}/smb/{}/{}",
                    self.proxy_port,
                    share_id,
                    urlencoding::encode(&item.file_path)
                ))
            }
            SourceKind::Upnp => Ok(item.file_path),
        }
    }

    pub fn save_playback_progress(
        &self,
        media_id: i64,
        position_ms: i64,
        duration_ms: i64,
    ) -> Result<(), RustflixError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.db
            .save_playback_progress(media_id, position_ms, duration_ms, now)
    }
}
