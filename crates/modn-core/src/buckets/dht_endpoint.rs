#[cfg(feature = "test-catalog-dht")]
const BOOTSTRAP_VARIABLE: &str = "MODN_TEST_DHT_BOOTSTRAP";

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
