//! System proxy resolution.
//!
//! NewKK desktop clients follow the operating system proxy configuration
//! (including bypass rules). On Linux the shared core expects the same
//! `GProxyResolver` answer WebKitGTK uses, so we query GIO directly. Environment
//! variables are only consulted when the desktop resolver is unavailable.

use url::Url;

/// Returns `Some("")` for a direct connection, `Some(proxy_url)` for an
/// HTTP(S) proxy, or `None` when the proxy configuration could not be resolved.
pub fn resolve(origin: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    if let Some(value) = gio_lookup(origin) {
        return Some(value);
    }
    Some(env_lookup(origin))
}

#[cfg(target_os = "linux")]
fn gio_lookup(origin: &str) -> Option<String> {
    use gio::prelude::ProxyResolverExt;
    let resolver = gio::ProxyResolver::default();
    let routes = resolver
        .lookup(origin, None::<&gio::Cancellable>)
        .ok()?;
    let first = routes.first()?;
    let address = first.as_str();
    if address == "direct://" || address.is_empty() {
        Some(String::new())
    } else {
        Some(address.to_owned())
    }
}

fn env_lookup(origin: &str) -> String {
    let Ok(url) = Url::parse(origin) else {
        return String::new();
    };
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    if host.is_empty() || host == "localhost" || host == "127.0.0.1" || host == "::1" {
        return String::new();
    }
    let bypass = std::env::var("no_proxy")
        .or_else(|_| std::env::var("NO_PROXY"))
        .unwrap_or_default();
    for rule in bypass.split(',').map(|part| part.trim().to_ascii_lowercase()).filter(|part| !part.is_empty()) {
        if rule == "*" {
            return String::new();
        }
        let rule_host = rule.split(':').next().unwrap_or("").trim_start_matches('.');
        if !rule_host.is_empty() && (host == rule_host || host.ends_with(&format!(".{rule_host}"))) {
            return String::new();
        }
    }
    let https = url.scheme() == "https";
    let candidates: [&[&str]; 3] = if https {
        [&["https_proxy", "HTTPS_PROXY"], &["all_proxy", "ALL_PROXY"], &["http_proxy", "HTTP_PROXY"]]
    } else {
        [&["http_proxy", "HTTP_PROXY"], &["all_proxy", "ALL_PROXY"], &["https_proxy", "HTTPS_PROXY"]]
    };
    for names in candidates {
        for name in names {
            if let Ok(value) = std::env::var(name) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    return normalize_proxy_url(trimmed);
                }
            }
        }
    }
    String::new()
}

/// Normalize a proxy address for both the shared network layer and reqwest.
pub fn normalize_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    with_scheme.replace("socks://", "socks5h://")
}

/// Whether the proxy URL can be used by the shared core (HTTP/HTTPS CONNECT).
pub fn is_http_proxy(value: &str) -> bool {
    value.starts_with("http://") || value.starts_with("https://")
}
