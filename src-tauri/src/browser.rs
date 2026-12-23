//! Native implementation of the host browser bridge (`network.mode: browser`,
//! browser image/CDN fallback and browser HLS).
//!
//! The reference desktop clients embed a real WebView/Chromium here. We provide a
//! faithful HTTP equivalent: an isolated per-source cookie jar, rustls with the
//! system trust store, HTTP/2 + transparent compression, manual redirects,
//! operating-system proxy support (HTTP CONNECT) and the same challenge/firewall
//! detection rules used by the Linux host. Sites that require JavaScript execution
//! to pass a challenge still surface `confirmationRequired`.

use base64::Engine;
use park_ffi::SourceBrowser;
use reqwest::cookie::Jar;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use url::Url;

const DEFAULT_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DEFAULT_MAX_BODY: usize = 16 * 1024 * 1024;
const MAX_BODY_CAP: usize = 48 * 1024 * 1024;
const MAX_REDIRECTS: usize = 8;

struct Partition {
    jar: Arc<Jar>,
    clients: Mutex<HashMap<String, reqwest::Client>>,
}

impl Partition {
    fn client(&self, proxy: Option<&str>) -> Result<reqwest::Client, String> {
        let key = proxy.unwrap_or("").to_owned();
        if let Ok(map) = self.clients.lock() {
            if let Some(client) = map.get(&key) {
                return Ok(client.clone());
            }
        }
        let mut builder = reqwest::Client::builder()
            .cookie_provider(self.jar.clone())
            .redirect(reqwest::redirect::Policy::none())
            // The proxy is chosen explicitly per hop from the operating system settings.
            .no_proxy()
            .connect_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(6)
            .tcp_nodelay(true);
        if let Some(url) = proxy {
            let configured = reqwest::Proxy::all(url).map_err(|_| "NETWORK".to_owned())?;
            builder = builder.proxy(configured);
        }
        let client = builder.build().map_err(|_| "NETWORK".to_owned())?;
        if let Ok(mut map) = self.clients.lock() {
            map.insert(key, client.clone());
        }
        Ok(client)
    }
}

pub struct NativeBrowser {
    partitions: Mutex<HashMap<String, Arc<Partition>>>,
}

impl NativeBrowser {
    pub fn new() -> Self {
        Self {
            partitions: Mutex::new(HashMap::new()),
        }
    }

    fn partition(&self, source: &str) -> Result<Arc<Partition>, String> {
        if let Ok(map) = self.partitions.lock() {
            if let Some(part) = map.get(source) {
                return Ok(part.clone());
            }
        }
        let jar = Arc::new(Jar::default());
        let partition = Arc::new(Partition { jar, clients: Mutex::new(HashMap::new()) });
        if let Ok(mut map) = self.partitions.lock() {
            if map.len() > 256 {
                map.clear();
            }
            map.insert(source.to_owned(), partition.clone());
        }
        Ok(partition)
    }

    fn reset(&self, source: &str) {
        if let Ok(mut map) = self.partitions.lock() {
            map.remove(source);
        }
    }
}

fn is_challenge(status: u16, headers: &Value, bytes: &[u8]) -> (bool, bool, bool) {
    // Returns (confirmationRequired, firewallBlocked, challenge)
    let content_type = headers["content-type"].as_str().unwrap_or("").to_ascii_lowercase();
    if !matches!(status, 200 | 403 | 429 | 503) || !content_type.starts_with("text/html") {
        return (false, false, false);
    }
    let mitigated = headers["cf-mitigated"]
        .as_str()
        .map(|v| v.trim().eq_ignore_ascii_case("challenge"))
        .unwrap_or(false);
    let prefix = &bytes[..bytes.len().min(65536)];
    let sample = String::from_utf8_lossy(prefix);
    let lower = sample.to_ascii_lowercase();
    let stripped: String = {
        // Rough tag stripping for the Cloudflare firewall wording check.
        let mut out = String::with_capacity(sample.len());
        let mut in_tag = false;
        for ch in sample.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(ch),
                _ => {}
            }
        }
        out.to_ascii_lowercase()
    };
    let firewall = status == 403
        && lower.contains("cf-error-details")
        && (stripped.contains("you have been blocked")
            || stripped.contains("why have i been blocked")
            || stripped.contains("error code: 1006")
            || stripped.contains("error code: 1009")
            || stripped.contains("error code: 1020")
            || stripped.contains("error 1006")
            || stripped.contains("error 1009")
            || stripped.contains("error 1020"));
    if firewall {
        return (false, true, false);
    }
    let mut confirmation = mitigated;
    let mut challenge = mitigated;
    if sample.contains("_cf_chl_opt")
        || sample.contains("cf-challenge-running")
        || lower.contains("id=\"challenge-form\"")
        || lower.contains("id='challenge-form'")
    {
        confirmation = true;
        challenge = true;
    }
    let embedded = lower.contains("challenges.cloudflare.com/turnstile")
        || lower.contains("cf-turnstile")
        || lower.contains("cf-turnstile-response");
    if embedded {
        let has_media = lower.contains("<article") || lower.contains("<video") || lower.contains("<audio");
        let links = lower.matches("<a ").count();
        let text_len = stripped.trim().chars().filter(|c| !c.is_whitespace()).count();
        if !has_media && links < 25 && text_len < 1500 {
            confirmation = true;
            challenge = true;
        }
    }
    if let Some(start) = lower.find("<title>") {
        let rest = &lower[start + 7..];
        if let Some(end) = rest.find("</title>") {
            let title = rest[..end].trim();
            if title.starts_with("just a moment") || title.starts_with("attention required") {
                confirmation = true;
                challenge = true;
            }
        }
    }
    (confirmation, false, challenge)
}

fn request_user_agent(request: &Value) -> String {
    // Priority: explicit User-Agent header from the plugin/configured headers >
    // session/configured userAgent > default desktop Chrome UA.
    let from_headers = request["headers"].as_object().and_then(|map| {
        map.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
            .and_then(|(_, value)| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    });
    let from_section = request["userAgent"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    from_headers
        .or(from_section)
        .unwrap_or_else(|| DEFAULT_UA.to_owned())
}

fn proxy_for(origin: &str) -> Result<Option<String>, String> {
    match crate::proxy::resolve(origin) {
        None => Err("NETWORK".to_owned()),
        Some(value) if value.trim().is_empty() => Ok(None),
        Some(value) => {
            let normalized = crate::proxy::normalize_proxy_url(&value);
            if normalized.starts_with("http://")
                || normalized.starts_with("https://")
                || normalized.starts_with("socks5h://")
                || normalized.starts_with("socks5://")
            {
                Ok(Some(normalized))
            } else {
                Err("NETWORK".to_owned())
            }
        }
    }
}

impl SourceBrowser for NativeBrowser {
    fn request(&self, source: String, payload: String) -> String {
        let result = tauri::async_runtime::block_on(self.handle(&source, &payload));
        match result {
            Ok(value) => value.to_string(),
            Err(code) => json!({ "error": code }).to_string(),
        }
    }
}

impl NativeBrowser {
    async fn handle(&self, source: &str, payload: &str) -> Result<Value, String> {
        let request: Value = serde_json::from_str(payload).map_err(|_| "CONFIG".to_owned())?;
        if let Some(session) = request["closeSession"].as_str() {
            let _ = session;
            self.reset(source);
            return Ok(Value::Null);
        }
        if request["cancelRequest"].is_string() {
            return Ok(Value::Null);
        }
        if request["resetContext"] == true {
            self.reset(source);
        }
        let url = Url::parse(request["url"].as_str().ok_or("CONFIG")?).map_err(|_| "CONFIG")?;
        if url.scheme() != "https" || url.host_str().is_none() {
            return Err("BLOCKED".into());
        }
        let method_text = request["method"].as_str().unwrap_or("GET").to_ascii_uppercase();
        let method = reqwest::Method::from_bytes(method_text.as_bytes()).map_err(|_| "CONFIG")?;
        let partition = self.partition(source)?;

        // Seed cookies from the source's native cookie partition. Each entry is a
        // complete cookie string (possibly carrying Domain/Path/Secure attributes).
        if let Some(seeds) = request["cookies"].as_array() {
            for seed in seeds {
                let Some(address) = seed["url"].as_str().and_then(|u| Url::parse(u).ok()) else {
                    continue;
                };
                let Some(header) = seed["header"].as_str() else { continue };
                let _ = partition.jar.add_cookie_str(header, &address);
            }
        }

        let timeout = Duration::from_millis(
            request["timeoutMs"].as_u64().unwrap_or(30_000).clamp(1_000, 45_000),
        );
        let redirect_mode = request["redirect"].as_str().unwrap_or("follow");
        let allow_redirect = redirect_mode != "error";
        let max_bytes = request["maxBytes"]
            .as_u64()
            .map(|v| (v as usize).min(MAX_BODY_CAP))
            .unwrap_or(DEFAULT_MAX_BODY);

        let user_agent = request_user_agent(&request);
        let mut headers = HeaderMap::new();
        headers.insert(
            reqwest::header::USER_AGENT,
            HeaderValue::from_str(&user_agent).map_err(|_| "CONFIG")?,
        );
        if let Some(map) = request["headers"].as_object() {
            for (name, value) in map {
                let lower = name.to_ascii_lowercase();
                if matches!(
                    lower.as_str(),
                    "cookie" | "host" | "content-length" | "connection" | "user-agent"
                ) {
                    continue;
                }
                if let (Ok(header_name), Some(text)) =
                    (HeaderName::from_bytes(name.as_bytes()), value.as_str())
                {
                    if let Ok(header_value) = HeaderValue::from_str(text) {
                        headers.insert(header_name, header_value);
                    }
                }
            }
        }
        if !headers.contains_key(reqwest::header::ACCEPT) {
            headers.insert(
                reqwest::header::ACCEPT,
                HeaderValue::from_static(
                    "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
                ),
            );
        }
        if !headers.contains_key(reqwest::header::ACCEPT_LANGUAGE) {
            headers.insert(
                reqwest::header::ACCEPT_LANGUAGE,
                HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8,ja;q=0.7"),
            );
        }
        let body_text = match method {
            reqwest::Method::GET | reqwest::Method::HEAD => None,
            _ => request["body"].as_str().map(str::to_owned),
        };

        let mut current = url.clone();
        let mut current_method = method.clone();
        let mut current_body = body_text;
        let mut current_headers = headers;
        let mut hops = 0usize;
        loop {
            let origin = format!("{}/", current.origin().ascii_serialization());
            let proxy_url = proxy_for(&origin)?;
            let client = partition.client(proxy_url.as_deref())?;
            let mut builder = client
                .request(current_method.clone(), current.clone())
                .headers(current_headers.clone())
                .timeout(timeout);
            if let Some(body) = &current_body {
                builder = builder.body(body.clone());
            }
            let response = match builder.send().await {
                Ok(response) => response,
                Err(error) => {
                    return Err(if error.is_timeout() {
                        "TIMEOUT".into()
                    } else if error.is_connect() {
                        "CONNECTION".into()
                    } else if error.is_redirect() {
                        "BLOCKED".into()
                    } else {
                        "NETWORK".into()
                    });
                }
            };
            let status = response.status();
            if status.is_redirection() {
                if !allow_redirect || hops >= MAX_REDIRECTS {
                    return Err("BLOCKED".into());
                }
                let Some(location) = response
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                else {
                    return Err("BLOCKED".into());
                };
                let Ok(next) = current.join(location) else {
                    return Err("BLOCKED".into());
                };
                if next.scheme() != "https" {
                    return Err("BLOCKED".into());
                }
                hops += 1;
                if status == reqwest::StatusCode::SEE_OTHER
                    || ((status == reqwest::StatusCode::MOVED_PERMANENTLY
                        || status == reqwest::StatusCode::FOUND)
                        && current_method == reqwest::Method::POST)
                {
                    current_method = reqwest::Method::GET;
                    current_body = None;
                }
                if next.host_str() != current.host_str() {
                    current_headers.remove(reqwest::header::AUTHORIZATION);
                }
                current = next;
                continue;
            }
            let mut header_object = serde_json::Map::new();
            let mut returned_cookies = Vec::new();
            for (name, value) in response.headers().iter() {
                let name_text = name.as_str().to_ascii_lowercase();
                let value_text = value.to_str().unwrap_or("").to_owned();
                if name_text == "set-cookie" && !value_text.is_empty() {
                    returned_cookies.push(value_text.clone());
                }
                header_object
                    .entry(name_text)
                    .and_modify(|existing| {
                        if let Some(text) = existing.as_str() {
                            *existing = Value::String(format!("{text}, {value_text}"));
                        }
                    })
                    .or_insert(Value::String(value_text));
            }
            let final_url = response.url().clone();
            let headers_value = Value::Object(header_object);
            let mut bytes: Vec<u8> = Vec::new();
            {
                use futures_util::StreamExt;
                let mut stream = response.bytes_stream();
                while let Some(chunk) = stream.next().await {
                    let chunk = chunk.map_err(|_| "NETWORK".to_owned())?;
                    if bytes.len() + chunk.len() > max_bytes {
                        return Err("LIMIT".into());
                    }
                    bytes.extend_from_slice(&chunk);
                }
            }
            let (confirmation, firewall, challenge) =
                is_challenge(status.as_u16(), &headers_value, &bytes);
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            return Ok(json!({
                "status": status.as_u16(),
                "url": final_url.as_str(),
                "headers": headers_value,
                "bodyBase64": encoded,
                "confirmationRequired": confirmation,
                "firewallBlocked": firewall,
                "challenge": challenge,
                "userAgent": user_agent,
                "cookies": returned_cookies,
            }));
        }
    }
}
