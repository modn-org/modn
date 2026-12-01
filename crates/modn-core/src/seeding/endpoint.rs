//! Test hooks of `modn serve`.
//!
//! Only a build with the `test-seed` feature reads `MODN_TEST_SEED_STOP_FILE`,
//! so a test can stop a seeder the way a signal does on any platform, and
//! `MODN_TEST_SEED_REFRESH_MS`, so a test can watch a refresh. Release builds
//! never read them.

use std::time::Duration;

/// How often a running seeder announces its archives again.
const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[cfg(feature = "test-seed")]
fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Whether a test asked the running seeder to stop. Release builds always
/// return `false`.
#[must_use]
pub fn seed_stop_requested() -> bool {
    #[cfg(feature = "test-seed")]
    {
        variable("MODN_TEST_SEED_STOP_FILE")
            .is_some_and(|path| std::path::Path::new(&path).exists())
    }
    #[cfg(not(feature = "test-seed"))]
    {
        false
    }
}

/// How often a running seeder announces its archives again.
#[must_use]
pub fn seed_refresh_interval() -> Duration {
    #[cfg(feature = "test-seed")]
    if let Some(millis) = variable("MODN_TEST_SEED_REFRESH_MS").and_then(|text| text.parse().ok()) {
        return Duration::from_millis(millis);
    }
    REFRESH_INTERVAL
}
