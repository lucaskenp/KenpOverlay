//! The only HTTP client of the app: HTTPS to a closed list of hosts, redirects followed by hand
//! so every hop is checked.
//!
//! Governing: ADR-0005 (closed host list, User-Agent without personal data), ADR-0008 (GitHub
//! hosts), SPEC-0006 REQ "Rede restrita".

use std::fmt;
use std::time::Duration;

use ureq::tls::{TlsConfig, TlsProvider};

/// Hosts the app may talk to (ADR-0008 extends the list of ADR-0005).
pub const ALLOWED_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// The URL is not HTTPS or its host is not in [`ALLOWED_HOSTS`].
    HostNotAllowed(String),
    Status(u16),
    TooManyRedirects,
    Transport(String),
    BadResponse(String),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HostNotAllowed(url) => write!(f, "endereço não permitido: {url}"),
            Self::Status(code) => write!(f, "o servidor respondeu {code}"),
            Self::TooManyRedirects => f.write_str("redirecionamentos demais"),
            Self::Transport(e) => write!(f, "sem conexão ({e})"),
            Self::BadResponse(e) => write!(f, "resposta inesperada ({e})"),
        }
    }
}

impl std::error::Error for NetError {}

/// The host of an `https://` URL, lower-cased; `None` for anything else.
fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    // No user info, no explicit port: GitHub needs neither.
    if authority.is_empty() || authority.contains(['@', ':']) {
        return None;
    }
    Some(authority.to_ascii_lowercase())
}

/// Fails unless `url` is HTTPS to an allowed host.
///
/// # Errors
/// [`NetError::HostNotAllowed`].
pub fn check_url(url: &str) -> Result<(), NetError> {
    match https_host(url) {
        Some(host) if ALLOWED_HOSTS.contains(&host.as_str()) => Ok(()),
        _ => Err(NetError::HostNotAllowed(url.to_owned())),
    }
}

/// Resolves a `Location` header against the URL that returned it.
fn resolve(location: &str, base: &str) -> String {
    if location.starts_with('/') && !location.starts_with("//") {
        let host = https_host(base).unwrap_or_default();
        format!("https://{host}{location}")
    } else {
        location.to_owned()
    }
}

#[derive(Debug, Clone)]
pub struct Client {
    agent: ureq::Agent,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .user_agent(format!("KenpOverlay/{}", env!("CARGO_PKG_VERSION")))
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        Self {
            agent: config.into(),
        }
    }

    /// GET `url` and return at most `limit` bytes of the body.
    ///
    /// # Errors
    /// Host not allowed (also after a redirect), HTTP status other than 200, network failure or
    /// a body larger than `limit`.
    pub fn get(&self, url: &str, accept: &str, limit: u64) -> Result<Vec<u8>, NetError> {
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            check_url(&url)?;
            let mut resp = self
                .agent
                .get(&url)
                .header("Accept", accept)
                .call()
                .map_err(|e| NetError::Transport(e.to_string()))?;
            let status = resp.status().as_u16();
            if (300..400).contains(&status) {
                let location = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| NetError::BadResponse("redirecionamento sem destino".into()))?;
                url = resolve(location, &url);
                continue;
            }
            if status != 200 {
                return Err(NetError::Status(status));
            }
            return resp
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .map_err(|e| NetError::Transport(e.to_string()));
        }
        Err(NetError::TooManyRedirects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_https_to_listed_hosts() {
        check_url("https://api.github.com/repos/x/y/releases/latest").unwrap();
        check_url("https://GitHub.com/x/y/releases/download/v1.0.0/a.zip").unwrap();
        check_url("https://release-assets.githubusercontent.com/abc?sig=1").unwrap();
        for bad in [
            "http://api.github.com/x",
            "https://evil.com/x",
            "https://api.github.com.evil.com/x",
            "https://user@github.com/x",
            "https://github.com:8443/x",
            "ftp://github.com/x",
            "https:///x",
        ] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn resolves_relative_redirects() {
        assert_eq!(
            resolve("/a/b?c", "https://github.com/x"),
            "https://github.com/a/b?c"
        );
        assert_eq!(
            resolve(
                "https://objects.githubusercontent.com/z",
                "https://github.com/x"
            ),
            "https://objects.githubusercontent.com/z"
        );
        // Scheme-relative stays as is and is then refused by `check_url`.
        assert!(check_url(&resolve("//evil.com/z", "https://github.com/x")).is_err());
    }
}
