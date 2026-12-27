mod engine;
mod facts;
mod forbidden_var;
mod lightning;
mod media;
mod overlay;
mod props;
mod selector;
mod token_range;
mod value;

use super::problem::ThemeProblem;

/// Check and canonicalise one theme stylesheet.
///
/// The stylesheet must stay inside theme API v1 as described in
/// the Game Themes wiki page. The returned canonical text is the text the application
/// will apply, and in that text every allowed `url()` is
/// `url(assets/<path>)`.
///
/// `file` is the stylesheet path relative to the theme directory. A problem
/// may leave `path` empty; the caller fills in the stylesheet file name. The
/// returned [`CheckedCss`] lists every referenced asset as `assets/<path>` so
/// the loader can confirm that each file exists.
///
/// # Errors
///
/// Returns every rule violation in source order, or one syntax problem when
/// the stylesheet does not parse.
pub fn check_stylesheet(file: &str, css: &str) -> Result<CheckedCss, Vec<ThemeProblem>> {
    lightning::check(file, css)
}

/// One canonical stylesheet and the assets it references.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedCss {
    /// Canonical CSS text that the application may apply.
    pub text: String,
    /// Every referenced asset path, each in the form `assets/<path>`.
    pub asset_urls: Vec<String>,
}

impl CheckedCss {
    /// Create a checked stylesheet from canonical text and its asset paths.
    #[must_use]
    pub fn new(text: impl Into<String>, asset_urls: Vec<String>) -> Self {
        Self {
            text: text.into(),
            asset_urls,
        }
    }
}
