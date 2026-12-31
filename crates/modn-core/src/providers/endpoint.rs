use std::borrow::Cow;

const TEST_VARIABLE: &str = "MODN_TEST_PROVIDER_SERVER";

fn test_server() -> Option<String> {
    #[cfg(feature = "test-provider-server")]
    {
        std::env::var(TEST_VARIABLE)
            .ok()
            .filter(|address| address.starts_with("http://127.0.0.1:"))
    }
    #[cfg(not(feature = "test-provider-server"))]
    {
        let _ = TEST_VARIABLE;
        None
    }
}

/// The address to connect to for a provider `url`.
///
/// A test build can send every provider request to one local server, which
/// sees the host as the first part of the path. Release builds return `url`.
#[must_use]
pub fn request_url(url: &str) -> Cow<'_, str> {
    match (test_server(), url.strip_prefix("https://")) {
        (Some(server), Some(rest)) => Cow::Owned(format!("{server}/{rest}")),
        _ => Cow::Borrowed(url),
    }
}

/// Whether [`request_url`] sends requests to a local test server.
///
/// Release builds return `false`, so the HTTP client keeps HTTPS only.
#[must_use]
pub fn uses_test_server() -> bool {
    test_server().is_some()
}
