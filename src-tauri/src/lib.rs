mod browser;
mod cleanup;
mod commands;
mod media;
mod proxy;
mod worker;
pub use media::MediaServer;

use include_dir::{include_dir, Dir};
use park_ffi::{
    BundledScripts, ContentFilter, ProgressStore, Request, SourceFailure, SourceService,
};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    fs, io,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64},
        Arc, Mutex,
    },
};
use tauri::Manager;

static ASSETS: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../assets");

pub struct ChapterSession {
    pub images: Arc<park_ffi::ChapterImages>,
    pub pages: HashMap<i32, Arc<park_ffi::PageImage>>,
}

#[derive(Default)]
pub struct ChapterRegistry {
    pub order: VecDeque<String>,
    pub sessions: HashMap<String, ChapterSession>,
}

pub struct AppState {
    pub support: PathBuf,
    pub cache: PathBuf,
    pub backups: PathBuf,
    pub store: Arc<ProgressStore>,
    pub service: Arc<SourceService>,
    pub media: Arc<MediaServer>,
    pub settings: Mutex<Value>,
    pub filter: Mutex<Arc<ContentFilter>>,
    pub image_loaders: Mutex<HashMap<String, Arc<park_ffi::SourceImages>>>,
    pub sources_cache: Mutex<Option<String>>,
    pub ref_index: Mutex<Option<Arc<Vec<commands::RefSite>>>>,
    pub requests: Mutex<HashMap<String, Arc<Request>>>,
    pub chapters: Mutex<ChapterRegistry>,
    pub lines: Mutex<HashMap<String, Arc<park_ffi::VideoLines>>>,
    pub running_downloads: Mutex<HashMap<(String, String), Arc<Request>>>,
    pub download_scanning: AtomicBool,
    pub clock: AtomicI64,
    pub counter: AtomicU64,
}

impl AppState {
    pub fn next_id(&self, prefix: &str) -> String {
        format!("{prefix}{:x}", self.counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    pub fn now_ms(&self) -> i64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let mut current = self.clock.load(std::sync::atomic::Ordering::Relaxed);
        loop {
            let next = now.max(current + 1);
            match self.clock.compare_exchange(
                current,
                next,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::Relaxed,
            ) {
                Ok(_) => return next,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn settings(&self) -> Value {
        self.settings.lock().map(|s| s.clone()).unwrap_or_else(|_| json!({}))
    }

    /// Building the source discovery list reads and hashes every installed plugin
    /// script, so keep the result until plugin enablement or order changes.
    pub fn discovery_sources(&self) -> Result<String, SourceFailure> {
        if let Ok(guard) = self.sources_cache.lock() {
            if let Some(cached) = guard.as_ref() {
                return Ok(cached.clone());
            }
        }
        let fresh = self.service.discovery_sources(Request::new())?;
        if let Ok(mut guard) = self.sources_cache.lock() {
            *guard = Some(fresh.clone());
        }
        Ok(fresh)
    }

    pub fn invalidate_source_caches(&self) {
        if let Ok(mut guard) = self.sources_cache.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = self.ref_index.lock() {
            *guard = None;
        }
    }

    pub fn settings_path(&self) -> PathBuf {
        self.support.join("park").join("settings.json")
    }

    pub fn write_settings(&self, value: &Value) -> Result<(), String> {
        let path = self.settings_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let data = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, data).map_err(|e| e.to_string())?;
        fs::rename(&temp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_settings(&self, patch: &Value) -> Result<Value, String> {
        if !patch.is_object() {
            return Err("设置格式无效".into());
        }
        // Validate and prepare a custom download directory before persisting anything.
        let download_dir_patch = match patch.get("downloadDirectory") {
            Some(value) => {
                let raw = value
                    .as_str()
                    .ok_or_else(|| "下载目录格式无效".to_string())?
                    .trim()
                    .to_owned();
                if !raw.is_empty() {
                    let path = PathBuf::from(&raw);
                    if !path.is_absolute() {
                        return Err("下载目录必须是绝对路径".into());
                    }
                    fs::create_dir_all(&path).map_err(|e| format!("无法创建下载目录：{e}"))?;
                    if !path.is_dir() {
                        return Err("所选下载位置不是文件夹".into());
                    }
                    let probe = path.join(format!(".newkk-write-test-{}", std::process::id()));
                    fs::write(&probe, b"").map_err(|e| format!("下载目录不可写：{e}"))?;
                    let _ = fs::remove_file(&probe);
                }
                Some(Value::String(raw))
            }
            None => None,
        };
        let next = {
            let mut guard = self.settings.lock().map_err(|_| "设置不可用".to_string())?;
            let mut next = guard.clone();
            if !next.is_object() {
                next = json!({});
            }
            for (key, value) in patch.as_object().unwrap() {
                next[key] = value.clone();
            }
            if let Some(value) = download_dir_patch {
                next["downloadDirectory"] = value;
            }
            *guard = next.clone();
            next
        };
        self.write_settings(&next)?;
        if let Ok(filter) = ContentFilter::new(next.to_string()) {
            if let Ok(mut guard) = self.filter.lock() {
                *guard = filter;
            }
        }
        self.service.set_site_dns_fallback(next["siteDnsFallback"] == true);
        Ok(next)
    }

    pub fn download_directory(&self) -> PathBuf {
        let configured = self.settings()["downloadDirectory"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let dir = configured.unwrap_or_else(|| self.support.join("downloads"));
        let _ = fs::create_dir_all(&dir);
        dir
    }
}

fn default_settings() -> Value {
    json!({
        "adultConfirmed": false,
        "onboardingDone": false,
        "theme": "dark",
        "accent": "coral",
        "language": "zh-Hans",
        "gridColumns": 0,
        "blurCovers": false,
        "dataSavingMode": "off",
        "readerMode": 0,
        "readerCrop": false,
        "preloadPages": 3,
        "novelFontSize": 18,
        "novelTheme": "paper",
        "novelLineHeight": 1.9,
        "videoSpeed": 1,
        "videoAutoNext": true,
        "skipFiller": false,
        "siteDnsFallback": false,
        "incognito": false,
        "onlineSuggestions": false,
        "downloadDirectory": "",
        "downloadSiteConcurrency": 3,
        "downloadTaskConcurrency": 1,
        "downloadConcurrency": 3,
        "blockedTags": [],
        "blockedTagAliases": {},
        "blockedWorks": {},
        "blockedAuthors": {},
        "blockPresets": {},
        "aggregateSites": [],
        "sidebarCollapsed": false,
        "showAdultBadges": true
    })
}

fn merge_defaults(base: &mut Value) {
    let defaults = default_settings();
    if !base.is_object() {
        *base = defaults;
        return;
    }
    for (key, value) in defaults.as_object().unwrap() {
        if !base.as_object().unwrap().contains_key(key) {
            base[key] = value.clone();
        }
    }
}

struct Scripts;

impl BundledScripts for Scripts {
    fn asset(&self, name: String) -> Option<Vec<u8>> {
        let path = Path::new(&name);
        if !matches!(path.components().collect::<Vec<_>>().as_slice(), [Component::Normal(_)])
            || path.extension()? != "js"
        {
            return None;
        }
        ASSETS.get_file(&format!("sources/{name}")).map(|f| f.contents().to_vec())
    }
}

/// Bridges the shared network layer to the operating system proxy configuration
/// (GNOME/KDE manual proxy, PAC and bypass rules on Linux via GIO).
struct SystemProxy;

impl park_ffi::SystemProxyResolver for SystemProxy {
    fn resolve(&self, origin: String) -> Option<String> {
        // Empty string requests a direct connection; non-empty must be an HTTP(S)
        // proxy URL because the shared transport establishes an HTTP CONNECT tunnel.
        proxy::resolve(&origin)
    }
}

pub(crate) struct NoopBrowser;

impl park_ffi::RecoveryBrowser for NoopBrowser {
    fn set_cookie(&self, _source: String, _url: String, _header: String) -> bool {
        false
    }
    fn flush(&self) -> bool {
        true
    }
}

fn read_settings(path: &Path) -> Value {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({})),
        Err(_) => json!({}),
    }
}

fn install_device_key(config_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    let path = config_dir.join("device.key");
    if !path.exists() {
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|e| e.to_string())?;
        fs::write(&path, key).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        }
    }
    let key = fs::read(&path).map_err(|e| e.to_string())?;
    if key.len() != 32 {
        return Err("设备密钥损坏".into());
    }
    park_ffi::set_private_storage_key(key).map_err(|e| e.to_string())
}

fn init_state(handle: &tauri::AppHandle) -> Result<AppState, String> {
    let support = handle.path().app_data_dir().map_err(|e| e.to_string())?;
    let cache = handle.path().app_cache_dir().map_err(|e| e.to_string())?;
    let config = handle.path().app_config_dir().map_err(|e| e.to_string())?;
    init_state_with_dirs(support, cache, config, None)
}

pub fn init_state_with_dirs(
    support: PathBuf,
    cache: PathBuf,
    config: PathBuf,
    media: Option<Arc<MediaServer>>,
) -> Result<AppState, String> {
    let backups = support.join("backups");
    // The shared core treats an existing `backups`/`downloads` folder without a
    // database as a legacy library, so create those folders only after opening it.
    for dir in [&support, &cache, &config] {
        fs::create_dir_all(dir).map_err(|e| format!("无法创建目录 {}：{e}", dir.display()))?;
    }
    install_device_key(&config)?;

    let store = ProgressStore::open_library(support.to_string_lossy().into_owned())
        .map_err(|e| format!("无法打开本地书库：{e}"))?;
    for dir in [&backups, &support.join("park")] {
        fs::create_dir_all(dir).map_err(|e| format!("无法创建目录 {}：{e}", dir.display()))?;
    }
    let polyfills = ASSETS
        .get_file("runtime/park_polyfills.js")
        .and_then(|f| f.contents_utf8())
        .ok_or("缺少运行时组件 park_polyfills.js")?
        .to_owned();
    let index = ASSETS
        .get_file("sources/index.json")
        .and_then(|f| f.contents_utf8())
        .ok_or("缺少内置插件清单")?
        .to_owned();

    let service = SourceService::new_with_browser(
        support.to_string_lossy().into_owned(),
        cache.to_string_lossy().into_owned(),
        polyfills,
        Box::new(SystemProxy),
        Vec::new(),
        Box::new(browser::NativeBrowser::new()),
    )
    .map_err(|e| format!("无法启动站点运行时：{e}"))?;
    service
        .set_app_version("0.17.6".to_owned())
        .map_err(|e| format!("应用版本不兼容：{e}"))?;
    service
        .load_bundled_plugins(index, Box::new(Scripts), Request::new())
        .map_err(|e| format!("无法加载内置站点插件：{e}"))?;

    let settings_path = support.join("park").join("settings.json");
    let mut settings = read_settings(&settings_path);
    let before = settings.clone();
    merge_defaults(&mut settings);
    if settings != before {
        let _ = fs::write(
            &settings_path,
            serde_json::to_vec_pretty(&settings).unwrap_or_default(),
        );
    }

    if settings["siteDnsFallback"] == true {
        service.set_site_dns_fallback(true);
    }
    let filter = ContentFilter::new(settings.to_string())
        .map_err(|e| format!("内容屏蔽规则无效：{e}"))?;

    let media = match media {
        Some(media) => media,
        None => tauri::async_runtime::block_on(MediaServer::start())?,
    };

    Ok(AppState {
        support,
        cache,
        backups,
        store,
        service,
        media,
        settings: Mutex::new(settings),
        filter: Mutex::new(filter),
        image_loaders: Mutex::new(HashMap::new()),
        sources_cache: Mutex::new(None),
        ref_index: Mutex::new(None),
        requests: Mutex::new(HashMap::new()),
        chapters: Mutex::new(ChapterRegistry::default()),
        lines: Mutex::new(HashMap::new()),
        running_downloads: Mutex::new(HashMap::new()),
        download_scanning: AtomicBool::new(false),
        clock: AtomicI64::new(0),
        counter: AtomicU64::new(1),
    })
}

pub(crate) fn api_error(error: SourceFailure) -> commands::ApiError {
    let code = error.to_string();
    let message = match code.as_str() {
        "network" => "网络连接失败，请检查网络或稍后重试",
        "connection" => "连接被中断，请检查网络后重试",
        "receive_timeout" => "站点响应超时，请稍后重试",
        "timeout" => "请求超时，请稍后重试",
        "dns" => "域名解析失败，可尝试开启备用 DNS 或使用代理",
        "firewall_blocked" | "access_denied" => "访问被站点拒绝，可能需要登录或完成站点验证",
        "login_required" => "该站点需要登录后使用",
        "confirmation_required" => "站点要求完成年龄确认或人机验证",
        "unavailable" => "服务暂不可用，请稍后重试",
        "cancelled" => "请求已取消",
        "unsupported" => "当前站点或作品不支持该操作",
        "storage" => "本地存储读写失败",
        "configuration" => "站点配置无效，请在站点设置中检查",
        "parse" => "站点返回了无法解析的内容，插件可能已过期",
        "limit" => "内容超出限制",
        "not_found" => "内容不存在或已下架",
        _ => "操作失败，请稍后重试",
    };
    commands::ApiError::new(code, message)
}

pub(crate) fn storage_error(error: impl std::fmt::Display) -> commands::ApiError {
    let code = error.to_string();
    let message = match code.as_str() {
        "conflict" => "数据已被其他操作更新，请重试",
        "missing_work" => "书库中不存在该作品",
        "unavailable_download" => "离线内容不可用或尚未下载完成",
        "invalid_download" => "下载任务状态异常",
        "invalid_progress" => "进度数据无效",
        "pending_recovery" => "数据正在恢复，请重启应用",
        "cancelled" => "操作已取消",
        _ => "本地数据操作失败",
    };
    commands::ApiError::new(code, message)
}

#[allow(dead_code)]
fn _assert_io(e: io::Error) -> String {
    e.to_string()
}

pub fn run() {
    tauri::Builder::default()
        // Keep this plugin registered first so a second launch exits before any
        // window or shared core state is created.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let state = init_state(&handle).map_err(|e| -> Box<dyn std::error::Error> {
                Box::new(io::Error::new(io::ErrorKind::Other, e))
            })?;
            let state = Arc::new(state);
            app.manage(state.clone());
            worker::start(handle, state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::get_settings,
            commands::update_settings,
            commands::download_directory,
            commands::refresh_sites,
            commands::site_manifest,
            commands::browse,
            commands::cancel_request,
            commands::continue_works,
            commands::search_work_refs,
            commands::load_image,
            commands::open_comic_chapter,
            commands::comic_page,
            commands::close_comic_chapter,
            commands::video_lines,
            commands::play_video,
            commands::stop_video,
            commands::novel_chapter,
            commands::save_work_summary,
            commands::toggle_favorite,
            commands::undo_favorite,
            commands::is_favorite,
            commands::save_comic_progress,
            commands::save_video_progress,
            commands::detail_resume,
            commands::chapter_progress,
            commands::read_chapter_ids,
            commands::mark_chapters_read,
            commands::library_list,
            commands::favorite_keys,
            commands::library_categories,
            commands::name_category,
            commands::remove_category,
            commands::reorder_categories,
            commands::edit_favorite_categories,
            commands::remove_history,
            commands::download_add,
            commands::download_control,
            commands::download_delete,
            commands::download_info,
            commands::set_plugin_enabled,
            commands::move_plugin,
            commands::source_options,
            commands::set_source_option,
            commands::plugin_options,
            commands::set_plugin_option,
            commands::site_account,
            commands::sign_in,
            commands::sign_out,
            commands::clear_site_cookies,
            commands::subscription_sites,
            commands::save_subscription,
            commands::check_subscriptions,
            commands::subscription_updates,
            commands::subscription_targets,
            commands::subscription_event_page,
            commands::remove_subscription,
            commands::remove_subscription_events,
            commands::read_all_subscription_events,
            commands::backup_create,
            commands::backup_restore,
            commands::storage_usage,
            commands::clear_cache,
            commands::open_path,
            commands::dictionary_inventory,
            commands::install_dictionary,
            commands::install_official_dictionary,
            commands::remove_dictionary,
            commands::official_dictionaries,
            commands::translate_text,
            commands::tavern_generate,
            commands::tavern_models,
            commands::export_comic,
            commands::delete_read_downloads,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NewKK");
}
