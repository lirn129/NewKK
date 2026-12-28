//! Tauri command surface: JSON-friendly wrappers around the shared park-ffi core.

use crate::{
    storage_error, AppState, ChapterSession, NoopBrowser,
};
use base64::Engine;
use park_ffi::{
    BackupScope, BrowseMethod, ChapterKey, ComicFormat, ContentFilter, DownloadBook,
    HistoryPosition, MediaPosition, OfflineChapter, PageTurn, Request, SourceFailure,
    SourceImages, TavernOutput,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

impl ApiError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<SourceFailure> for ApiError {
    fn from(error: SourceFailure) -> Self {
        crate::api_error(error)
    }
}

pub(crate) fn se<T>(result: Result<T, park_ffi::StorageError>) -> Result<T, ApiError> {
    result.map_err(storage_error)
}

async fn blocking<T, F>(job: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ApiError> + Send + 'static,
{
    // The shared plugin runtime performs blocking QuickJS/network work. Use the
    // runtime's pooled blocking executor instead of spawning a fresh OS thread for
    // every single command (image loads and progress saves are very frequent).
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| ApiError::new("internal", "后台任务异常中断"))?
}

fn parse_method(name: &str) -> Result<BrowseMethod, ApiError> {
    Ok(match name {
        "feed" => BrowseMethod::Feed,
        "search" => BrowseMethod::Search,
        "detail" => BrowseMethod::Detail,
        "related" => BrowseMethod::Related,
        "comments" => BrowseMethod::Comments,
        "ranking" => BrowseMethod::Ranking,
        "rankingOptions" => BrowseMethod::RankingOptions,
        "metadataSearch" => BrowseMethod::MetadataSearch,
        "metadataDetail" => BrowseMethod::MetadataDetail,
        "metadataMagnets" => BrowseMethod::MetadataMagnets,
        "filterOptions" => BrowseMethod::FilterOptions,
        "searchSuggestions" => BrowseMethod::SearchSuggestions,
        "voiceDirectory" => BrowseMethod::VoiceDirectory,
        "resolveContentLink" => BrowseMethod::ResolveContentLink,
        "searchLink" => BrowseMethod::SearchLink,
        "thumbnails" => BrowseMethod::Thumbnails,
        "random" => BrowseMethod::Random,
        "resolveLink" => BrowseMethod::ResolveLink,
        "subscriptionTargets" => BrowseMethod::SubscriptionTargets,
        "subscriptionResolve" => BrowseMethod::SubscriptionResolve,
        "subscriptionNormalize" => BrowseMethod::SubscriptionNormalize,
        "subscriptionPosts" => BrowseMethod::SubscriptionPosts,
        "subscriptionMedia" => BrowseMethod::SubscriptionMedia,
        "subscriptionQuery" => BrowseMethod::SubscriptionQuery,
        "favoriteFolders" => BrowseMethod::FavoriteFolders,
        "favorites" => BrowseMethod::Favorites,
        _ => return Err(ApiError::new("unsupported", "未知的站点方法")),
    })
}

fn string_list(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    row.as_str()
                        .map(str::to_owned)
                        .or_else(|| row["name"].as_str().map(str::to_owned))
                        .or_else(|| row["title"].as_str().map(str::to_owned))
                        .or_else(|| row["label"].as_str().map(str::to_owned))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn work_blocked(filter: &ContentFilter, source: &str, item: &Value) -> bool {
    let id = item["id"].as_str().or_else(|| item["workId"].as_str()).unwrap_or("");
    if id.is_empty() {
        return false;
    }
    let title = item["title"].as_str().unwrap_or("");
    let mut tags = string_list(&item["tags"]);
    if let Some(groups) = item["tags"].as_array() {
        for group in groups {
            if let Some(inner) = group["tags"].as_array() {
                for tag in inner {
                    if let Some(name) = tag["name"].as_str() {
                        tags.push(match group["namespace"].as_str() {
                            Some(ns) if !ns.is_empty() => format!("{ns}:{name}"),
                            _ => name.to_owned(),
                        });
                    }
                }
            }
        }
    }
    let authors = string_list(&item["authors"]);
    filter
        .work_match(
            source.to_owned(),
            id.to_owned(),
            title.to_owned(),
            tags,
            authors,
        )
        .is_some()
}

fn filter_work_value(filter: &ContentFilter, source: &str, value: &mut Value) {
    if let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) {
        items.retain(|item| !work_blocked(filter, source, item));
    }
    if let Some(sections) = value.get_mut("sections").and_then(Value::as_array_mut) {
        for section in sections {
            if let Some(items) = section.get_mut("items").and_then(Value::as_array_mut) {
                items.retain(|item| !work_blocked(filter, source, item));
            }
        }
    }
    if let Some(items) = value.as_array_mut() {
        items.retain(|item| !work_blocked(filter, source, item));
    }
}

/// Precompiled per-site reference patterns. Building this index reads and
/// compiles link/id patterns once instead of on every palette keystroke.
pub struct RefSite {
    source: String,
    category: String,
    links: Vec<regex::Regex>,
    id_pattern: Option<regex::Regex>,
}

fn build_ref_index(sources: &str) -> Vec<RefSite> {
    let parsed: Value = serde_json::from_str(sources).unwrap_or(Value::Null);
    let mut sites = Vec::new();
    for site in parsed.as_array().into_iter().flatten() {
        if site["detail"] != true || site["enabled"] == false {
            continue;
        }
        let Some(source) = site["key"].as_str() else { continue };
        let links = site["linkPatterns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|pattern| !pattern.trim().is_empty())
            .filter_map(|pattern| regex::Regex::new(pattern).ok())
            .collect();
        let id_pattern = site["idPattern"]
            .as_str()
            .filter(|pattern| !pattern.trim().is_empty())
            .and_then(|pattern| regex::Regex::new(pattern).ok());
        sites.push(RefSite {
            source: source.to_owned(),
            category: site["category"].as_str().unwrap_or("").to_owned(),
            links,
            id_pattern,
        });
    }
    sites
}

fn ref_index(st: &AppState) -> Result<Arc<Vec<RefSite>>, ApiError> {
    if let Ok(guard) = st.ref_index.lock() {
        if let Some(index) = guard.as_ref() {
            return Ok(index.clone());
        }
    }
    let raw = st.discovery_sources()?;
    let index = Arc::new(build_ref_index(&raw));
    if let Ok(mut guard) = st.ref_index.lock() {
        *guard = Some(index.clone());
    }
    Ok(index)
}

/// Extract work references (links first, then IDs) without launching plugins.
fn work_identifier_re(re: &regex::Regex, text: &str) -> Option<String> {
    if text.is_empty() || text.len() > 32768 || !text.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let captures = re.captures(text)?;
    if captures.get(0)?.as_str() != text {
        return None;
    }
    let first = captures.get(usize::from(captures.len() > 1))?.as_str();
    if first.trim().is_empty() {
        return None;
    }
    match captures.get(2) {
        Some(second) if second.as_str().trim().is_empty() => None,
        Some(second) => Some(format!("{first}/{}", second.as_str())),
        None => Some(first.to_owned()),
    }
}

// ---------------------------------------------------------------------------
// Bootstrap & settings
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn bootstrap(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let sources = st.discovery_sources()?;
        let sources: Value = serde_json::from_str(&sources)
            .map_err(|_| ApiError::new("parse", "站点清单解析失败"))?;
        let settings = st.settings();
        let contract: Value =
            serde_json::from_str(&park_ffi::public_contract()).unwrap_or(Value::Null);
        Ok(json!({
            "version": "1.0.0",
            "coreVersion": "0.17.6",
            "supportDir": st.support.to_string_lossy(),
            "cacheDir": st.cache.to_string_lossy(),
            "backupDir": st.backups.to_string_lossy(),
            "mediaPort": st.media.port(),
            "settings": settings,
            "sources": sources,
            "languages": contract["languages"],
            "domains": contract["domains"],
        }))
    })
    .await
}

#[tauri::command]
pub async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    Ok(state.settings())
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, Arc<AppState>>,
    patch: Value,
) -> Result<Value, ApiError> {
    state
        .update_settings(&patch)
        .map_err(|e| ApiError::new("storage", e))
}

#[tauri::command]
pub async fn download_directory(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let dir = st.download_directory();
        if !dir.is_dir() {
            return Err(ApiError::new("storage", "下载目录不可用，请在设置中重新选择"));
        }
        let custom = st.settings()["downloadDirectory"]
            .as_str()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
        Ok(json!({
            "path": dir.to_string_lossy(),
            "custom": custom,
        }))
    })
    .await
}

#[tauri::command]
pub async fn refresh_sites(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        st.invalidate_source_caches();
        let sources = st.discovery_sources()?;
        serde_json::from_str(&sources).map_err(|_| ApiError::new("parse", "站点清单解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn site_manifest(
    state: State<'_, Arc<AppState>>,
    source: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st.service.source_manifest(source, Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "站点清单解析失败"))
    })
    .await
}

struct RequestRegistration {
    state: Arc<AppState>,
    id: String,
    request: Arc<Request>,
}

impl RequestRegistration {
    fn register(
        state: Arc<AppState>,
        request_id: Option<String>,
    ) -> (Arc<Request>, Option<Self>) {
        let request = Request::new();
        let registration = request_id.map(|id| {
            if let Ok(mut map) = state.requests.lock() {
                if let Some(previous) = map.insert(id.clone(), request.clone()) {
                    previous.cancel();
                }
            }
            Self {
                state: state.clone(),
                id,
                request: request.clone(),
            }
        });
        (request, registration)
    }
}

impl Drop for RequestRegistration {
    fn drop(&mut self) {
        if let Ok(mut map) = self.state.requests.lock() {
            if map
                .get(&self.id)
                .is_some_and(|current| Arc::ptr_eq(current, &self.request))
            {
                map.remove(&self.id);
            }
        }
    }
}

#[tauri::command]
pub async fn browse(
    state: State<'_, Arc<AppState>>,
    source: String,
    method: String,
    args: Value,
    request_id: Option<String>,
) -> Result<Box<RawValue>, ApiError> {
    let st = state.inner().clone();
    let (request, _registration) = RequestRegistration::register(st.clone(), request_id);
    blocking(move || {
        let parsed = parse_method(&method)?;
        let filter_after = matches!(
            method.as_str(),
            "feed" | "search" | "related" | "ranking" | "searchLink" | "favorites" | "subscriptionPosts" | "subscriptionMedia"
        );
        let result = st
            .service
            .browse(source.clone(), parsed, args.to_string(), request)?;
        if let Some(content) = result.content {
            if filter_after {
                let mut value: Value = serde_json::from_str(&content)
                    .map_err(|_| ApiError::new("parse", "站点返回了无法识别的数据"))?;
                if let Ok(filter) = st.filter.lock() {
                    filter_work_value(&filter, &source, &mut value);
                }
                let encoded = serde_json::to_string(&value)
                    .map_err(|_| ApiError::new("internal", "站点数据编码失败"))?;
                RawValue::from_string(encoded)
                    .map_err(|_| ApiError::new("parse", "站点返回了无法识别的数据"))
            } else {
                // Pass JSON straight through to the WebView without parsing and
                // re-serializing large detail/ranking payloads in two layers.
                RawValue::from_string(content)
                    .map_err(|_| ApiError::new("parse", "站点返回了无法识别的数据"))
            }
        } else if let Some(confirmation) = result.confirmation {
            Err(ApiError::new(
                "confirmation_required",
                format!("站点要求完成验证后继续：{}", confirmation.url()),
            ))
        } else {
            Err(ApiError::new("unavailable", "站点未返回数据"))
        }
    })
    .await
}

#[tauri::command]
pub async fn search_work_refs(
    state: State<'_, Arc<AppState>>,
    query: String,
    domain: Option<String>,
    links_only: Option<bool>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let text = query.trim().to_owned();
        if text.is_empty() || text.len() > 32768 {
            return Ok(json!([]));
        }
        let sites = ref_index(&st)?;
        let domain = domain.unwrap_or_default();
        let allow_id = links_only != Some(true) && text.bytes().any(|b| b.is_ascii_digit());
        let mut links = Vec::new();
        let mut ids = Vec::new();
        for site in sites.iter() {
            let mut found = Vec::new();
            for re in &site.links {
                for captures in re.captures_iter(&text).take(7) {
                    if let Some(id) = captures.get(usize::from(captures.len() > 1)) {
                        found.push((captures.get(0).unwrap().start(), id.as_str().to_owned()));
                    }
                }
            }
            found.sort_by_key(|(offset, _)| *offset);
            let mut seen = std::collections::HashSet::new();
            for (_, id) in found {
                if !id.trim().is_empty() && seen.insert(id.clone()) {
                    links.push((site.source.clone(), id));
                    if links.len() == 6 {
                        break;
                    }
                }
            }
            if allow_id
                && links.len() < 6
                && ids.len() < 6
                && (domain.is_empty() || site.category == domain)
            {
                if let Some(id) = site
                    .id_pattern
                    .as_ref()
                    .and_then(|re| work_identifier_re(re, &text))
                {
                    ids.push((site.source.clone(), id));
                }
            }
        }
        let chosen = if links.is_empty() { ids } else { links };
        Ok(Value::Array(
            chosen
                .into_iter()
                .map(|(source, id)| json!({"source": source, "id": id}))
                .collect(),
        ))
    })
    .await
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

fn get_loader(st: &AppState, source: &str) -> Result<Arc<SourceImages>, ApiError> {
    if let Ok(guard) = st.image_loaders.lock() {
        if let Some(loader) = guard.get(source) {
            return Ok(loader.clone());
        }
    }
    let loader = st
        .service
        .source_images(source.to_owned(), st.store.clone(), Request::new())?;
    if let Ok(mut guard) = st.image_loaders.lock() {
        guard.insert(source.to_owned(), loader.clone());
    }
    Ok(loader)
}

#[tauri::command]
pub async fn load_image(
    state: State<'_, Arc<AppState>>,
    source: String,
    url: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let loader = get_loader(&st, &source)?;
        let page = loader
            .load(url, Request::new())
            .map_err(|e| ApiError::new("image", format!("图片加载失败：{e:?}")))?;
        let path = se(page.path())?;
        let media_url = st
            .media
            .register_image(PathBuf::from(path), Some(page))
            .map_err(|e| ApiError::new("image", e))?;
        Ok(json!({ "url": media_url }))
    })
    .await
}

// ---------------------------------------------------------------------------
// Comics & novels
// ---------------------------------------------------------------------------

fn chapter_key(source: &str, work: &str, chapter: &str) -> ChapterKey {
    ChapterKey {
        source: source.to_owned(),
        work_id: work.to_owned(),
        chapter_id: if chapter.is_empty() { "_".to_owned() } else { chapter.to_owned() },
    }
}

#[tauri::command]
pub async fn open_comic_chapter(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
    prefer_offline: Option<bool>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let key = chapter_key(&source, &work, &chapter);
        let prefer_offline = prefer_offline.unwrap_or(true);
        let mut offline = false;
        let cached = st
            .store
            .chapter_images(key.clone(), st.cache.to_string_lossy().into_owned());
        let images = match cached {
            Ok(images) => {
                offline = true;
                images
            }
            Err(_) => st
                .service
                .comic_chapter(st.store.clone(), key.clone(), Request::new())?,
        };
        let _ = prefer_offline;
        let token = st.next_id("ch");
        let count = images.count();
        let aspects = images.aspects();
        {
            let mut registry = st
                .chapters
                .lock()
                .map_err(|_| ApiError::new("internal", "章节状态不可用"))?;
            registry.sessions.insert(
                token.clone(),
                ChapterSession {
                    images,
                    pages: HashMap::new(),
                },
            );
            registry.order.push_back(token.clone());
            while registry.order.len() > 8 {
                if let Some(old) = registry.order.pop_front() {
                    registry.sessions.remove(&old);
                }
            }
        }
        Ok(json!({
            "token": token,
            "count": count,
            "aspects": aspects,
            "offline": offline,
            "source": source,
            "work": work,
            "chapter": chapter,
        }))
    })
    .await
}

#[tauri::command]
pub async fn comic_page(
    state: State<'_, Arc<AppState>>,
    token: String,
    index: i32,
    crop: Option<bool>,
    preload: Option<bool>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let images = {
            let registry = st
                .chapters
                .lock()
                .map_err(|_| ApiError::new("internal", "章节状态不可用"))?;
            let session = registry
                .sessions
                .get(&token)
                .ok_or_else(|| ApiError::new("cancelled", "阅读会话已关闭，请重新打开"))?;
            if let Some(page) = session.pages.get(&index) {
                let path = se(page.path())?;
                drop(registry);
                let url = st
                    .media
                    .register_image(PathBuf::from(path), None)
                    .map_err(|e| ApiError::new("image", e))?;
                return Ok(json!({ "url": url }));
            }
            session.images.clone()
        };
        let page = se(images.image(
            index,
            crop.unwrap_or(false),
            preload.unwrap_or(false),
            Request::new(),
        ))?;
        let path = se(page.path())?;
        if let Ok(mut registry) = st.chapters.lock() {
            if let Some(session) = registry.sessions.get_mut(&token) {
                session.pages.insert(index, page.clone());
            }
        }
        let url = st
            .media
            .register_image(PathBuf::from(path), None)
            .map_err(|e| ApiError::new("image", e))?;
        Ok(json!({ "url": url }))
    })
    .await
}

#[tauri::command]
pub async fn close_comic_chapter(
    state: State<'_, Arc<AppState>>,
    token: String,
) -> Result<(), ApiError> {
    if let Ok(mut registry) = state.chapters.lock() {
        registry.sessions.remove(&token);
        registry.order.retain(|item| item != &token);
    }
    Ok(())
}

#[tauri::command]
pub async fn novel_chapter(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
    prefer_offline: Option<bool>,
    locale: Option<String>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let key = chapter_key(&source, &work, &chapter);
        let locale = locale.unwrap_or_else(|| "zh-Hans".into());
        let offline = if prefer_offline.unwrap_or(true) {
            se(st.store.offline_novel(key.clone(), locale.clone(), "none".into())).ok()
        } else {
            None
        };
        let (document, is_offline) = match offline {
            Some(document) => (document, true),
            None => (
                st.service
                    .novel_chapter(st.store.clone(), key, locale, "none".into(), Request::new())?,
                false,
            ),
        };
        let paragraphs: Vec<&str> = document
            .text
            .split("\n\n")
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .collect();
        Ok(json!({
            "title": document.title,
            "text": document.text,
            "paragraphs": paragraphs,
            "offline": is_offline,
        }))
    })
    .await
}

// ---------------------------------------------------------------------------
// Video playback
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn video_lines(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let lines = st
            .service
            .video_lines(source, work, chapter, Request::new())?;
        let options: Vec<Value> = lines
            .options()
            .iter()
            .map(|line| json!({"label": line.label, "preferred": line.preferred}))
            .collect();
        let web = lines.web_playback().map(|playback| playback.url());
        let id = st.next_id("vl");
        if let Ok(mut guard) = st.lines.lock() {
            guard.insert(id.clone(), lines);
            if guard.len() > 6 {
                let keys: Vec<String> = guard.keys().cloned().collect();
                for key in keys.into_iter().take(guard.len().saturating_sub(6)) {
                    guard.remove(&key);
                }
            }
        }
        Ok(json!({ "id": id, "options": options, "web": web }))
    })
    .await
}

fn session_payload(st: &AppState, session: Arc<park_ffi::PlaybackSession>, offline: bool) -> Result<Value, ApiError> {
    let local_url = session.local_url();
    let (sid, url) = st
        .media
        .register_stream(session, &local_url)
        .map_err(|e| ApiError::new("video", e))?;
    Ok(json!({ "sid": sid, "url": url, "offline": offline }))
}

#[tauri::command]
pub async fn play_video(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
    lines_id: Option<String>,
    index: Option<u32>,
    prefer_offline: Option<bool>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let key = chapter_key(&source, &work, &chapter);
        if prefer_offline.unwrap_or(true) {
            if let Ok(session) = st.store.offline_video(key.clone(), Request::new()) {
                return session_payload(&st, session, true);
            }
        }
        let lines_id = lines_id.ok_or_else(|| ApiError::new("video", "缺少播放线路，请重新获取"))?;
        let lines = st
            .lines
            .lock()
            .ok()
            .and_then(|guard| guard.get(&lines_id).cloned())
            .ok_or_else(|| ApiError::new("video", "播放线路已过期，请重试"))?;
        let session = lines.play(index.unwrap_or(0) as i32, Request::new())?;
        session.check_stream()?;
        session_payload(&st, session, false)
    })
    .await
}

#[tauri::command]
pub async fn stop_video(state: State<'_, Arc<AppState>>, sid: String) -> Result<(), ApiError> {
    state.media.remove_stream(&sid);
    Ok(())
}

// ---------------------------------------------------------------------------
// Library, favorites, history, progress
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn save_work_summary(
    state: State<'_, Arc<AppState>>,
    source: String,
    summary: Value,
) -> Result<bool, ApiError> {
    se(state.store.save_work_summary(source, summary.to_string(), None))
}

#[tauri::command]
pub async fn toggle_favorite(
    state: State<'_, Arc<AppState>>,
    source: String,
    summary: Value,
    favorite: bool,
    categories: Option<Vec<i64>>,
) -> Result<Value, ApiError> {
    let change = se(state.store.change_favorite_with_undo(
        source,
        summary.to_string(),
        favorite,
        categories,
    ))?;
    Ok(json!({
        "favorite": change.favorite,
        "wasFavorite": change.was_favorite,
        "source": change.source,
        "work": change.work,
    }))
}

#[tauri::command]
pub async fn undo_favorite(
    state: State<'_, Arc<AppState>>,
    undo: Value,
) -> Result<bool, ApiError> {
    let parse_i64_list = |value: &Value| -> Vec<i64> {
        value
            .as_array()
            .map(|rows| rows.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default()
    };
    let change = park_ffi::FavoriteUndo {
        source: undo["source"].as_str().unwrap_or_default().to_owned(),
        work: undo["work"].as_str().unwrap_or_default().to_owned(),
        was_favorite: undo["wasFavorite"].as_bool().unwrap_or(false),
        previous_time: undo["previousTime"].as_i64(),
        previous_categories: parse_i64_list(&undo["previousCategories"]),
        favorite: undo["favorite"].as_bool().unwrap_or(false),
        time: undo["time"].as_i64(),
        categories: parse_i64_list(&undo["categories"]),
    };
    se(state.store.undo_favorite(change))
}

#[tauri::command]
pub async fn is_favorite(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
) -> Result<bool, ApiError> {
    se(state.store.is_favorite(source, work))
}

#[tauri::command]
pub async fn save_comic_progress(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
    chapter_title: Option<String>,
    page_index: i64,
    page_count: i64,
    history_chapter_id: Option<String>,
) -> Result<(), ApiError> {
    if page_count <= 0 {
        return Ok(());
    }
    let page_index = page_index.clamp(0, page_count - 1);
    let turn = PageTurn {
        key: chapter_key(&source, &work, &chapter),
        history_chapter_id: Some(history_chapter_id.unwrap_or_else(|| chapter.clone())),
        chapter_title: Some(chapter_title.unwrap_or_default()),
        page_index,
        page_count,
        updated_ms: state.now_ms(),
    };
    se(state.store.turn_page(turn, Request::new()))?;
    Ok(())
}

#[tauri::command]
pub async fn save_video_progress(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
    chapter_title: String,
    seconds: i64,
    duration: Option<i64>,
) -> Result<(), ApiError> {
    let position = MediaPosition {
        key: chapter_key(&source, &work, &chapter),
        chapter_title,
        seconds: seconds.max(0),
        duration_seconds: duration.filter(|d| *d > 0),
        updated_ms: state.now_ms(),
    };
    se(state.store.save_position(position, Request::new()))?;
    Ok(())
}

#[tauri::command]
pub async fn detail_resume(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
) -> Result<Value, ApiError> {
    let resume = se(state.store.detail_resume(source, work))?;
    Ok(match resume {
        Some(resume) => json!({
            "chapterId": resume.chapter_id,
            "chapterTitle": resume.chapter_title,
            "page": resume.page,
            "pageCount": resume.page_count,
            "position": resume.position,
        }),
        None => Value::Null,
    })
}

#[tauri::command]
pub async fn chapter_progress(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapter: String,
) -> Result<Value, ApiError> {
    let key = chapter_key(&source, &work, &chapter);
    let progress = se(state.store.read(key))?;
    Ok(match progress {
        Some(p) => json!({
            "pageIndex": p.page_index,
            "pageCount": p.page_count,
            "position": p.position_seconds,
            "duration": p.duration_seconds,
            "read": p.read,
        }),
        None => Value::Null,
    })
}

#[tauri::command]
pub async fn read_chapter_ids(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
) -> Result<Vec<String>, ApiError> {
    se(state.store.read_chapter_ids(source, work))
}

#[tauri::command]
pub async fn mark_chapters_read(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    chapters: Vec<OfflineChapter>,
    read: bool,
) -> Result<(), ApiError> {
    se(state.store.mark_chapters_read(source, work, chapters, read))
}

#[tauri::command]
pub async fn library_list(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let works = se(st.store.library_works())?;
        let history = se(st.store.work_card_history())?;
        let mut summaries = se(st.store.stored_work_summaries())?;
        let mut history_map: HashMap<(String, String), (f32, HistoryPosition)> = HashMap::new();
        for row in history {
            history_map.insert(
                (row.history.source.clone(), row.history.work.clone()),
                (row.fraction, row.history),
            );
        }
        let mut result = Vec::with_capacity(works.len());
        for work in works {
            let summary: Value = summaries
                .remove(&(work.source.clone(), work.work_id.clone()))
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or(Value::Null);
            let hist = history_map.get(&(work.source.clone(), work.work_id.clone()));
            result.push(json!({
                "source": work.source,
                "id": work.work_id,
                "title": if work.title.is_empty() { summary["title"].as_str().unwrap_or("").to_owned() } else { work.title.clone() },
                "favorite": work.favorite,
                "downloaded": work.downloaded,
                "invalidDownload": work.invalid_download,
                "pendingDeletion": work.pending_deletion,
                "downloadStatus": work.download_status,
                "readerMode": work.reader_mode,
                "media": work.media,
                "categoryNames": work.category_names,
                "historyMs": work.history_ms,
                "historyChapter": work.history_chapter,
                "historyPage": work.history_page,
                "chapters": work.chapters.iter().map(|c| json!({"id": c.id, "title": c.title})).collect::<Vec<_>>(),
                "contentDomain": work.content_domain,
                "itemKind": work.item_kind,
                "fraction": hist.map(|h| h.0).unwrap_or(0.0),
                "historyTimeMs": hist.map(|h| h.1.time_ms),
                "historyPageCount": hist.map(|h| h.1.page_count),
                "historyPosition": hist.and_then(|h| h.1.position),
                "summary": summary,
            }));
        }
        Ok(Value::Array(result))
    })
    .await
}

#[tauri::command]
pub async fn continue_works(
    state: State<'_, Arc<AppState>>,
    limit: Option<u32>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let works = se(st.store.continue_works(limit.unwrap_or(12)))?;
        Ok(Value::Array(
            works
                .into_iter()
                .map(|work| {
                    json!({
                        "source": work.source,
                        "id": work.id,
                        "title": work.title,
                        "favorite": false,
                        "downloaded": false,
                        "invalidDownload": false,
                        "pendingDeletion": Value::Null,
                        "downloadStatus": Value::Null,
                        "readerMode": Value::Null,
                        "media": work.media,
                        "categoryNames": [],
                        "historyMs": work.history_ms,
                        "historyChapter": work.history_chapter,
                        "historyPage": work.history_page,
                        "chapters": [],
                        "contentDomain": Value::Null,
                        "itemKind": work.item_kind,
                        "fraction": work.fraction,
                        "historyTimeMs": work.history_ms,
                        "historyPageCount": work.history_page_count,
                        "historyPosition": Value::Null,
                        "summary": work.summary.and_then(|raw| serde_json::from_str::<Value>(&raw).ok()),
                    })
                })
                .collect(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn favorite_keys(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let keys = se(state.store.favorite_keys())?;
    Ok(Value::Array(
        keys.into_iter()
            .map(|(source, id)| json!([source, id]))
            .collect(),
    ))
}

#[tauri::command]
pub async fn library_categories(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let items = se(state.store.library_categories(None, None))?;
    Ok(Value::Array(
        items
            .into_iter()
            .map(|c| json!({"id": c.id, "name": c.name, "count": c.count, "selected": c.selected}))
            .collect(),
    ))
}

#[tauri::command]
pub async fn name_category(
    state: State<'_, Arc<AppState>>,
    id: Option<i64>,
    name: String,
) -> Result<(), ApiError> {
    se(state.store.name_category(id, name))
}

#[tauri::command]
pub async fn remove_category(state: State<'_, Arc<AppState>>, id: i64) -> Result<(), ApiError> {
    se(state.store.remove_category(id))
}

#[tauri::command]
pub async fn reorder_categories(
    state: State<'_, Arc<AppState>>,
    ordered: Vec<i64>,
) -> Result<(), ApiError> {
    se(state.store.reorder_categories(ordered))
}

#[tauri::command]
pub async fn edit_favorite_categories(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    added: Vec<i64>,
    removed: Vec<i64>,
) -> Result<(), ApiError> {
    se(state.store.edit_favorite_categories(source, work, added, removed))
}

#[derive(Deserialize)]
pub struct HistoryRef {
    pub source: String,
    pub work: String,
}

#[tauri::command]
pub async fn remove_history(
    state: State<'_, Arc<AppState>>,
    entries: Vec<HistoryRef>,
) -> Result<(), ApiError> {
    let all = se(state.store.history_positions())?;
    let wanted: std::collections::HashSet<(String, String)> = entries
        .into_iter()
        .map(|e| (e.source, e.work))
        .collect();
    let selected: Vec<HistoryPosition> = all
        .into_iter()
        .filter(|h| wanted.contains(&(h.source.clone(), h.work.clone())))
        .collect();
    se(state.store.remove_history_positions(selected))
}

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadAdd {
    pub source: String,
    pub work: String,
    pub title: String,
    pub media: String,
    #[serde(default)]
    pub domain: String,
    pub cover: Option<String>,
    pub single_chapter_id: Option<String>,
    pub chapters: Vec<OfflineChapter>,
    pub video_line_index: Option<u32>,
}

#[tauri::command]
pub async fn download_add(
    state: State<'_, Arc<AppState>>,
    payload: DownloadAdd,
) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        if payload.chapters.is_empty() {
            return Err(ApiError::new("invalid", "没有可下载的章节"));
        }
        let directory = st.download_directory().to_string_lossy().into_owned();
        let book = DownloadBook {
            source: payload.source.clone(),
            work: payload.work.clone(),
            title: payload.title.clone(),
            media: payload.media.clone(),
            domain: if payload.domain.is_empty() { "其他".into() } else { payload.domain.clone() },
            cover: payload.cover.clone(),
            single_chapter_id: payload.single_chapter_id.clone(),
        };
        match payload.media.as_str() {
            "video" => {
                let chapter = payload.chapters[0].id.clone();
                let lines = st.service.video_lines(
                    payload.source.clone(),
                    payload.work.clone(),
                    chapter,
                    Request::new(),
                )?;
                let mut index = payload.video_line_index.unwrap_or(0);
                if payload.video_line_index.is_none() {
                    let options = lines.options();
                    index = options
                        .iter()
                        .position(|line| line.preferred)
                        .unwrap_or(0) as u32;
                }
                se(st.store.enqueue_download(
                    book,
                    payload.chapters,
                    directory,
                    Some(lines),
                    Some(index),
                ))?;
            }
            "comic" | "novel" | "bundle" => {
                se(st.store.enqueue_download(
                    book,
                    payload.chapters,
                    directory,
                    None,
                    None,
                ))?;
            }
            _ => return Err(ApiError::new("invalid", "该内容类型暂不支持下载")),
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn download_control(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    resume: bool,
) -> Result<(), ApiError> {
    se(state.store.set_download_queued(source, work, resume))
}

#[tauri::command]
pub async fn download_delete(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
) -> Result<bool, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let key = (source.clone(), work.clone());
        // Stop an in-flight download first (or reserve the slot so the scheduler
        // cannot pick the task up while it is being deleted).
        let mut active: Option<Arc<Request>> = None;
        {
            let mut running = st
                .running_downloads
                .lock()
                .map_err(|_| ApiError::new("internal", "下载队列状态不可用"))?;
            if let Some(existing) = running.get(&key) {
                existing.cancel();
                active = Some(existing.clone());
            } else {
                let marker = Request::new();
                marker.cancel();
                running.insert(key.clone(), marker);
            }
        }
        if active.is_some() {
            for _ in 0..60 {
                let still_running = st
                    .running_downloads
                    .lock()
                    .map(|guard| guard.contains_key(&key))
                    .unwrap_or(false);
                if !still_running {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        let result = match st.store.delete_download(source.clone(), work.clone(), Vec::new()) {
            Ok(deleted) => Ok(deleted),
            Err(first) => {
                // Corrupt task records can fail strict deletion; removing the invalid
                // task row still lets the user clear it from the download list.
                if st.store.remove_invalid_download(source.clone(), work.clone()).is_ok() {
                    Ok(true)
                } else {
                    Err(crate::storage_error(first))
                }
            }
        };
        if active.is_none() {
            if let Ok(mut running) = st.running_downloads.lock() {
                running.remove(&key);
            }
        }
        result
    })
    .await
}

#[tauri::command]
pub async fn download_info(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
) -> Result<Value, ApiError> {
    let info = match state.store.download_row_info(source, work) {
        Ok(info) => info,
        Err(_) => return Ok(Value::Null),
    };
    Ok(json!({
        "transferActive": info.transfer_active,
        "status": info.status,
        "chapters": info.chapters.iter().map(|c| json!({"id": c.id, "title": c.title})).collect::<Vec<_>>(),
        "completed": info.completed,
        "done": info.done,
        "total": info.total,
        "bytes": info.bytes,
        "error": info.error,
        "videoQuality": info.video_quality,
    }))
}

// ---------------------------------------------------------------------------
// Site & plugin configuration
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn set_plugin_enabled(
    state: State<'_, Arc<AppState>>,
    key: String,
    enabled: bool,
) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        st.service.set_plugin_enabled(key, enabled, Request::new())?;
        st.invalidate_source_caches();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn move_plugin(
    state: State<'_, Arc<AppState>>,
    key: String,
    anchor: String,
    after: bool,
) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        st.service.move_plugin(key, anchor, after, Request::new())?;
        st.invalidate_source_caches();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn source_options(
    state: State<'_, Arc<AppState>>,
    source: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st.service.source_options(source, Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "站点选项解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn set_source_option(
    state: State<'_, Arc<AppState>>,
    source: String,
    name: String,
    value: Value,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st
            .service
            .set_source_option(source, name, value.to_string(), Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "站点选项解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn plugin_options(
    state: State<'_, Arc<AppState>>,
    source: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st.service.plugin_options(source, Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "插件选项解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn set_plugin_option(
    state: State<'_, Arc<AppState>>,
    source: String,
    name: String,
    value: Value,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st
            .service
            .set_plugin_option(source, name, value.to_string(), Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "插件选项解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn site_account(
    state: State<'_, Arc<AppState>>,
    source: String,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let account = st.service.site_account(source, Request::new())?;
        Ok(json!({
            "loggedIn": account.logged_in,
            "name": account.name,
            "configured": account.configured,
        }))
    })
    .await
}

#[tauri::command]
pub async fn sign_in(
    state: State<'_, Arc<AppState>>,
    source: String,
    values: HashMap<String, String>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let account = st.service.sign_in(source, values, Request::new())?;
        Ok(json!({
            "loggedIn": account.logged_in,
            "name": account.name,
            "configured": account.configured,
        }))
    })
    .await
}

#[tauri::command]
pub async fn sign_out(state: State<'_, Arc<AppState>>, source: String) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || Ok(st.service.sign_out(source, Request::new())?)).await
}

#[tauri::command]
pub async fn clear_site_cookies(
    state: State<'_, Arc<AppState>>,
    key: String,
) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        Ok(st
            .service
            .clear_site_cookies(key, Box::new(NoopBrowser), Request::new())?)
    })
    .await
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn subscription_sites(
    state: State<'_, Arc<AppState>>,
    locale: Option<String>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let sites = st
            .service
            .subscription_sites(locale.unwrap_or_else(|| "zh-Hans".into()), Request::new())?;
        Ok(Value::Array(
            sites
                .into_iter()
                .map(|site| {
                    json!({
                        "key": site.key,
                        "name": site.name,
                        "dimensions": site.dimensions.iter().map(|d| json!({"key": d.key, "label": d.label})).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn save_subscription(
    state: State<'_, Arc<AppState>>,
    original: Option<String>,
    source: String,
    dimension: String,
    input: String,
    label: String,
) -> Result<bool, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        Ok(st.service.save_subscription(
            st.store.clone(),
            original,
            source,
            dimension,
            input,
            label,
            Request::new(),
        )?)
    })
    .await
}

#[tauri::command]
pub async fn check_subscriptions(
    state: State<'_, Arc<AppState>>,
    force: bool,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let raw = st
            .service
            .check_subscriptions(st.store.clone(), force, Request::new())?;
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "订阅检查结果解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn subscription_updates(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let raw = state.store.subscription_updates()?;
    serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "订阅更新解析失败"))
}

#[tauri::command]
pub async fn subscription_targets(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let raw = state.store.subscription_targets()?;
    serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "订阅目标解析失败"))
}

#[tauri::command]
pub async fn remove_subscription(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), ApiError> {
    Ok(state.store.remove_subscription(id)?)
}

#[tauri::command]
pub async fn subscription_event_page(
    state: State<'_, Arc<AppState>>,
    after_time: Option<i64>,
    after_key: String,
    limit: u32,
) -> Result<Value, ApiError> {
    let raw = state.store.subscription_event_page(after_time, after_key, limit)?;
    serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "订阅事件解析失败"))
}

#[tauri::command]
pub async fn remove_subscription_events(
    state: State<'_, Arc<AppState>>,
    key: Option<String>,
) -> Result<(), ApiError> {
    Ok(state.store.remove_subscription_events(key)?)
}

#[tauri::command]
pub async fn read_all_subscription_events(state: State<'_, Arc<AppState>>) -> Result<(), ApiError> {
    Ok(state.store.read_all_subscription_events()?)
}

// ---------------------------------------------------------------------------
// Backup & storage
// ---------------------------------------------------------------------------

/// 15-character UTC timestamp (`YYYYMMDD_HHMMSS`) required by the shared backup format.
fn backup_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}{m:02}{d:02}_{hour:02}{minute:02}{second:02}")
}

#[tauri::command]
pub async fn backup_create(
    state: State<'_, Arc<AppState>>,
    password: Option<String>,
    with_credentials: bool,
    directory: Option<String>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let directory = directory
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| st.backups.clone());
        std::fs::create_dir_all(&directory).map_err(|e| ApiError::new("storage", e.to_string()))?;
        let scope = if with_credentials {
            BackupScope::WithCredentials
        } else {
            BackupScope::Manual
        };
        let stamp = backup_timestamp();
        let name = se(st.store.create_backup(
            directory.to_string_lossy().into_owned(),
            stamp,
            scope,
            true,
            true,
            true,
            password.filter(|p| !p.is_empty()),
            Request::new(),
        ))?;
        let full = directory.join(&name);
        Ok(json!({ "file": full.to_string_lossy(), "name": name }))
    })
    .await
}

#[tauri::command]
pub async fn backup_restore(
    state: State<'_, Arc<AppState>>,
    file: String,
    password: Option<String>,
) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let polyfills = crate::ASSETS
            .get_file("runtime/park_polyfills.js")
            .and_then(|f| f.contents_utf8())
            .unwrap_or_default()
            .to_owned();
        let sources = se(st.store.restore_backup(
            file,
            polyfills,
            Box::new(NoopBrowser),
            password.filter(|p| !p.is_empty()),
            Request::new(),
        ))?;
        st.invalidate_source_caches();
        Ok(Value::Array(
            sources
                .into_iter()
                .map(|s| json!({"key": s.key, "url": s.url}))
                .collect(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn storage_usage(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let usage = se(st.store.storage_usage(
            st.cache.to_string_lossy().into_owned(),
            st.backups.to_string_lossy().into_owned(),
        ))?;
        Ok(json!({
            "homeCache": usage.home_cache,
            "mediaCache": usage.media_cache,
            "database": usage.database,
            "backups": usage.backups,
            "downloads": usage.downloads,
            "unavailable": usage.unavailable,
        }))
    })
    .await
}

#[tauri::command]
pub async fn clear_cache(state: State<'_, Arc<AppState>>, home: Option<bool>) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        se(st.store.clear_storage_cache(
            st.cache.to_string_lossy().into_owned(),
            home.unwrap_or(true),
        ))
    })
    .await
}

#[tauri::command]
pub async fn open_path(path: String) -> Result<(), ApiError> {
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| ApiError::new("open", e.to_string()))?;
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_read_downloads(state: State<'_, Arc<AppState>>) -> Result<u64, ApiError> {
    se(state.store.delete_read_downloads())
}

// ---------------------------------------------------------------------------
// Translation dictionaries & machine translation
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn dictionary_inventory(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let raw = se(state.store.dictionary_inventory())?;
    serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "词包清单解析失败"))
}

#[tauri::command]
pub async fn official_dictionaries(state: State<'_, Arc<AppState>>) -> Result<Value, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let index = st.service.official_dictionaries(Request::new())?;
        let raw = index.packages();
        serde_json::from_str(&raw).map_err(|_| ApiError::new("parse", "在线词包清单解析失败"))
    })
    .await
}

#[tauri::command]
pub async fn install_dictionary(
    state: State<'_, Arc<AppState>>,
    source: String,
    locale: String,
    bytes_base64: String,
) -> Result<(), ApiError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bytes_base64)
        .map_err(|_| ApiError::new("invalid", "词包文件格式错误"))?;
    se(state.store.install_dictionary(source, locale, bytes))
}

#[tauri::command]
pub async fn install_official_dictionary(
    state: State<'_, Arc<AppState>>,
    source: String,
    locale: String,
) -> Result<(), ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let index = st.service.official_dictionaries(Request::new())?;
        let bytes = st
            .service
            .official_dictionary(index, source.clone(), locale.clone(), Request::new())?;
        se(st.store.install_dictionary(source, locale, bytes))
    })
    .await
}

#[tauri::command]
pub async fn remove_dictionary(
    state: State<'_, Arc<AppState>>,
    source: String,
    locale: String,
) -> Result<(), ApiError> {
    se(state.store.remove_dictionary(source, locale))
}

#[tauri::command]
pub async fn translate_text(
    state: State<'_, Arc<AppState>>,
    text: String,
    target: String,
) -> Result<String, ApiError> {
    let st = state.inner().clone();
    blocking(move || Ok(st.service.translate_text(text, target, Request::new())?)).await
}

// ---------------------------------------------------------------------------
// Tavern (optional local AI chat)
// ---------------------------------------------------------------------------

struct TextCollector {
    text: Mutex<String>,
}

impl TavernOutput for TextCollector {
    fn delta(&self, text: String) {
        if let Ok(mut guard) = self.text.lock() {
            guard.push_str(&text);
        }
    }
}

#[tauri::command]
pub async fn tavern_models(
    state: State<'_, Arc<AppState>>,
    base: String,
    key: String,
) -> Result<Vec<String>, ApiError> {
    let st = state.inner().clone();
    blocking(move || Ok(st.service.tavern_models(base, key, Request::new())?)).await
}

#[tauri::command]
pub async fn tavern_generate(
    state: State<'_, Arc<AppState>>,
    base: String,
    model: String,
    key: String,
    messages: Value,
    temperature: Option<f64>,
    max_tokens: Option<u32>,
) -> Result<String, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let collector = Box::new(TextCollector {
            text: Mutex::new(String::new()),
        });
        // Collect through a shared handle so we can read the result after generation.
        let handle = Arc::new(TextCollector {
            text: Mutex::new(String::new()),
        });
        struct Shared(Arc<TextCollector>);
        impl TavernOutput for Shared {
            fn delta(&self, text: String) {
                self.0.delta(text);
            }
        }
        let _ = collector;
        st.service.generate_tavern(
            base,
            model,
            key,
            messages.to_string(),
            temperature.unwrap_or(0.7),
            max_tokens.unwrap_or(2048),
            Request::new(),
            Box::new(Shared(handle.clone())),
        )?;
        let text = handle.text.lock().map(|t| t.clone()).unwrap_or_default();
        Ok(text)
    })
    .await
}

// ---------------------------------------------------------------------------
// Exports & cancellation
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn export_comic(
    state: State<'_, Arc<AppState>>,
    source: String,
    work: String,
    format: String,
    max_pages: Option<i32>,
    directory: String,
) -> Result<Vec<String>, ApiError> {
    let st = state.inner().clone();
    blocking(move || {
        let format = match format.as_str() {
            "pdf" => ComicFormat::Pdf,
            _ => ComicFormat::Cbz,
        };
        se(st.store.export_comic(
            source,
            work,
            format,
            max_pages.unwrap_or(5000),
            directory,
            st.cache.to_string_lossy().into_owned(),
            "zh-Hans".into(),
            Request::new(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn cancel_request(
    state: State<'_, Arc<AppState>>,
    request_id: String,
) -> Result<(), ApiError> {
    if let Ok(mut map) = state.requests.lock() {
        if let Some(request) = map.remove(&request_id) {
            request.cancel();
        }
    }
    Ok(())
}
