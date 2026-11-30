//! The GitHub releases API calls of pack publish and import.

use anyhow::{anyhow, bail, Context, Result};
use modn_core::acquisition::SourcePolicy;
use modn_core::buckets::{pack_github_api, pack_github_redirected};
use serde::Deserialize;
use serde_json::json;
use std::io::{Read, Write};
use std::path::Path;

/// The environment variable that holds the GitHub token of a publish.
pub(super) const TOKEN_VARIABLE: &str = "GITHUB_TOKEN";

const MAX_API_BYTES: u64 = 4 * 1024 * 1024;

/// One asset of a GitHub release.
#[derive(Debug, Deserialize)]
pub(super) struct Asset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
}

#[derive(Deserialize)]
struct Release {
    upload_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

fn agent() -> ureq::Agent {
    let policy = SourcePolicy::default();
    ureq::Agent::config_builder()
        .https_only(!pack_github_redirected())
        .http_status_as_error(false)
        .timeout_connect(Some(policy.connect_timeout()))
        .timeout_per_read(Some(policy.idle_timeout()))
        .user_agent(concat!("modn/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Refuse anything but an `owner/repo` of letters, digits, `.`, `_` and `-`.
pub(super) fn check_repository(repository: &str) -> Result<()> {
    let segment = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    };
    match repository.split_once('/') {
        Some((owner, name)) if segment(owner) && segment(name) => Ok(()),
        _ => bail!("invalid GitHub repository {repository:?}; expected owner/repo"),
    }
}

/// Refuse a tag that is empty, too long or holds characters outside
/// letters, digits, `.`, `_`, `-` and `+`.
pub(super) fn check_tag(tag: &str) -> Result<()> {
    if tag.is_empty()
        || tag.len() > 128
        || !tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
    {
        bail!("invalid release tag {tag:?}");
    }
    Ok(())
}

/// The publish token from [`TOKEN_VARIABLE`].
pub(super) fn token() -> Result<String> {
    std::env::var(TOKEN_VARIABLE)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .with_context(|| format!("set {TOKEN_VARIABLE} to a GitHub token that can create releases"))
}

fn read_json<T: for<'de> Deserialize<'de>>(
    response: ureq::http::Response<ureq::Body>,
    what: &str,
) -> Result<T> {
    let status = response.status().as_u16();
    let mut text = String::new();
    response
        .into_body()
        .into_reader()
        .take(MAX_API_BYTES)
        .read_to_string(&mut text)
        .with_context(|| format!("read the GitHub response to {what}"))?;
    if !(200..300).contains(&status) {
        bail!("GitHub refused {what} with HTTP status {status}");
    }
    serde_json::from_str(&text).with_context(|| format!("malformed GitHub response to {what}"))
}

/// Create the release `tag` and return its asset upload URL, without the
/// URI template suffix.
pub(super) fn create_release(
    repository: &str,
    tag: &str,
    body: &str,
    token: &str,
) -> Result<String> {
    let url = format!("{}/repos/{repository}/releases", pack_github_api());
    let response = agent()
        .post(&url)
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(json!({"tag_name": tag, "name": tag, "body": body}).to_string())
        .map_err(|error| anyhow!("cannot reach GitHub to create release {tag}: {error}"))?;
    let release: Release = read_json(response, "the release creation")?;
    let upload = release
        .upload_url
        .split('{')
        .next()
        .unwrap_or_default()
        .to_owned();
    if !pack_github_redirected() && !upload.starts_with("https://") {
        bail!("GitHub returned a non-HTTPS upload URL");
    }
    Ok(upload)
}

/// Upload `bytes` as the release asset `name`.
pub(super) fn upload(upload_url: &str, name: &str, bytes: &[u8], token: &str) -> Result<()> {
    let response = agent()
        .post(&format!("{upload_url}?name={name}"))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/octet-stream")
        .send(bytes)
        .map_err(|error| anyhow!("cannot upload {name} to GitHub: {error}"))?;
    let _: serde_json::Value = read_json(response, &format!("the upload of {name}"))?;
    Ok(())
}

/// The assets of the public release `tag`.
pub(super) fn release_assets(repository: &str, tag: &str) -> Result<Vec<Asset>> {
    let url = format!(
        "{}/repos/{repository}/releases/tags/{tag}",
        pack_github_api()
    );
    let response = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| anyhow!("cannot reach GitHub to read release {tag}: {error}"))?;
    Ok(read_json::<Release>(response, &format!("the release {repository}@{tag}"))?.assets)
}

/// Download `url` into `file`, refusing more than `limit` bytes.
pub(super) fn download(url: &str, file: &Path, limit: u64) -> Result<()> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|error| anyhow!("cannot download {url}: {error}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        bail!("the download of {url} failed with HTTP status {status}");
    }
    let mut reader = response.into_body().into_reader().take(limit + 1);
    let mut output =
        std::fs::File::create(file).with_context(|| format!("create {}", file.display()))?;
    let copied =
        std::io::copy(&mut reader, &mut output).with_context(|| format!("download {url}"))?;
    if copied > limit {
        bail!("the download of {url} exceeds {limit} bytes");
    }
    output.flush()?;
    Ok(())
}
