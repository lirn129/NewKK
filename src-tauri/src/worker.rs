//! Background download scheduler. Mirrors the desktop queue semantics: scans the
//! library for queued/active tasks and runs `SourceService::run_download` for each
//! one, respecting the configured concurrency limits.

use crate::AppState;
use park_ffi::Request;
use std::{
    sync::{
        atomic::Ordering,
        Arc,
    },
    thread,
    time::Duration,
};
use tauri::AppHandle;

pub fn start(_handle: AppHandle, state: Arc<AppState>) {
    thread::spawn(move || {
        // Clean leftover TS segments / journals of chapters that already finished
        // before this launch (including tasks completed by older versions).
        crate::cleanup::cleanup_all_videos(&state);
        loop {
            thread::sleep(Duration::from_millis(900));
            tick(&state);
        }
    });
}

fn tick(state: &Arc<AppState>) {
    if state.download_scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let settings = state.settings();
    let limit = |key: &str, default: u64| -> u32 {
        settings[key].as_u64().unwrap_or(default).clamp(1, 8) as u32
    };
    let sites = limit("downloadSiteConcurrency", 3);
    let works = limit("downloadTaskConcurrency", 1);
    let pages = limit("downloadConcurrency", 3);

    let candidates: Vec<(String, String)> = state
        .store
        .library_works()
        .map(|rows| {
            rows.into_iter()
                .filter(|work| {
                    matches!(work.download_status, Some(0 | 1))
                        && !work.invalid_download
                        && work.pending_deletion.is_none()
                })
                .map(|work| (work.source, work.work_id))
                .collect()
        })
        .unwrap_or_default();

    let active_count = state
        .running_downloads
        .lock()
        .map(|guard| guard.len())
        .unwrap_or(0);
    let mut slots_left = (sites as usize).saturating_sub(active_count).max(0);

    for (source, work) in candidates {
        if slots_left == 0 {
            break;
        }
        let key = (source.clone(), work.clone());
        {
            let Ok(mut running) = state.running_downloads.lock() else {
                break;
            };
            if running.contains_key(&key) {
                continue;
            }
            running.insert(key.clone(), Request::new());
        }
        slots_left -= 1;
        let request = state
            .running_downloads
            .lock()
            .ok()
            .and_then(|guard| guard.get(&key).cloned());
        let Some(request) = request else { continue };
        let state = state.clone();
        thread::spawn(move || {
            let _ = state.service.run_download(
                state.store.clone(),
                source.clone(),
                work.clone(),
                sites,
                works,
                pages,
                request,
            );
            // Once a chapter has produced its final MP4, the intermediate TS pieces
            // and resume journals are redundant; remove them right away.
            crate::cleanup::cleanup_work(&state, &source, &work);
            if let Ok(mut running) = state.running_downloads.lock() {
                running.remove(&key);
            }
        });
    }
    state.download_scanning.store(false, Ordering::SeqCst);
}
