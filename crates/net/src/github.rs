//! The latest release of the app on GitHub and its assets.
//!
//! Governing: ADR-0008, SPEC-0006 REQ "Aviso de versão nova".

use serde::Deserialize;

use crate::http::{Client, NetError};
use crate::version::Version;

pub const LATEST_URL: &str = "https://api.github.com/repos/lucaskenp/KenpOverlay/releases/latest";
pub const SUMS_NAME: &str = "SHA256SUMS";
pub const SIG_NAME: &str = "SHA256SUMS.minisig";
const JSON_LIMIT: u64 = 1024 * 1024;

/// Name of the portable ZIP of a version (built by `xtask dist`).
pub fn zip_name(v: Version) -> String {
    format!("KenpOverlay-{}-windows-x64.zip", v.tag())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// The release page, for the notes.
    pub page_url: String,
    pub zip: Asset,
    pub sums: Asset,
    pub sig: Asset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    UpToDate,
    Available(Box<Release>),
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// Parses the `releases/latest` response.
///
/// # Errors
/// Invalid JSON, a tag that is not `vX.Y.Z`, or a missing asset.
pub fn parse_release(json: &[u8]) -> Result<Release, NetError> {
    let raw: RawRelease =
        serde_json::from_slice(json).map_err(|e| NetError::BadResponse(e.to_string()))?;
    let version = Version::parse(&raw.tag_name)
        .ok_or_else(|| NetError::BadResponse(format!("tag {}", raw.tag_name)))?;
    let find = |name: &str| {
        raw.assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| Asset {
                name: a.name.clone(),
                url: a.browser_download_url.clone(),
                size: a.size,
            })
            .ok_or_else(|| NetError::BadResponse(format!("release sem {name}")))
    };
    Ok(Release {
        version,
        page_url: raw.html_url.clone(),
        zip: find(&zip_name(version))?,
        sums: find(SUMS_NAME)?,
        sig: find(SIG_NAME)?,
    })
}

/// Compares the latest release with `current`.
pub fn compare(release: Release, current: Version) -> Check {
    if release.version > current {
        Check::Available(Box::new(release))
    } else {
        Check::UpToDate
    }
}

/// One request to `releases/latest`.
///
/// # Errors
/// Network failure or an unexpected response.
pub fn check(client: &Client) -> Result<Check, NetError> {
    let json = match client.get(LATEST_URL, "application/vnd.github+json", JSON_LIMIT) {
        // No release published yet.
        Err(NetError::Status(404)) => return Ok(Check::UpToDate),
        other => other?,
    };
    Ok(compare(parse_release(&json)?, Version::current()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(tag: &str, with_sig: bool) -> String {
        let v = Version::parse(tag).unwrap();
        let base = format!("https://github.com/lucaskenp/KenpOverlay/releases/download/{tag}");
        let mut assets = vec![
            format!(
                r#"{{"name":"{z}","browser_download_url":"{base}/{z}","size":1234}}"#,
                z = zip_name(v)
            ),
            format!(
                r#"{{"name":"SHA256SUMS","browser_download_url":"{base}/SHA256SUMS","size":90}}"#
            ),
        ];
        if with_sig {
            assets.push(format!(
                r#"{{"name":"SHA256SUMS.minisig","browser_download_url":"{base}/SHA256SUMS.minisig","size":300}}"#
            ));
        }
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/lucaskenp/KenpOverlay/releases/tag/{tag}","draft":false,"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    #[test]
    fn parses_release_and_assets() {
        let r = parse_release(sample("v0.2.0", true).as_bytes()).unwrap();
        assert_eq!(r.version, Version::parse("0.2.0").unwrap());
        assert_eq!(r.zip.name, "KenpOverlay-v0.2.0-windows-x64.zip");
        assert_eq!(r.zip.size, 1234);
        assert!(r.sig.url.ends_with("/v0.2.0/SHA256SUMS.minisig"));
        assert!(r.page_url.ends_with("/tag/v0.2.0"));
    }

    #[test]
    fn release_without_signature_is_an_error() {
        let err = parse_release(sample("v0.2.0", false).as_bytes()).unwrap_err();
        assert_eq!(
            err,
            NetError::BadResponse("release sem SHA256SUMS.minisig".into())
        );
    }

    #[test]
    fn bad_tag_is_an_error() {
        let json =
            sample("v0.2.0", true).replace("\"tag_name\":\"v0.2.0\"", "\"tag_name\":\"nightly\"");
        assert!(parse_release(json.as_bytes()).is_err());
    }

    #[test]
    fn only_newer_versions_are_offered() {
        let r = parse_release(sample("v0.2.0", true).as_bytes()).unwrap();
        let at = |s| Version::parse(s).unwrap();
        assert_eq!(compare(r.clone(), at("0.2.0")), Check::UpToDate);
        assert_eq!(compare(r.clone(), at("0.3.0")), Check::UpToDate);
        assert_eq!(
            compare(r.clone(), at("0.1.9")),
            Check::Available(Box::new(r))
        );
    }
}
