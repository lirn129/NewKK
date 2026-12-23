//! Backend smoke test: drives the shared park-ffi core without a GUI.
//!
//! Usage: cargo run --example smoke -- [site keys...]

use newkk_lib::{init_state_with_dirs, MediaServer};
use park_ffi::{BrowseMethod, ChapterKey, Request};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    time::Instant,
};

fn now() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    format!("{}.{:03}s", d.as_secs(), d.subsec_millis())
}

fn main() {
    park_domain::install_crash_diagnostics();
    std::panic::set_hook(Box::new(|info| { eprintln!("PANIC: {info}"); eprintln!("{}", std::backtrace::Backtrace::force_capture()); }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let keys: Vec<String> = if args.is_empty() {
        ["wnacg", "ehentai", "nhentai", "jm", "hanime1", "jable", "av123", "feed51cg", "asmrhoney", "asmrmoon"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    } else {
        args.clone()
    };
    let root = PathBuf::from(
        std::env::var("PARK_SMOKE_DATA").unwrap_or_else(|_| "/tmp/opencode/park-smoke".into()),
    );
    let _ = std::fs::remove_dir_all(&root);
    let support = root.join("data");
    let cache = root.join("cache");
    let config = root.join("config");
    let media = tauri::async_runtime::block_on(MediaServer::start()).expect("media server");
    println!("[{}] init state at {}", now(), root.display());
    let started = Instant::now();
    let state = init_state_with_dirs(support, cache, config, Some(media.clone())).expect("init");
    println!("[{}] state ready in {:?} (media port {})", now(), started.elapsed(), media.port());

    let sources_raw = state.service.discovery_sources(Request::new()).expect("discovery");
    let sources: Value = serde_json::from_str(&sources_raw).unwrap();
    let list = sources.as_array().unwrap();
    println!(
        "sites total={} enabled={} with feed={} searchable={}",
        list.len(),
        list.iter().filter(|s| s["enabled"] != false).count(),
        list.iter().filter(|s| s["feed"] == true).count(),
        list.iter().filter(|s| s["search"] == true).count()
    );
    let site = |key: &str| -> Option<Value> {
        list.iter().find(|s| s["key"] == key).cloned()
    };

    let mut first_comic: Option<(String, Value)> = None;
    let mut first_video: Option<(String, Value)> = None;
    let mut first_article: Option<(String, Value)> = None;
    let mut first_novel: Option<(String, Value)> = None;

    for key in &keys {
        let Some(info) = site(key) else {
            println!("[{key}] not installed");
            continue;
        };
        println!(
            "\n=== {key} | {} | {} / {} | feed={} search={} detail={} video={} ===",
            info["name"], info["type"], info["category"], info["feed"], info["search"], info["detail"], info["nativeVideo"]
        );
        let feed = info["entryFeed"]["key"].as_str().unwrap_or("latest").to_string();
        let mut ok_items: Option<Value> = None;
        if info["feed"] == true {
            let t = Instant::now();
            let args = json!([feed, {"page": 1, "cursor": null, "options": {}, "common": {}}]);
            match state.service.browse(key.clone(), BrowseMethod::Feed, args.to_string(), Request::new()) {
                Ok(result) => {
                    if let Some(content) = result.content {
                        match serde_json::from_str::<Value>(&content) {
                            Ok(value) => {
                                let items = value["items"].as_array().cloned().unwrap_or_default();
                                println!(
                                    "[{}] feed '{}' -> {:?} items={} hasNext={} first={:?}",
                                    now(),
                                    feed,
                                    t.elapsed(),
                                    items.len(),
                                    value["hasNext"],
                                    items.first().and_then(|i| i["title"].as_str()).unwrap_or("-")
                                );
                                if items.is_empty() {
                                    // try another feed
                                    for alt in ["latest", "hot", "front", "ranking", "popular", "new"] {
                                        if alt == feed {
                                            continue;
                                        }
                                        let args = json!([alt, {"page": 1, "cursor": null, "options": {}, "common": {}}]);
                                        if let Ok(r) = state.service.browse(key.clone(), BrowseMethod::Feed, args.to_string(), Request::new()) {
                                            if let Some(c) = r.content {
                                                let v: Value = serde_json::from_str(&c).unwrap_or(Value::Null);
                                                let n = v["items"].as_array().map(|a| a.len()).unwrap_or(0);
                                                println!("    alt feed '{}' -> {} items", alt, n);
                                                if n > 0 {
                                                    ok_items = Some(v);
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    ok_items = Some(value);
                                }
                            }
                            Err(e) => println!("[{key}] feed parse error: {e}"),
                        }
                    } else {
                        let url = result.confirmation.map(|c| c.url()).unwrap_or_default();
                        println!("[{key}] feed needs confirmation: {url}");
                    }
                }
                Err(e) => println!("[{key}] feed error after {:?}: {e}", t.elapsed()),
            }
        }
        // search
        if info["search"] == true {
            let t = Instant::now();
            let args = json!([{"keyword": "汉化", "page": 1, "cursor": null, "filters": {}, "common": {}}]);
            match state.service.browse(key.clone(), BrowseMethod::Search, args.to_string(), Request::new()) {
                Ok(result) => {
                    let n = result
                        .content
                        .and_then(|c| serde_json::from_str::<Value>(&c).ok())
                        .and_then(|v| v["items"].as_array().map(|a| a.len()))
                        .unwrap_or(0);
                    println!("[{}] search '汉化' -> {:?} items={}", now(), t.elapsed(), n);
                }
                Err(e) => println!("[{key}] search error after {:?}: {e}", t.elapsed()),
            }
        }
        if let Some(page) = &ok_items {
            let item = page["items"][0].clone();
            let kind = info["type"].as_str().unwrap_or("");
            match kind {
                "comic" => {
                    if first_comic.is_none() {
                        first_comic = Some((key.clone(), item.clone()));
                    }
                }
                "video" | "voice" if info["nativeVideo"] == true => {
                    if first_video.is_none() {
                        first_video = Some((key.clone(), item.clone()));
                    }
                }
                "article" => {
                    if first_article.is_none() {
                        first_article = Some((key.clone(), item.clone()));
                    }
                }
                "novel" => {
                    if first_novel.is_none() {
                        first_novel = Some((key.clone(), item.clone()));
                    }
                }
                _ => {}
            }
            // cover image test (only first time per run for a few sites)
            if let Some(cover) = item["cover"].as_str().filter(|c| !c.is_empty()) {
                let t = Instant::now();
                match state.service.source_images(key.clone(), state.store.clone(), Request::new()) {
                    Ok(loader) => match loader.load(cover.to_string(), Request::new()) {
                        Ok(page) => match page.path() {
                            Ok(path) => match media.register_image(PathBuf::from(&path), Some(page)) {
                                Ok(url) => {
                                    let fetched = tauri::async_runtime::block_on(async {
                                        reqwest::get(&url).await.map(|r| (r.status().as_u16(), r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()))
                                    });
                                    println!("[{}] cover loaded in {:?} -> {:?} via {} (len {})", now(), t.elapsed(), fetched, path, std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0));
                                }
                                Err(e) => println!("[{key}] register image error: {e}"),
                            },
                            Err(e) => println!("[{key}] page.path error: {e}"),
                        },
                        Err(e) => println!("[{key}] cover load error after {:?}: {e:?}", t.elapsed()),
                    },
                    Err(e) => println!("[{key}] source_images error: {e}"),
                }
            }
        }
    }

    // Detail + chapter tests
    if let Some((key, item)) = &first_comic {
        let id = item["id"].as_str().unwrap_or("").to_string();
        println!("\n--- detail/chapter test: {key} / {id} ---");
        let t = Instant::now();
        match state.service.browse(key.clone(), BrowseMethod::Detail, json!([id]).to_string(), Request::new()) {
            Ok(r) => {
                if let Some(c) = r.content {
                    let d: Value = serde_json::from_str(&c).unwrap_or(Value::Null);
                    let chapters = d["chapters"].as_array().cloned().unwrap_or_default();
                    let tags = d["tags"].as_array().map(|a| a.len()).unwrap_or(0);
                    println!(
                        "[{}] detail in {:?}: title={:?} chapters={} tagsGroups={} singleChapterId={:?}",
                        now(), t.elapsed(), d["title"].as_str(), chapters.len(), tags, d["singleChapterId"]
                    );
                    let chapter_id = chapters
                        .first()
                        .and_then(|c| c["id"].as_str())
                        .or(d["singleChapterId"].as_str())
                        .unwrap_or("_")
                        .to_string();
                    let key_struct = ChapterKey { source: key.clone(), work_id: id.clone(), chapter_id: chapter_id.clone() };
                    let t = Instant::now();
                    match state.service.comic_chapter(state.store.clone(), key_struct.clone(), Request::new()) {
                        Ok(images) => {
                            println!("[{}] comic_chapter '{}' in {:?}: count={} aspects[0]={:?}", now(), chapter_id, t.elapsed(), images.count(), images.aspects().first());
                            if images.count() > 0 {
                                let t = Instant::now();
                                match images.image(0, false, false, Request::new()) {
                                    Ok(page) => match page.path() {
                                        Ok(path) => {
                                            match media.register_image(PathBuf::from(&path), None) {
                                                Ok(url) => {
                                                    let fetched = tauri::async_runtime::block_on(async {
                                                        reqwest::get(&url).await.map(|r| (r.status().as_u16(), r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()))
                                                    });
                                                    println!("[{}] first page in {:?}: {:?} path={} fetch={:?}", now(), t.elapsed(), std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0), path, fetched);
                                                }
                                                Err(e) => println!("[page] register error: {e}"),
                                            }
                                        }
                                        Err(e) => println!("[page] path error: {e}"),
                                    },
                                    Err(e) => println!("[page] image error after {:?}: {e}", t.elapsed()),
                                }
                            }
                            let _ = state.store.save_work_summary(key.clone(), d.to_string(), None);
                            let _ = state.store.turn_page(
                                park_ffi::PageTurn {
                                    key: key_struct.clone(),
                                    history_chapter_id: Some(chapter_id.clone()),
                                    chapter_title: chapters.first().and_then(|c| c["title"].as_str()).map(str::to_owned),
                                    page_index: 0,
                                    page_count: images.count().max(1) as i64,
                                    updated_ms: 1,
                                },
                                Request::new(),
                            );
                        }
                        Err(e) => println!("[{key}] comic_chapter error after {:?}: {e}", t.elapsed()),
                    }
                }
            }
            Err(e) => println!("[{key}] detail error after {:?}: {e}", t.elapsed()),
        }
    }

    if let Some((key, item)) = &first_video {
        let id = item["id"].as_str().unwrap_or("").to_string();
        println!("\n--- video test: {key} / {id} ---");
        let t = Instant::now();
        match state.service.browse(key.clone(), BrowseMethod::Detail, json!([id]).to_string(), Request::new()) {
            Ok(r) => {
                if let Some(c) = r.content {
                    let d: Value = serde_json::from_str(&c).unwrap_or(Value::Null);
                    let chapters = d["chapters"].as_array().cloned().unwrap_or_default();
                    let chapter_id = chapters.first().and_then(|c| c["id"].as_str()).or(d["singleChapterId"].as_str()).unwrap_or("_").to_string();
                    println!("[{}] video detail in {:?}: title={:?} chapters={}", now(), t.elapsed(), d["title"].as_str(), chapters.len());
                    let t = Instant::now();
                    match state.service.video_lines(key.clone(), id.clone(), chapter_id.clone(), Request::new()) {
                        Ok(lines) => {
                            let options = lines.options();
                            let web = lines.web_playback().map(|w| w.url());
                            println!("[{}] video_lines in {:?}: options={:?} web={:?}", now(), t.elapsed(), options.iter().map(|o| (o.label.clone(), o.preferred)).collect::<Vec<_>>(), web);
                            if !options.is_empty() {
                                let t = Instant::now();
                                match lines.play(0, Request::new()) {
                                    Ok(session) => {
                                        let local = session.local_url();
                                        println!("[{}] play(0) in {:?}: local_url={}", now(), t.elapsed(), local);
                                        match media.register_stream(session.clone(), &local) {
                                            Ok((sid, url)) => {
                                                let fetched = tauri::async_runtime::block_on(async {
                                                    match reqwest::Client::new()
                                                        .get(&url)
                                                        .header("range", "bytes=0-65535")
                                                        .send()
                                                        .await
                                                    {
                                                        Ok(r) => {
                                                            let status = r.status().as_u16();
                                                            let ct = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                                                            let cr = r.headers().get("content-range").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                                                            let bytes = r.bytes().await.map(|b| b.len()).unwrap_or(0);
                                                            (status, ct, cr, bytes)
                                                        }
                                                        Err(e) => (0, e.to_string(), String::new(), 0),
                                                    }
                                                });
                                                println!("[proxy] GET {} -> {:?}", url, fetched);
                                                media.remove_stream(&sid);
                                            }
                                            Err(e) => println!("[proxy] register error: {e}"),
                                        }
                                    }
                                    Err(e) => println!("[{key}] play error after {:?}: {e}", t.elapsed()),
                                }
                            }
                        }
                        Err(e) => println!("[{key}] video_lines error after {:?}: {e}", t.elapsed()),
                    }
                }
            }
            Err(e) => println!("[{key}] detail error after {:?}: {e}", t.elapsed()),
        }
    }

    if let Some((key, item)) = &first_novel {
        let id = item["id"].as_str().unwrap_or("").to_string();
        println!("\n--- novel test: {key} / {id} ---");
        match state.service.browse(key.clone(), BrowseMethod::Detail, json!([id]).to_string(), Request::new()) {
            Ok(r) => {
                if let Some(c) = r.content {
                    let d: Value = serde_json::from_str(&c).unwrap_or(Value::Null);
                    let chapter_id = d["chapters"].as_array().and_then(|a| a.first()).and_then(|c| c["id"].as_str()).or(d["singleChapterId"].as_str()).unwrap_or("_").to_string();
                    let key_struct = ChapterKey { source: key.clone(), work_id: id.clone(), chapter_id };
                    let t = Instant::now();
                    match state.service.novel_chapter(state.store.clone(), key_struct, "zh-Hans".into(), "none".into(), Request::new()) {
                        Ok(doc) => println!("[{}] novel in {:?}: title={:?} chars={}", now(), t.elapsed(), doc.title, doc.text.chars().count()),
                        Err(e) => println!("[{key}] novel error after {:?}: {e}", t.elapsed()),
                    }
                }
            }
            Err(e) => println!("[{key}] detail error: {e}"),
        }
    }

    // library after saving summary/progress
    match state.store.library_works() {
        Ok(works) => {
            println!("\nlibrary_works: {}", works.len());
            for w in works.iter().take(3) {
                println!("  - {}:{} favorite={} status={:?} history_ms={:?}", w.source, w.work_id, w.favorite, w.download_status, w.history_ms);
            }
        }
        Err(e) => println!("library_works error: {e}"),
    }
    // backup round-trip
    {
        struct NoBrowser;
        impl park_ffi::RecoveryBrowser for NoBrowser {
            fn set_cookie(&self, _: String, _: String, _: String) -> bool { false }
            fn flush(&self) -> bool { true }
        }
        let dir = root.join("backups");
        let _ = std::fs::create_dir_all(&dir);
        match state.store.create_backup(
            dir.to_string_lossy().into_owned(),
            "20261222_153000".into(),
            park_ffi::BackupScope::Manual,
            true,
            true,
            true,
            Some("smoke-pass-123".into()),
            Request::new(),
        ) {
            Ok(name) => {
                let path = dir.join(&name);
                println!("backup created: {} ({} bytes)", path.display(), std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0));
                let polyfills = include_str!("../../assets/runtime/park_polyfills.js").to_owned();
                let wrong = state.store.restore_backup(path.to_string_lossy().into_owned(), polyfills.clone(), Box::new(NoBrowser), Some("bad-pass".into()), Request::new());
                println!("restore with wrong password -> {:?}", wrong.err());
                let restored = state.store.restore_backup(path.to_string_lossy().into_owned(), polyfills, Box::new(NoBrowser), Some("smoke-pass-123".into()), Request::new());
                println!("restore with correct password -> ok={} missing_sources={:?}", restored.is_ok(), restored.map(|r| r.len()).ok());
            }
            Err(e) => println!("backup create error: {e}"),
        }
    }
    println!("[{}] smoke done in {:?}", now(), started.elapsed());
}
