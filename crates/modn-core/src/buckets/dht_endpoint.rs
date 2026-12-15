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
#[must_use]
pub fn test_dht_request_timeout() -> Option<std::time::Duration> {
    #[cfg(feature = "test-catalog-dht")]
    {
        std::env::var(REQUEST_TIMEOUT_VARIABLE)
            .ok()
            .and_then(|text| text.parse().ok())
            .map(std::time::Duration::from_millis)
    }
    #[cfg(not(feature = "test-catalog-dht"))]
    {
        None
    }
}
