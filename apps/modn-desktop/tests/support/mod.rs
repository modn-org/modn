// Shared Windows-only application modules for the desktop command tests.

#[expect(
    dead_code,
    reason = "The command tests reuse the application backend without invoking its process-global argument parser"
)]
#[cfg(windows)]
#[path = "../../src/backend.rs"]
pub(crate) mod backend;

#[expect(
    dead_code,
    reason = "The command tests include the command error, busy guard and blocking runner, not every command-layer item"
)]
#[cfg(windows)]
// The path names an existing directory, so rustfmt on Linux can resolve it.
#[path = "../../src/app"]
pub(crate) mod app {
    pub(crate) mod appearance;
    pub(crate) mod blocking;
    pub(crate) mod error;
    pub(crate) mod media;
    pub(crate) mod nxm_links;
    pub(crate) mod state;
    pub(crate) mod theme_diagnostics;
}
