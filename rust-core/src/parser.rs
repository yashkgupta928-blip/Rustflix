//! Nova-inspired filename parser for Movies & TV Episodes.
//! Strips codec, resolution, source, audio, and release-group noise before TMDB lookup.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::models::MediaKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFilename {
    pub kind: MediaKind,
    pub clean_title: String,
    pub year: Option<i32>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
}

static EPISODE_SXE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[\s._\-\(\[])S(\d{1,2})[\s._\-]*E(\d{1,3})(?:[\s._\-\)\]]|$)").unwrap());
static EPISODE_X: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[\s._\-\(\[])(\d{1,2})x(\d{1,3})(?:[\s._\-\)\]]|$)").unwrap());
static YEAR_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?:^|[\s._\-\(\[])((?:19|20)\d{2})(?:[\s._\-\)\]]|$)").unwrap());
static NOISE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)(2160p|1080p|720p|480p|4k|uhd|hdr10\+?|dv|dolby\.?vision|bluray|blu-ray|bdrip|brrip|web-?dl|webrip|hdtv|dvdrip|remux|x264|x265|h\.?264|h\.?265|hevc|av1|xvid|divx|10bit|8bit|aac\d?\.?\d?|ac3|eac3|ddp\d?\.?\d?|dts(?:-?hd)?|truehd|atmos|flac|mp3|dual[\s._-]?audio|multi|repack|proper|extended|unrated|directors[\s._-]?cut|yify|yts|rarbg|sparks|ettv|eztv).*",
    )
    .unwrap()
});
static BRACKETS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[[^\]]*\]|\([^\)]*\)").unwrap());
static MULTI_SPACE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());

pub fn is_video_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.rsplit('.').next(),
        Some("mkv" | "mp4" | "m4v" | "avi" | "mov" | "webm" | "ts" | "m2ts" | "wmv" | "flv")
    )
}

pub fn subtitle_mime_type(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    match lower.rsplit('.').next() {
        Some("srt") => Some("application/x-subrip"),
        Some("vtt") => Some("text/vtt"),
        Some("ass" | "ssa") => Some("text/x-ssa"),
        _ => None,
    }
}

pub fn file_stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(idx) if idx > 0 => &name[..idx],
        _ => name,
    }
}

pub fn parse_media_filename(filename: &str, parent_folder: Option<&str>) -> ParsedFilename {
    let stem = file_stem(filename);

    // 1. Check TV episode patterns (S01E02 or 1x02)
    if let Some(caps) = EPISODE_SXE.captures(stem).or_else(|| EPISODE_X.captures(stem)) {
        let season = caps.get(1).and_then(|m| m.as_str().parse::<i32>().ok());
        let episode = caps.get(2).and_then(|m| m.as_str().parse::<i32>().ok());
        let before = &stem[..caps.get(0).unwrap().start()];
        let mut title = clean_title_fragment(before);

        // Nova-style fallback: if filename starts with S01E02, use parent folder name
        if title.is_empty() {
            if let Some(folder) = parent_folder {
                title = clean_title_fragment(folder);
            }
        }
        let year = extract_year(before).or_else(|| parent_folder.and_then(extract_year));
        return ParsedFilename {
            kind: MediaKind::Episode,
            clean_title: title,
            year,
            season,
            episode,
        };
    }

    // 2. Movie pattern: extract year and clean prefix
    let year = extract_year(stem).or_else(|| parent_folder.and_then(extract_year));
    let mut raw = stem.to_string();
    if let Some(m) = YEAR_RE.find(stem) {
        if m.start() > 1 {
            raw = stem[..m.start()].to_string();
        }
    }
    let mut title = clean_title_fragment(&raw);
    if title.is_empty() {
        title = clean_title_fragment(stem);
    }

    ParsedFilename {
        kind: MediaKind::Movie,
        clean_title: title,
        year,
        season: None,
        episode: None,
    }
}

fn extract_year(text: &str) -> Option<i32> {
    YEAR_RE
        .captures_iter(text)
        .last()
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<i32>().ok())
        .filter(|&y| (1900..=2099).contains(&y))
}

fn clean_title_fragment(raw: &str) -> String {
    let no_brackets = BRACKETS_RE.replace_all(raw, " ");
    let no_noise = NOISE_RE.replace(&no_brackets, "");
    let spaced = no_noise.replace(['.', '_', '-'], " ");
    MULTI_SPACE_RE.replace_all(&spaced, " ").trim().to_string()
}

/// Strip basic Latin diacritics for Nova-style retry when a localized title returns 0 TMDB hits.
pub fn strip_diacritics(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            'ç' => 'c',
            'Ç' => 'C',
            _ => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_with_year_and_tags() {
        let parsed = parse_media_filename("Inception.2010.1080p.BluRay.x264-SPARKS.mkv", None);
        assert_eq!(parsed.kind, MediaKind::Movie);
        assert_eq!(parsed.clean_title, "Inception");
        assert_eq!(parsed.year, Some(2010));
    }

    #[test]
    fn parses_tv_episode() {
        let parsed = parse_media_filename("Breaking.Bad.S02E09.720p.WEB-DL.mkv", None);
        assert_eq!(parsed.kind, MediaKind::Episode);
        assert_eq!(parsed.clean_title, "Breaking Bad");
        assert_eq!(parsed.season, Some(2));
        assert_eq!(parsed.episode, Some(9));
    }

    #[test]
    fn falls_back_to_parent_folder_for_bare_episode() {
        let parsed = parse_media_filename("S01E03.1080p.mkv", Some("The.Last.of.Us.2023"));
        assert_eq!(parsed.kind, MediaKind::Episode);
        assert_eq!(parsed.clean_title, "The Last of Us 2023");
        assert_eq!(parsed.year, Some(2023));
        assert_eq!(parsed.season, Some(1));
        assert_eq!(parsed.episode, Some(3));
    }
}
