use crate::acquisition::{FetchError, SourceBody, SourcePolicy};

/// One answer of a provider, before any redirect is followed.
#[non_exhaustive]
pub enum ProviderResponse {
    /// The body of an HTTP 200 answer.
    Body(SourceBody),
    /// The `Location` of a redirect.
    Redirect(String),
}

/// The network of a [`ProviderClient`](super::ProviderClient).
pub trait ProviderTransport {
    /// Send one `GET` for `url` and do not follow a redirect.
    ///
    /// # Errors
    ///
    /// Returns [`FetchError::Http`] for a status that is neither 200 nor a
    /// redirect, and another [`FetchError`] when no answer arrives.
    fn get(&self, url: &str, policy: &SourcePolicy) -> Result<ProviderResponse, FetchError>;
}

pub(super) fn host<'a>(url: &'a str) -> Option<&'a str> {
    let clean = url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"' | b'<' | b'>'));
    let rest = url.strip_prefix("https://").filter(|_| clean)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(&rest[..end])
}

pub(super) fn allowed(url: &str, hosts: &[&str]) -> bool {
    host(url).is_some_and(|host| hosts.contains(&host))
}

pub(super) fn redirected(from: &str, location: &str) -> Option<String> {
    if location.starts_with("https://") {
        return Some(location.to_owned());
    }
    let absolute_path = location.starts_with('/') && !location.starts_with("//");
    let host = host(from).filter(|_| absolute_path)?;
    Some(format!("https://{host}{location}"))
}
