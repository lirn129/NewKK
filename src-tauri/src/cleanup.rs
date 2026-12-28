//! Post-download cleanup for completed video chapters.
//!
//! HLS downloads keep their segment files (for resume) inside `<name>.part.hls`
//! even after the segments were remuxed into a finished `.mp4`. Once a chapter
//! has completed those segments are never needed again, so remove them together
//! with abandoned `.part` / `.part.json` transfer files. Local playlists that
//! genuinely reference their segment folders (multi-audio tracks or streams that
//! could not be remuxed because of incompatible discontinuities) are preserved.

use crate::AppState;
use park_ffi::ChapterKey;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

const MAX_PLAYLIST_READ: u64 = 4 * 1024 * 1024;

/// Clean leftovers of every completed chapter of a video work.
/// Safe to call repeatedly; errors are ignored so cleanup never blocks downloads.
pub fn cleanup_work(state: &AppState, source: &str, work: &str) {
    let Ok(info) = state.store.download_row_info(source.to_owned(), work.to_owned()) else {
        return;
    };
    for chapter in info.completed {
        let key = ChapterKey {
            source: source.to_owned(),
            work_id: work.to_owned(),
            chapter_id: chapter,
        };
        let Ok(dir) = state.store.video_staging_dir(key) else {
            continue;
        };
        let is_episode = dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("episode_"));
        let work_dir = if is_episode {
            dir.parent().map(Path::to_path_buf).unwrap_or_else(|| dir.clone())
        } else {
            dir.clone()
        };
        let base = work_dir.parent().and_then(Path::parent).map(Path::to_path_buf);
        cleanup_chapter_dir(&dir);
        if let Some(base) = base {
            let start = if is_episode { dir.as_path() } else { work_dir.as_path() };
            prune_empty_above(start, &base);
        }
    }
}

fn prune_empty_above(start: &Path, stop: &Path) {
    if !start.starts_with(stop) {
        return;
    }
    let mut current = start.to_path_buf();
    while current != stop && current.starts_with(stop) {
        if fs::remove_dir(&current).is_err() {
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent.to_path_buf();
    }
}

/// Scan all known video tasks (including paused/failed ones) and clean the
/// leftovers of chapters that already completed. Called once at startup.
pub fn cleanup_all_videos(state: &AppState) {
    // Migrate previously completed videos from nested hash folders into the
    // flat download root before cleaning their former staging directories.
    let _ = state.store.migrate_flat_videos();
    let Ok(works) = state.store.library_works() else {
        return;
    };
    for work in works {
        if work.media != "video" || work.invalid_download {
            continue;
        }
        cleanup_work(state, &work.source, &work.work_id);
    }
    prune_empty_hash_dirs(&state.download_directory());
}

fn is_hash_name(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn prune_empty_hash_dirs(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !is_hash_name(&name) {
            continue;
        }
        let source_dir = entry.path();
        if let Ok(children) = fs::read_dir(&source_dir) {
            for child in children.flatten() {
                if child
                    .file_name()
                    .to_str()
                    .is_some_and(is_hash_name)
                    && child.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
                {
                    let _ = fs::remove_dir(child.path());
                }
            }
        }
        let _ = fs::remove_dir(source_dir);
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PLAYLIST_READ {
        return None;
    }
    fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Remove duplicate transfer artifacts from a single chapter directory.
fn cleanup_chapter_dir(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    struct Entry {
        name: String,
        path: PathBuf,
        is_dir: bool,
        is_file: bool,
    }
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        // Never follow symlinks; only plain files and directories inside the chapter folder.
        items.push(Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
            is_dir: file_type.is_dir(),
            is_file: file_type.is_file(),
        });
    }
    // Final local HLS playlists (not `.part` files) decide whether segment/track folders are still needed.
    let mut playlists: HashMap<String, String> = HashMap::new();
    for item in &items {
        if item.is_file && item.name.ends_with(".m3u8") && !item.name.ends_with(".part") {
            if let Some(text) = read_small(&item.path) {
                playlists.insert(item.name.clone(), text);
            }
        }
    }
    let referenced_by_any_playlist = |folder: &str| -> bool {
        let needle = format!("{folder}/");
        playlists.values().any(|text| text.contains(&needle))
    };
    for item in items {
        if item.is_dir {
            if let Some(base) = item.name.strip_suffix(".part.hls") {
                if base.to_ascii_lowercase().ends_with(".m3u8") {
                    // Local HLS fallback: keep segments only while an existing playlist references them.
                    let playlist_name = base.to_owned();
                    let still_used = playlists
                        .get(&playlist_name)
                        .is_some_and(|text| text.contains(&format!("{}/", item.name)));
                    if !still_used {
                        let _ = fs::remove_dir_all(&item.path);
                    }
                } else {
                    // Remuxed (or abandoned) segment folder for an MP4 output: always redundant now.
                    let _ = fs::remove_dir_all(&item.path);
                }
            } else if item.name.ends_with(".part.tracks") && !referenced_by_any_playlist(&item.name) {
                // Separate audio/video track folder no longer referenced by any local playlist.
                let _ = fs::remove_dir_all(&item.path);
            }
        } else if item.is_file && (item.name.ends_with(".part") || item.name.ends_with(".part.json")) {
            let _ = fs::remove_file(&item.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "park-cleanup-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn removes_remuxed_ts_pieces_and_resume_journals() {
        let dir = temp_dir("mp4");
        fs::write(dir.join("video_1080p.mp4"), b"mp4").unwrap();
        fs::create_dir(dir.join("video_1080p.mp4.part.hls")).unwrap();
        fs::write(dir.join("video_1080p.mp4.part.hls/0.ts"), b"ts").unwrap();
        fs::write(dir.join("video_1080p.mp4.part"), b"partial").unwrap();
        fs::write(dir.join("video_1080p.mp4.part.json"), b"{}").unwrap();
        cleanup_chapter_dir(&dir);
        assert!(dir.join("video_1080p.mp4").exists());
        assert!(!dir.join("video_1080p.mp4.part.hls").exists());
        assert!(!dir.join("video_1080p.mp4.part").exists());
        assert!(!dir.join("video_1080p.mp4.part.json").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_playlist_backed_segments_and_tracks() {
        let dir = temp_dir("m3u8");
        // Local fallback playlist that references its TS folder.
        fs::write(
            dir.join("video_720p.m3u8"),
            "#EXTM3U\n#EXTINF:1,\nvideo_720p.m3u8.part.hls/0.ts\n#EXT-X-ENDLIST\n",
        )
        .unwrap();
        fs::create_dir(dir.join("video_720p.m3u8.part.hls")).unwrap();
        fs::write(dir.join("video_720p.m3u8.part.hls/0.ts"), b"ts").unwrap();
        // Separate audio master playlist referencing its tracks folder.
        fs::write(
            dir.join("video_480p.m3u8"),
            "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,URI=\"video_480p.m3u8.part.tracks/audio.m3u8\"\n",
        )
        .unwrap();
        fs::create_dir(dir.join("video_480p.m3u8.part.tracks")).unwrap();
        fs::write(dir.join("video_480p.m3u8.part.tracks/audio.m3u8"), b"#EXTM3U").unwrap();
        // Unreferenced stale folders and a finished MP4 folder should be removed.
        fs::create_dir(dir.join("video_1080p.mp4.part.hls")).unwrap();
        fs::write(dir.join("video_1080p.mp4.part.hls/0.ts"), b"ts").unwrap();
        fs::create_dir(dir.join("video_360p.m3u8.part.hls")).unwrap();
        fs::create_dir(dir.join("video_360p.m3u8.part.tracks")).unwrap();
        cleanup_chapter_dir(&dir);
        assert!(dir.join("video_720p.m3u8.part.hls/0.ts").exists());
        assert!(dir.join("video_480p.m3u8.part.tracks/audio.m3u8").exists());
        assert!(!dir.join("video_1080p.mp4.part.hls").exists());
        assert!(!dir.join("video_360p.m3u8.part.hls").exists());
        assert!(!dir.join("video_360p.m3u8.part.tracks").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
