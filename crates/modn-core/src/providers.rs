//! Browse online mod sites behind one bounded client.
//!
//! A provider entry is unreviewed: no bucket maintainer signed it. A provider
//! only builds URLs and parses answers. [`ProviderClient`] does every read for
//! it, limits the host, size and time, stores answers in the cache and cleans
//! the text that a front end shows.

mod answers;
mod catalog_match;
mod client;
mod entry;
mod image;
mod names;
mod text;
mod transport;

pub use answers::ProviderReads;
pub use catalog_match::cataloged_packages;
pub use client::{Listing, ProviderClient};
pub use entry::{
    PackagePage, ProviderDependency, ProviderEntry, ProviderRelease, ProviderVersion, SearchPage,
    SearchQuery, SortOrder, DEPENDENCY_LIMIT, ENTRY_LIMIT, VERSION_LIMIT,
};
pub use image::ProviderImage;
pub use names::{ProviderPackage, ProviderPackageVersion};
pub use transport::{ProviderResponse, ProviderTransport};

use crate::error::{coded, ErrorCode};
use anyhow::Result;

/// The words that every front end shows beside a provider entry.
pub const NOT_REVIEWED: &str = "Not reviewed by Modn";

const DETAIL_LIMIT: usize = 300;

/// One online mod site.
///
/// An implementation has no network, cache or file access of its own. It reads
/// through [`ProviderReads`] only.
pub trait Provider {
    /// Stable lowercase id, such as `thunderstore`. It names the cache folder
    /// and the key in a game module's `providers` object.
    fn id(&self) -> &'static str;

    /// The name that a front end shows, such as `Thunderstore`.
    fn name(&self) -> &'static str;

    /// The exact hosts that Modn may contact or link to for this provider.
    fn hosts(&self) -> &'static [&'static str];

    /// Search one community.
    ///
    /// # Errors
    ///
    /// Returns the error of a failed read, or [`invalid_answer`] for an answer
    /// with another shape.
    fn search(&self, reads: &ProviderReads<'_>, query: &SearchQuery) -> Result<SearchPage>;

    /// Read the details and versions of one package.
    ///
    /// # Errors
    ///
    /// As for [`search`](Self::search).
    fn package(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
    ) -> Result<PackagePage>;

    /// Read what an install of one exact version needs.
    ///
    /// # Errors
    ///
    /// As for [`search`](Self::search).
    fn release(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<ProviderRelease>;

    /// The package that `url` names on this provider, for its package pages
    /// and its downloads.
    fn package_of_url(&self, url: &str) -> Option<ProviderPackage>;
}

/// The error for a provider answer that does not have the expected shape.
#[must_use]
pub fn invalid_answer(provider: &str, detail: &str) -> anyhow::Error {
    coded(
        ErrorCode::ProviderAnswerInvalid,
        format!(
            "{provider} sent an answer that Modn cannot read: {}",
            text::line(detail, DETAIL_LIMIT)
        ),
    )
}

#[cfg(test)]
mod contract;
#[cfg(test)]
mod tests;
