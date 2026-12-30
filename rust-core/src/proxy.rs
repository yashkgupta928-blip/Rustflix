//! Lightweight local HTTP/1.1 Range streaming proxy (127.0.0.1).
//! Bridges AndroidX Media3 playback and external subtitle loading to SMB2/3 shares
//! with small fixed-size buffers to stay within 1-2 GB RAM budgets.

use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::db::Database;

const CHUNK_SIZE: usize = 128 * 1024; // 128 KB chunks for low RAM usage

pub async fn start_proxy_server(db: Arc<Database>) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let db_clone = Arc::clone(&db);
            tokio::spawn(async move {
                let _ = handle_connection(stream, db_clone).await;
            });
        }
    });

    Ok(port)
}

async fn handle_connection(mut stream: TcpStream, db: Arc<Database>) -> std::io::Result<()> {
    let mut reader = BufReader::new(&mut stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).await? == 0 {
        return Ok(());
    }

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("range") {
                range_header = Some(v.trim().to_string());
            }
        }
    }

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return write_error(&mut stream, 400, "Bad Request").await;
    }
    let method = parts[0];
    let path = parts[1];

    // Expected route: /smb/<share_id>/<url_encoded_rel_path>
    let Some(rest) = path.strip_prefix("/smb/") else {
        return write_error(&mut stream, 404, "Not Found").await;
    };
    let Some((share_id_str, encoded_path)) = rest.split_once('/') else {
        return write_error(&mut stream, 400, "Invalid SMB Route").await;
    };
    let Ok(share_id) = share_id_str.parse::<i64>() else {
        return write_error(&mut stream, 400, "Invalid Share ID").await;
    };
    let Ok(rel_path) = urlencoding::decode(encoded_path) else {
        return write_error(&mut stream, 400, "Bad Encoding").await;
    };

    let Ok(share) = db.get_smb_share(share_id) else {
        return write_error(&mut stream, 404, "Share Not Found").await;
    };

    let addr = format!("{}:{}", share.host, share.port);
    let Ok(mut client) = smb2::connect(&addr, &share.username, &share.password).await else {
        return write_error(&mut stream, 502, "SMB Connect Failed").await;
    };
    let Ok(mut tree) = client.connect_share(&share.share_name).await else {
        return write_error(&mut stream, 502, "SMB Share Failed").await;
    };
    let Ok(stat) = client.stat(&mut tree, &rel_path).await else {
        return write_error(&mut stream, 404, "File Not Found").await;
    };

    let total_len = stat.size;
    let content_type = guess_content_type(&rel_path);
    let (start, end, is_partial) = parse_range(range_header.as_deref(), total_len);
    let content_len = end.saturating_sub(start) + 1;

    let status_line = if is_partial {
        "HTTP/1.1 206 Partial Content"
    } else {
        "HTTP/1.1 200 OK"
    };

    let mut headers = format!(
        "{status_line}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\nContent-Length: {content_len}\r\nConnection: close\r\n"
    );
    if is_partial {
        headers.push_str(&format!("Content-Range: bytes {start}-{end}/{total_len}\r\n"));
    }
    headers.push_str("\r\n");
    stream.write_all(headers.as_bytes()).await?;

    if method.eq_ignore_ascii_case("HEAD") || total_len == 0 {
        return Ok(());
    }

    // Stream file in bounded chunks
    let mut offset = start;
    let mut remaining = content_len;
    while remaining > 0 {
        let to_read = remaining.min(CHUNK_SIZE as u64) as usize;
        match client.read_range(&mut tree, &rel_path, offset, to_read).await {
            Ok(bytes) if !bytes.is_empty() => {
                stream.write_all(&bytes).await?;
                offset += bytes.len() as u64;
                remaining = remaining.saturating_sub(bytes.len() as u64);
            }
            _ => break,
        }
    }

    Ok(())
}

fn parse_range(header: Option<&str>, total_len: u64) -> (u64, u64, bool) {
    if total_len == 0 {
        return (0, 0, false);
    }
    let last = total_len - 1;
    let Some(h) = header.and_then(|s| s.strip_prefix("bytes=")) else {
        return (0, last, false);
    };
    let Some((s_str, e_str)) = h.split_once('-') else {
        return (0, last, false);
    };
    let start = s_str.parse::<u64>().unwrap_or(0).min(last);
    let end = if e_str.is_empty() {
        last
    } else {
        e_str.parse::<u64>().unwrap_or(last).min(last)
    };
    (start, end.max(start), true)
}

fn guess_content_type(path: &str) -> &'static str {
    match path.to_ascii_lowercase().rsplit('.').next() {
        Some("mkv") => "video/x-matroska",
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("avi") => "video/x-msvideo",
        Some("srt") => "application/x-subrip",
        Some("vtt") => "text/vtt",
        Some("ass" | "ssa") => "text/x-ssa",
        _ => "application/octet-stream",
    }
}

async fn write_error(stream: &mut TcpStream, code: u16, msg: &str) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {code} {msg}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
        msg.len()
    );
    stream.write_all(resp.as_bytes()).await
}
