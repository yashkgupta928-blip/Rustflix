//! Unified MediaSource abstraction for Local, SMB (v1), and UPnP/DLNA (v2).

use std::path::{Path, PathBuf};

use crate::models::{RustflixError, SmbShare, SourceKind, SubtitleTrack};
use crate::parser::{file_stem, is_video_file, subtitle_mime_type};

#[derive(Debug, Clone)]
pub struct DiscoveredFile {
    pub source_kind: SourceKind,
    pub smb_share_id: Option<i64>,
    pub file_path: String,
    pub file_name: String,
    pub parent_folder: Option<String>,
    pub file_size: i64,
    pub external_subtitles: Vec<SubtitleTrack>,
}

/// Scan a local or USB folder recursively for video files and matching sidecar subtitles.
pub fn scan_local_folder(root: &Path) -> Result<Vec<DiscoveredFile>, RustflixError> {
    let mut results = Vec::new();
    walk_local_dir(root, &mut results)?;
    Ok(results)
}

fn walk_local_dir(dir: &Path, out: &mut Vec<DiscoveredFile>) -> Result<(), RustflixError> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut videos: Vec<(PathBuf, String, i64)> = Vec::new();
    let mut subs: Vec<(PathBuf, String, &'static str)> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();

    for entry in std::fs::read_dir(dir)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            subdirs.push(path);
        } else if is_video_file(&name) {
            let size = entry.metadata().map(|m| m.len() as i64).unwrap_or(0);
            videos.push((path, name, size));
        } else if let Some(mime) = subtitle_mime_type(&name) {
            subs.push((path, name, mime));
        }
    }

    let parent_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string());

    for (vpath, vname, vsize) in videos {
        let vstem = file_stem(&vname).to_ascii_lowercase();
        let matched_subs = subs
            .iter()
            .filter(|(_, sname, _)| sname.to_ascii_lowercase().starts_with(&vstem))
            .map(|(spath, sname, mime)| SubtitleTrack {
                label: sname.clone(),
                language: guess_sub_lang(sname, &vstem),
                mime_type: (*mime).to_string(),
                uri: format!("file://{}", spath.to_string_lossy()),
            })
            .collect();

        out.push(DiscoveredFile {
            source_kind: SourceKind::Local,
            smb_share_id: None,
            file_path: vpath.to_string_lossy().to_string(),
            file_name: vname,
            parent_folder: parent_name.clone(),
            file_size: vsize,
            external_subtitles: matched_subs,
        });
    }

    for sub in subdirs {
        let _ = walk_local_dir(&sub, out);
    }
    Ok(())
}

/// Scan an SMB2/3 share using the pure-Rust `smb2` crate.
pub async fn scan_smb_share(
    share: &SmbShare,
    proxy_port: u16,
) -> Result<Vec<DiscoveredFile>, RustflixError> {
    let addr = format!("{}:{}", share.host, share.port);
    let mut client = smb2::connect(&addr, &share.username, &share.password)
        .await
        .map_err(|e| RustflixError::Smb {
            msg: format!("SMB connect failed: {e}"),
        })?;
    let mut tree = client
        .connect_share(&share.share_name)
        .await
        .map_err(|e| RustflixError::Smb {
            msg: format!("SMB share connect failed: {e}"),
        })?;

    let mut out = Vec::new();
    let mut queue = vec![share.base_path.trim_matches('/').to_string()];

    while let Some(rel_dir) = queue.pop() {
        let entries = match client.list_directory(&mut tree, &rel_dir).await {
            Ok(e) => e,
            Err(_) => continue,
        };

        let mut videos: Vec<(String, String, i64)> = Vec::new();
        let mut subs: Vec<(String, String, &'static str)> = Vec::new();

        for entry in entries {
            let name = entry.name.clone();
            if name == "." || name == ".." || name.starts_with('.') {
                continue;
            }
            let full_rel = if rel_dir.is_empty() {
                name.clone()
            } else {
                format!("{rel_dir}/{name}")
            };

            if entry.is_dir {
                queue.push(full_rel);
            } else if is_video_file(&name) {
                videos.push((full_rel, name, entry.size as i64));
            } else if let Some(mime) = subtitle_mime_type(&name) {
                subs.push((full_rel, name, mime));
            }
        }

        let parent_name = rel_dir
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        for (vrel, vname, vsize) in videos {
            let vstem = file_stem(&vname).to_ascii_lowercase();
            let matched_subs = subs
                .iter()
                .filter(|(_, sname, _)| sname.to_ascii_lowercase().starts_with(&vstem))
                .map(|(srel, sname, mime)| SubtitleTrack {
                    label: sname.clone(),
                    language: guess_sub_lang(sname, &vstem),
                    mime_type: (*mime).to_string(),
                    uri: format!(
                        "http://127.0.0.1:{proxy_port}/smb/{}/{}",
                        share.id,
                        urlencoding::encode(srel)
                    ),
                })
                .collect();

            out.push(DiscoveredFile {
                source_kind: SourceKind::Smb,
                smb_share_id: Some(share.id),
                file_path: vrel,
                file_name: vname,
                parent_folder: parent_name.clone(),
                file_size: vsize,
                external_subtitles: matched_subs,
            });
        }
    }

    Ok(out)
}

fn guess_sub_lang(sub_name: &str, video_stem_lower: &str) -> Option<String> {
    let lower = sub_name.to_ascii_lowercase();
    let rest = lower.strip_prefix(video_stem_lower)?;
    let parts: Vec<&str> = rest.split('.').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 2 && (2..=3).contains(&parts[0].len()) {
        Some(parts[0].to_string())
    } else {
        None
    }
}
