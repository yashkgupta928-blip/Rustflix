//! TMDB v3 API client with Nova-style fallback queries and low-RAM image sizing.

use reqwest::Client;
use serde::Deserialize;

use crate::models::{MediaKind, RustflixError, TmdbCandidate};
use crate::parser::{strip_diacritics, ParsedFilename};

const TMDB_API_BASE: &str = "https://api.themoviedb.org/3";
// Smaller image sizes keep memory low on 1-2 GB RAM Android TV devices
const POSTER_BASE: &str = "https://image.tmdb.org/t/p/w342";
const BACKDROP_BASE: &str = "https://image.tmdb.org/t/p/w780";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    results: Vec<SearchEntry>,
}

#[derive(Debug, Deserialize)]
struct SearchEntry {
    id: i64,
    title: Option<String>,
    name: Option<String>,
    overview: Option<String>,
    poster_path: Option<String>,
    backdrop_path: Option<String>,
    release_date: Option<String>,
    first_air_date: Option<String>,
    vote_average: Option<f32>,
}

pub struct TmdbClient {
    http: Client,
    api_key: String,
}

impl TmdbClient {
    pub fn new(api_key: String) -> Result<Self, RustflixError> {
        if api_key.trim().is_empty() {
            return Err(RustflixError::MissingApiKey);
        }
        let http = Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .build()?;
        Ok(Self {
            http,
            api_key: api_key.trim().to_string(),
        })
    }

    pub async fn auto_match(&self, parsed: &ParsedFilename) -> Result<Option<TmdbCandidate>, RustflixError> {
        if parsed.clean_title.is_empty() {
            return Ok(None);
        }

        // 1. Primary query with year hint
        let mut hits = self
            .search(&parsed.clean_title, parsed.kind.clone(), parsed.year)
            .await?;

        // 2. Fallback: drop year hint if no match
        if hits.is_empty() && parsed.year.is_some() {
            hits = self
                .search(&parsed.clean_title, parsed.kind.clone(), None)
                .await?;
        }

        // 3. Nova-style fallback: retry without diacritics
        if hits.is_empty() {
            let ascii = strip_diacritics(&parsed.clean_title);
            if ascii != parsed.clean_title {
                hits = self.search(&ascii, parsed.kind.clone(), None).await?;
            }
        }

        Ok(hits.into_iter().next())
    }

    pub async fn search(
        &self,
        query: &str,
        kind: MediaKind,
        year: Option<i32>,
    ) -> Result<Vec<TmdbCandidate>, RustflixError> {
        let endpoint = match kind {
            MediaKind::Episode => "search/tv",
            MediaKind::Movie | MediaKind::Unknown => "search/movie",
        };
        let encoded = urlencoding::encode(query.trim());
        let mut url = format!(
            "{TMDB_API_BASE}/{endpoint}?api_key={}&query={encoded}&include_adult=false",
            self.api_key
        );
        if let Some(y) = year {
            match kind {
                MediaKind::Episode => url.push_str(&format!("&first_air_date_year={y}")),
                _ => url.push_str(&format!("&year={y}")),
            }
        }

        let resp = self.http.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(RustflixError::Network {
                msg: format!("TMDB HTTP {}", resp.status()),
            });
        }
        let body: SearchResponse = resp.json().await?;
        let out = body
            .results
            .into_iter()
            .take(12)
            .map(|e| to_candidate(e, kind.clone()))
            .collect();
        Ok(out)
    }

    pub async fn fetch_by_id(
        &self,
        tmdb_id: i64,
        kind: MediaKind,
    ) -> Result<TmdbCandidate, RustflixError> {
        let endpoint = match kind {
            MediaKind::Episode => "tv",
            MediaKind::Movie | MediaKind::Unknown => "movie",
        };
        let url = format!("{TMDB_API_BASE}/{endpoint}/{tmdb_id}?api_key={}", self.api_key);
        let resp = self.http.get(&url).send().await?;
        if !resp.status().is_success() {
            return Err(RustflixError::Network {
                msg: format!("TMDB details HTTP {}", resp.status()),
            });
        }
        let entry: SearchEntry = resp.json().await?;
        Ok(to_candidate(entry, kind))
    }
}

fn to_candidate(e: SearchEntry, kind: MediaKind) -> TmdbCandidate {
    let title = e
        .title
        .or(e.name)
        .unwrap_or_else(|| "Untitled".to_string());
    let date_str = e.release_date.or(e.first_air_date).unwrap_or_default();
    let year = date_str
        .split('-')
        .next()
        .and_then(|y| y.parse::<i32>().ok());
    let poster_url = e.poster_path.map(|p| format!("{POSTER_BASE}{p}"));
    let backdrop_url = e.backdrop_path.map(|p| format!("{BACKDROP_BASE}{p}"));

    TmdbCandidate {
        tmdb_id: e.id,
        media_kind: kind,
        title,
        year,
        overview: e.overview.unwrap_or_default(),
        poster_url,
        backdrop_url,
        rating: e.vote_average,
    }
}
