//! Local loopback media server.
//!
//! Serves cached page images and proxies the short-lived playback sessions that
//! `park-ffi` opens for videos/HLS, adding permissive CORS headers so the
//! WebView (and hls.js) can consume them across origins.

use axum::{
    body::Body,
    extract::{Path as AxPath, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::StreamExt;
use park_ffi::{PageImage, PlaybackSession};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, RwLock,
    },
};
use tokio_util::io::ReaderStream;
use url::Url;

pub struct ImageEntry {
    path: PathBuf,
    content_type: String,
    /// Keeps the temporary decoded image file alive for as long as it is registered.
    keep: Mutex<Option<Arc<PageImage>>>,
}

pub struct StreamEntry {
    /// Base URL of the park-ffi loopback route, including the trailing slash.
    base: String,
    session: Arc<PlaybackSession>,
}

#[derive(Default)]
struct ImageStore {
    entries: HashMap<String, Arc<ImageEntry>>,
    by_path: HashMap<PathBuf, String>,
    order: VecDeque<String>,
}

struct Inner {
    images: RwLock<ImageStore>,
    streams: RwLock<HashMap<String, StreamEntry>>,
    client: reqwest::Client,
    secret: String,
}

pub struct MediaServer {
    inner: Arc<Inner>,
    base: String,
    port: u16,
    counter: AtomicU64,
}

fn sniff_image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis") {
        Some("image/avif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

/// Sniff the leading magic bytes without reading the whole image file.
fn sniff_image_file(path: &std::path::Path) -> String {
    use std::io::Read;
    let mut head = [0u8; 16];
    let read = std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut head))
        .unwrap_or(0);
    sniff_image_type(&head[..read])
        .unwrap_or("application/octet-stream")
        .to_owned()
}

fn cors(response: &mut Response) {
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, HEAD, OPTIONS"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Range, If-Range, Accept, Accept-Language, Content-Type"),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Content-Length, Content-Range, Accept-Ranges, Content-Type"),
    );
    headers.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
}

async fn image_handler(
    State(inner): State<Arc<Inner>>,
    AxPath((secret, id)): AxPath<(String, String)>,
) -> Response {
    if secret != inner.secret {
        return StatusCode::NOT_FOUND.into_response();
    }
    let entry = inner
        .images
        .read()
        .ok()
        .and_then(|store| store.entries.get(&id).cloned());
    let Some(entry) = entry else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::File::open(&entry.path).await {
        Ok(file) => {
            // Stream the file to the WebView instead of buffering the whole image
            // in memory for every request.
            let length = file.metadata().await.ok().map(|meta| meta.len());
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, entry.content_type.clone())
                .header(header::CACHE_CONTROL, "private, max-age=3600, immutable");
            if let Some(length) = length {
                builder = builder.header(header::CONTENT_LENGTH, length);
            }
            let body = Body::from_stream(ReaderStream::new(file));
            let mut response = builder.body(body).unwrap();
            cors(&mut response);
            response
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn stream_handler(
    State(inner): State<Arc<Inner>>,
    method: Method,
    AxPath((secret, sid, rest)): AxPath<(String, String, String)>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    if secret != inner.secret {
        return StatusCode::NOT_FOUND.into_response();
    }
    if method == Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        cors(&mut response);
        return response;
    }
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let target = {
        let streams = inner.streams.read().unwrap();
        let Some(entry) = streams.get(&sid) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let base = entry.base.clone();
        let _keep = entry.session.clone();
        let mut url = format!("{base}{rest}");
        if let Some(query) = uri.query() {
            url.push('?');
            url.push_str(query);
        }
        url
    };
    let Ok(url) = Url::parse(&target) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let req_method = if method == Method::HEAD {
        reqwest::Method::HEAD
    } else {
        reqwest::Method::GET
    };
    let mut request = inner.client.request(req_method, url);
    for name in [
        header::RANGE,
        header::IF_RANGE,
        header::ACCEPT,
        header::ACCEPT_LANGUAGE,
    ] {
        if let Some(value) = headers.get(&name) {
            if let Ok(text) = value.to_str() {
                request = request.header(name.as_str(), text);
            }
        }
    }
    let upstream = match request.send().await {
        Ok(response) => response,
        Err(_) => {
            let mut response = StatusCode::BAD_GATEWAY.into_response();
            cors(&mut response);
            return response;
        }
    };
    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut response_headers = HeaderMap::new();
    for name in [
        header::CONTENT_TYPE,
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
        header::ACCEPT_RANGES,
        header::CACHE_CONTROL,
        header::LAST_MODIFIED,
        header::ETAG,
        header::CONTENT_DISPOSITION,
    ] {
        if let Some(value) = upstream.headers().get(&name) {
            response_headers.insert(name, value.clone());
        }
    }
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        let stream = upstream.bytes_stream().map(|chunk| {
            chunk.map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))
        });
        Body::from_stream(stream)
    };
    let mut response = Response::builder()
        .status(status)
        .body(body)
        .unwrap();
    for (name, value) in response_headers.iter() {
        response.headers_mut().insert(name.clone(), value.clone());
    }
    cors(&mut response);
    response
}

impl MediaServer {
    pub async fn start() -> Result<Arc<Self>, String> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| format!("媒体服务端口绑定失败：{e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let secret = format!("{:016x}", rand_seed());
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .pool_max_idle_per_host(8)
            .build()
            .map_err(|e| e.to_string())?;
        let inner = Arc::new(Inner {
            images: RwLock::new(ImageStore::default()),
            streams: RwLock::new(HashMap::new()),
            client,
            secret: secret.clone(),
        });
        let router = Router::new()
            .route("/{secret}/image/{id}", get(image_handler))
            .route("/{secret}/stream/{sid}/{*rest}", get(stream_handler).head(stream_handler).options(stream_handler))
            .with_state(inner.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let base = format!("http://127.0.0.1:{port}/{secret}");
        Ok(Arc::new(Self {
            inner,
            base,
            port,
            counter: AtomicU64::new(1),
        }))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    #[allow(dead_code)]
    pub fn base_url(&self) -> &str {
        &self.base
    }

    fn next_id(&self, prefix: &str) -> String {
        format!("{prefix}{:x}", self.counter.fetch_add(1, Ordering::Relaxed))
    }

    /// Register a cached page image and return a URL the WebView can load.
    pub fn register_image(&self, path: PathBuf, keep: Option<Arc<PageImage>>) -> Result<String, String> {
        // Reuse the registration URL for an already registered path so the WebView
        // can hit its image cache instead of re-downloading a fresh URL every time.
        if let Ok(store) = self.inner.images.read() {
            if let Some(id) = store.by_path.get(&path) {
                if let Some(entry) = store.entries.get(id) {
                    attach_keep(entry, keep);
                    return Ok(format!("{}/image/{id}", self.base));
                }
            }
        }
        let content_type = sniff_image_file(&path);
        let id = self.next_id("i");
        let entry = Arc::new(ImageEntry {
            path: path.clone(),
            content_type,
            keep: Mutex::new(keep),
        });
        if let Ok(mut store) = self.inner.images.write() {
            if let Some(existing_id) = store.by_path.get(&path).cloned() {
                if let Some(existing) = store.entries.get(&existing_id) {
                    attach_keep(existing, entry.keep.lock().ok().and_then(|mut slot| slot.take()));
                    return Ok(format!("{}/image/{existing_id}", self.base));
                }
            }
            store.entries.insert(id.clone(), entry);
            store.by_path.insert(path, id.clone());
            store.order.push_back(id.clone());
            while store.order.len() > 800 {
                let Some(old) = store.order.pop_front() else { break };
                if let Some(old_entry) = store.entries.remove(&old) {
                    if store
                        .by_path
                        .get(&old_entry.path)
                        .is_some_and(|mapped| mapped == &old)
                    {
                        store.by_path.remove(&old_entry.path);
                    }
                }
            }
        }
        Ok(format!("{}/image/{id}", self.base))
    }

    /// Register a playback session. `local_url` is the entry URL returned by park-ffi.
    pub fn register_stream(&self, session: Arc<PlaybackSession>, local_url: &str) -> Result<(String, String), String> {
        let (base, entry) = match local_url.rfind('/') {
            Some(index) => (&local_url[..=index], &local_url[index + 1..]),
            None => return Err("无效的播放地址".into()),
        };
        let sid = self.next_id("s");
        if let Ok(mut streams) = self.inner.streams.write() {
            streams.insert(sid.clone(), StreamEntry { base: base.to_owned(), session });
        }
        let url = format!("{}/stream/{sid}/{entry}", self.base);
        Ok((sid, url))
    }

    pub fn remove_stream(&self, sid: &str) {
        if let Ok(mut streams) = self.inner.streams.write() {
            if let Some(entry) = streams.remove(sid) {
                entry.session.revoke();
            }
        }
    }
}

fn attach_keep(entry: &ImageEntry, keep: Option<Arc<PageImage>>) {
    let Some(keep) = keep else { return };
    if let Ok(mut slot) = entry.keep.lock() {
        if slot.is_none() {
            *slot = Some(keep);
        }
    }
}

fn rand_seed() -> u64 {
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15);
        return now;
    }
    u64::from_le_bytes(bytes)
}
