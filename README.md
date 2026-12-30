# Rustflix

Lightweight **Android TV & Phone** media player with a **Rust core** (`rust-core`) and a **Kotlin Views + AndroidX Media3** UI (`android`), engineered for **32-bit (`armeabi-v7a`) devices with 1–2 GB RAM**.

## Architecture

- **Rust Core (`rust-core/`)**:
  - **Pure-Rust SMB2/3 Client** (`smb2` crate — zero C/FFI cross-compilation).
  - **Local Loopback HTTP Proxy (`127.0.0.1`)**: Serves SMB video files with HTTP `Range` seeking in small 128 KB chunks + sidecar external subtitles (`.srt`, `.ass`, `.vtt`).
  - **Nova-Inspired Filename Parser & TMDB Scraper**: Cleans release tags/codecs, detects Movies vs. TV episodes (`SxxExx`), caches `w342` posters & `w780` backdrops in SQLite, and tracks **Unidentified** files for manual rematching.
  - **SQLite Storage (`rusqlite` bundled)**: Stores TMDB API key, SMB shares, scraped metadata, manual matches, and playback resume positions.
  - **UPnP-Ready**: `MediaSource` trait in `src/source.rs` is ready for v2 UPnP/DLNA support.
- **Android UI (`android/`, package `com.rustflix.player`)**:
  - Lightweight `RecyclerView` + D-pad focus + Coil (16 MB capped RGB_565 cache) for smooth 1 GB RAM performance.
  - **AndroidX Media3 (ExoPlayer)** on `SurfaceView` with hardware decoding, embedded + external subtitles, and cross-session resume playback.

## Building Release APKs on GitHub Actions

Push this repository to GitHub. The included workflow (`.github/workflows/release.yml`) automatically:
1. Compiles `rust-core` for `armv7-linux-androideabi` via `cargo-ndk`.
2. Generates Kotlin UniFFI bindings into `android/app/src/main/java/uniffi/`.
3. Builds an R8-minified, `armeabi-v7a`-only release APK.

### Optional: Signed Release APKs
Add these repository secrets under **Settings → Secrets and variables → Actions**:
- `KEYSTORE_BASE64`: Base64-encoded `.jks` keystore (`base64 -w 0 my-upload-key.jks`)
- `STORE_PASSWORD`: Keystore password
- `KEY_PASSWORD`: Key password
- `KEY_ALIAS`: Key alias (e.g., `upload`)

Trigger a GitHub Release by pushing a version tag:
```bash
git tag v0.1.0
git push origin v0.1.0
```

## First-Run Setup on Android TV / Phone

1. Open **Rustflix → Settings** and enter your **TMDB API key** (v3 API key).
2. Open **Sources** to add a local folder or an **SMB Share** (`host`, `share`, optional `username`/`password`).
3. Tap **Rescan** to index files and scrape TMDB metadata.
4. Any unmatched files appear in **Unidentified** — open one and select **Fix Match** to search TMDB manually.
