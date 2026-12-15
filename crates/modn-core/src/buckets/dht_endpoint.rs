//! The Mainline DHT bootstrap nodes and request timeout for test builds.
//!
//! Release builds always use the public bootstrap nodes and the caller's
//! timeout. Only a build with the `test-catalog-dht` feature reads
//! `MODN_TEST_DHT_BOOTSTRAP`, a comma-separated list of `host:port` nodes,
//! and `MODN_TEST_DHT_REQUEST_TIMEOUT_MS`, so tests can use a local DHT
//! testnet whose operations answer in milliseconds.

#[cfg(feature = "test-catalog-dht")]
const BOOTSTRAP_VARIABLE: &str = "MODN_TEST_DHT_BOOTSTRAP";
#[cfg(feature = "test-catalog-dht")]
const REQUEST_TIMEOUT_VARIABLE: &str = "MODN_TEST_DHT_REQUEST_TIMEOUT_MS";

/// The bootstrap nodes that replace the public ones, in a test build only.
#[must_use]
pub fn catalog_dht_bootstrap() -> Option<Vec<String>> {
    #[cfg(feature = "test-catalog-dht")]
    {
        std::env::var(BOOTSTRAP_VARIABLE).ok().map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|node| !node.is_empty())
                .map(str::to_owned)
                .collect()
        })
    }
    #[cfg(not(feature = "test-catalog-dht"))]
    {
        None
    }
}

/// The DHT request timeout a test build reads from
/// `MODN_TEST_DHT_REQUEST_TIMEOUT_MS`, in milliseconds.
///
/// Builds without the `test-catalog-dht` feature always return `None`.
/// An unset, malformed, or zero value returns `None` too, so callers keep
/// their own timeout.
#[must_use]
pub fn test_dht_request_timeout() -> Option<std::time::Duration> {
    #[cfg(feature = "test-catalog-dht")]
    {
        std::env::var(REQUEST_TIMEOUT_VARIABLE)
            .ok()
            .and_then(|text| parse_request_timeout(&text))
    }
    #[cfg(not(feature = "test-catalog-dht"))]
    {
        None
    }
}

#[cfg(any(feature = "test-catalog-dht", test))]
fn parse_request_timeout(text: &str) -> Option<std::time::Duration> {
    let millis: u64 = text.parse().ok()?;
    (millis > 0).then(|| std::time::Duration::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::{parse_request_timeout, test_dht_request_timeout};
    use std::time::Duration;

    #[test]
    fn parse_request_timeout_accepts_positive_milliseconds() {
        assert_eq!(
            parse_request_timeout("250"),
            Some(Duration::from_millis(250))
        );
        assert_eq!(parse_request_timeout(""), None);
        assert_eq!(parse_request_timeout("abc"), None);
        assert_eq!(parse_request_timeout("0"), None);
    }

    #[cfg(not(feature = "test-catalog-dht"))]
    #[test]
    fn a_default_build_ignores_the_request_timeout_variable() {
        std::env::set_var("MODN_TEST_DHT_REQUEST_TIMEOUT_MS", "250");
        assert_eq!(test_dht_request_timeout(), None);
        std::env::remove_var("MODN_TEST_DHT_REQUEST_TIMEOUT_MS");
    }

    #[cfg(feature = "test-catalog-dht")]
    #[test]
    fn a_test_build_reads_the_request_timeout_variable() {
        std::env::set_var("MODN_TEST_DHT_REQUEST_TIMEOUT_MS", "250");
        assert_eq!(test_dht_request_timeout(), Some(Duration::from_millis(250)));
        std::env::remove_var("MODN_TEST_DHT_REQUEST_TIMEOUT_MS");
    }
}
