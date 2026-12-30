use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum, Serialize, Deserialize)]
pub enum MediaKind {
    Movie,
    Episode,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum, Serialize, Deserialize)]
pub enum SourceKind {
    Local,
    Smb,
    // Reserved for v2 UPnP/DLNA support
    Upnp,
}

#[derive(Debug, Clone, uniffi::Record, Serialize, Deserialize)]
pub struct SmbShare {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub share_name: String,
    pub base_path: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, uniffi::Record, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub label: String,
    pub language: Option<String>,
    pub mime_type: String,
    /// Local file:// URI or http://127.0.0.1:<port>/sub?... URL
    pub uri: String,
}

#[derive(Debug, Clone, uniffi::Record, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: i64,
    pub source_kind: SourceKind,
    pub smb_share_id: Option<i64>,
    pub file_path: String,
    pub file_name: String,
    pub file_size: i64,
    pub media_kind: MediaKind,
    pub title: String,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub tmdb_id: Option<i64>,
    pub overview: String,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub rating: Option<f32>,
    pub is_matched: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub watched: bool,
    pub last_played_at: i64,
    pub external_subtitles: Vec<SubtitleTrack>,
}

#[derive(Debug, Clone, uniffi::Record, Serialize, Deserialize)]
pub struct TmdbCandidate {
    pub tmdb_id: i64,
    pub media_kind: MediaKind,
    pub title: String,
    pub year: Option<i32>,
    pub overview: String,
    pub poster_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub rating: Option<f32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LibrarySections {
    pub continue_watching: Vec<MediaItem>,
    pub movies: Vec<MediaItem>,
    pub tv_shows: Vec<MediaItem>,
    pub unidentified: Vec<MediaItem>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ScanReport {
    pub files_found: u32,
    pub newly_scraped: u32,
    pub unidentified_count: u32,
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum RustflixError {
    #[error("Database error: {msg}")]
    Database { msg: String },
    #[error("Network error: {msg}")]
    Network { msg: String },
    #[error("SMB error: {msg}")]
    Smb { msg: String },
    #[error("TMDB API key is not set")]
    MissingApiKey,
    #[error("Item not found: {msg}")]
    NotFound { msg: String },
    #[error("IO error: {msg}")]
    Io { msg: String },
}

impl From<rusqlite::Error> for RustflixError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database { msg: e.to_string() }
    }
}

impl From<std::io::Error> for RustflixError {
    fn from(e: std::io::Error) -> Self {
        Self::Io { msg: e.to_string() }
    }
}

impl From<reqwest::Error> for RustflixError {
    fn from(e: reqwest::Error) -> Self {
        Self::Network { msg: e.to_string() }
    }
}
