//! The GitHub API origin for pack publish and import.
//!
//! Release builds always use `https://api.github.com`. Only a build with the
//! `test-pack-github` feature reads `MODN_TEST_PACK_GITHUB_API`, so tests can
//! serve a mocked API over plain HTTP. Only a build with the
//! `test-pack-peer` feature reads `MODN_TEST_PACK_PEER_LOCAL`, so tests can
//! share a pack between two local processes without relays or discovery.

const GITHUB_API: &str = "https://api.github.com";

#[cfg(feature = "test-pack-github")]
const TEST_VARIABLE: &str = "MODN_TEST_PACK_GITHUB_API";

#[cfg(feature = "test-pack-github")]
fn test_override() -> Option<String> {
    std::env::var(TEST_VARIABLE)
        .ok()
        .map(|value| value.trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(not(feature = "test-pack-github"))]
fn test_override() -> Option<String> {
    None
}

/// The GitHub API origin, without a trailing slash.
#[must_use]
pub fn pack_github_api() -> String {
    test_override().unwrap_or_else(|| GITHUB_API.to_owned())
}

/// Whether a test build redirected the GitHub API. Only then may pack
/// transfers use plain HTTP.
#[must_use]
pub fn pack_github_redirected() -> bool {
    test_override().is_some()
}

#[cfg(feature = "test-pack-peer")]
const PEER_LOCAL_VARIABLE: &str = "MODN_TEST_PACK_PEER_LOCAL";

/// Whether a test build keeps pack sharing on this PC: no relays, no
/// discovery, and direct addresses in the ticket. Release builds always
/// return `false`.
#[must_use]
pub fn pack_peer_local() -> bool {
    #[cfg(feature = "test-pack-peer")]
    {
        std::env::var_os(PEER_LOCAL_VARIABLE).is_some_and(|value| value == "1")
    }
    #[cfg(not(feature = "test-pack-peer"))]
    {
        false
    }
}
