use super::answers::{ProviderReads, Use};
use super::entry::clean_categories;
use super::names::valid_segment;
use super::transport::{allowed, redirected, ProviderResponse, ProviderTransport};
use super::{
    invalid_answer, PackagePage, Provider, ProviderCategory, ProviderPackage,
    ProviderPackageVersion, ProviderRelease, SearchPage, SearchQuery,
};
use crate::acquisition::{FetchError, SourceBody, SourcePolicy};
use crate::error::{code_of, coded, ErrorCode};
use crate::media::prune_folder;
use crate::progress::OperationControl;
use anyhow::{Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FOLDER: &str = "providers";
const CACHE_LIMIT: u64 = 128 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);
const REDIRECT_LIMIT: usize = 5;
const SEARCH_FRESH: Duration = Duration::from_secs(15 * 60);
const PACKAGE_FRESH: Duration = Duration::from_secs(60 * 60);
const TEXT_LIMIT: usize = 200;
const CATEGORY_LIMIT: usize = 16;
const PAGE_LIMIT: u32 = 10_000;

/// A cleaned provider answer and the age of its oldest part.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Listing<T> {
    /// The answer.
    pub value: T,
    /// The age, when the provider failed and an expired answer stands in.
    pub stale: Option<Duration>,
}

/// Does every read for one [`Provider`], within fixed limits.
pub struct ProviderClient<'a> {
    pub(super) provider: &'a dyn Provider,
    transport: &'a dyn ProviderTransport,
    control: &'a OperationControl,
    pub(super) answers: PathBuf,
    pub(super) images: PathBuf,
    now: Box<dyn Fn() -> Instant + 'a>,
}

impl<'a> ProviderClient<'a> {
    /// A client that stores answers below the archive cache root `cache_root`.
    #[must_use]
    pub fn new(
        provider: &'a dyn Provider,
        transport: &'a dyn ProviderTransport,
        control: &'a OperationControl,
        cache_root: &Path,
    ) -> Self {
        let root = cache_root.join(FOLDER).join(provider.id());
        Self {
            provider,
            transport,
            control,
            answers: root.join("answers"),
            images: root.join("images"),
            now: Box::new(Instant::now),
        }
    }

    #[cfg(test)]
    pub(super) fn with_clock(mut self, now: impl Fn() -> Instant + 'a) -> Self {
        self.now = Box::new(now);
        self
    }

    /// Search one community. A search stays fresh for 15 minutes. The page has
    /// no deprecated and no adult entry unless the query asks for them. A page
    /// after the last one is empty.
    ///
    /// # Errors
    ///
    /// Returns `PROVIDER_UNAVAILABLE` when the provider does not answer and no
    /// answer of the last 7 days is stored, `PROVIDER_ANSWER_INVALID` when Modn
    /// cannot read the answer or the list is gone, `CANCELLED` after a cancel,
    /// and `INVALID_ARGUMENTS` for a query outside the limits.
    pub fn search(&self, query: &SearchQuery) -> Result<Listing<SearchPage>> {
        check_community(&query.community)?;
        check_query(query)?;
        self.listing(Use::Browse(SEARCH_FRESH), |reads| {
            let mut page = match self.provider.search(reads, query) {
                Err(error) if code_of(&error) == Some(ErrorCode::ModNotFound) => {
                    if query.page > 1 {
                        return Ok(SearchPage::new(Vec::new(), false, None));
                    }
                    let detail = "the list of mods is not at its address";
                    return Err(invalid_answer(self.provider.name(), detail));
                }
                answer => answer?,
            };
            page.clean(self.provider)?;
            page.has_more &= query.page < PAGE_LIMIT;
            page.entries.retain(|entry| {
                (query.deprecated || !entry.deprecated) && (query.adult || !entry.adult)
            });
            Ok(page)
        })
    }

    /// Read the categories of one community. They stay fresh for 1 hour.
    ///
    /// # Errors
    ///
    /// As for [`search`](Self::search), and `MOD_NOT_FOUND` when the provider
    /// has no such community.
    pub fn categories(&self, community: &str) -> Result<Listing<Vec<ProviderCategory>>> {
        check_community(community)?;
        self.listing(Use::Browse(PACKAGE_FRESH), |reads| {
            let mut categories = self.provider.categories(reads, community)?;
            clean_categories(&mut categories);
            Ok(categories)
        })
    }

    /// Read the details of one package. They stay fresh for 1 hour.
    ///
    /// # Errors
    ///
    /// As for [`search`](Self::search), and `MOD_NOT_FOUND` when the provider
    /// has no such package.
    pub fn package(
        &self,
        community: &str,
        package: &ProviderPackage,
    ) -> Result<Listing<PackagePage>> {
        check_community(community)?;
        self.listing(Use::Browse(PACKAGE_FRESH), |reads| {
            let mut page = self.provider.package(reads, community, package)?;
            page.clean(self.provider)?;
            self.expect_same(package, &page.entry.package)?;
            Ok(page)
        })
    }

    /// Read what an install of one version needs. This never uses a stored
    /// answer.
    ///
    /// # Errors
    ///
    /// As for [`package`](Self::package), without the stored answers.
    pub fn release(
        &self,
        community: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<ProviderRelease> {
        check_community(community)?;
        let listing = self.listing(Use::Install, |reads| {
            let release = self.provider.release(reads, community, package, version)?;
            release.check(self.provider)?;
            self.expect_same(package, &release.package)?;
            self.expect_same(version, &release.version)?;
            Ok(release)
        })?;
        Ok(listing.value)
    }

    /// Remove the answers and images that were stored longest ago until they
    /// hold at most 128 MiB for this provider.
    ///
    /// # Errors
    ///
    /// Returns an error when a cache folder exists and cannot be read.
    pub fn prune(&self) -> Result<()> {
        prune_folder(&self.answers, CACHE_LIMIT / 2)?;
        prune_folder(&self.images, CACHE_LIMIT / 2)
    }

    fn listing<T>(
        &self,
        usage: Use,
        read: impl Fn(&ProviderReads<'_>) -> Result<T>,
    ) -> Result<Listing<T>> {
        let reads = ProviderReads::new(self, usage);
        let error = match read(&reads) {
            Ok(value) => return Ok(reads.keep(value)),
            Err(error) => error,
        };
        let error = match code_of(&error) {
            Some(ErrorCode::ProviderAnswerInvalid) => error,
            Some(_) => return Err(error),
            None => invalid_answer(self.provider.name(), &format!("{error:#}")),
        };
        reads.forget();
        if matches!(usage, Use::Browse(_)) {
            let older = ProviderReads::new(self, Use::Older);
            if let Ok(value) = read(&older) {
                return Ok(older.keep(value));
            }
        }
        Err(error)
    }

    fn expect_same<T: PartialEq + std::fmt::Display>(&self, asked: &T, answered: &T) -> Result<()> {
        if asked == answered {
            return Ok(());
        }
        Err(invalid_answer(
            self.provider.name(),
            &format!("asked for {asked}, answered {answered}"),
        ))
    }

    pub(super) fn fetch(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let started = (self.now)();
        let body = self.open(url, || {
            let left = self.left(started);
            if left.is_zero() {
                return Err(self.unavailable(&FetchError::Timeout.to_string()));
            }
            Ok(SourcePolicy::new(
                CONNECT_TIMEOUT.min(left / 2),
                IDLE_TIMEOUT.min(left / 2),
                0,
            ))
        })?;
        self.read_body(body.reader, limit, started)
    }

    pub(super) fn open(
        &self,
        url: &str,
        policy: impl Fn() -> Result<SourcePolicy>,
    ) -> Result<SourceBody> {
        let mut url = url.to_owned();
        for _ in 0..=REDIRECT_LIMIT {
            if !allowed(&url, self.provider.hosts()) {
                return Err(self.unavailable("the address is on a host that Modn does not allow"));
            }
            self.checkpoint()?;
            match self.transport.get(&url, &policy()?) {
                Ok(ProviderResponse::Body(body)) => return Ok(body),
                Ok(ProviderResponse::Redirect(location)) => {
                    url = redirected(&url, &location)
                        .ok_or_else(|| self.unavailable("a redirect is not a safe address"))?;
                }
                Err(FetchError::Http(404)) => {
                    return Err(coded(
                        ErrorCode::ModNotFound,
                        format!("{} has no such page", self.provider.name()),
                    ))
                }
                Err(error) => return Err(self.unavailable(&error.to_string())),
            }
        }
        Err(self.unavailable("too many redirects"))
    }

    fn read_body(&self, mut body: Box<dyn Read>, limit: u64, started: Instant) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut buffer = vec![0; 64 * 1024];
        loop {
            self.checkpoint()?;
            if self.left(started) < IDLE_TIMEOUT {
                return Err(self.unavailable(&FetchError::Timeout.to_string()));
            }
            let read = match body.read(&mut buffer) {
                Ok(0) => return Ok(bytes),
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(self.unavailable(&error.to_string())),
            };
            if (bytes.len() + read) as u64 > limit {
                return Err(invalid_answer(
                    self.provider.name(),
                    &format!("it is larger than {limit} bytes"),
                ));
            }
            bytes.extend_from_slice(&buffer[..read]);
        }
    }

    fn left(&self, started: Instant) -> Duration {
        TOTAL_TIMEOUT.saturating_sub((self.now)().duration_since(started))
    }

    /// The [`id`](Provider::id) of its provider.
    #[must_use]
    pub fn provider_id(&self) -> &'static str {
        self.provider.id()
    }

    /// The [`name`](Provider::name) of its provider.
    #[must_use]
    pub fn provider_name(&self) -> &'static str {
        self.provider.name()
    }

    pub(super) fn control(&self) -> &OperationControl {
        self.control
    }

    fn checkpoint(&self) -> Result<()> {
        self.control
            .checkpoint()
            .map_err(|_| coded(ErrorCode::Cancelled, "cancelled"))
    }

    fn unavailable(&self, detail: &str) -> anyhow::Error {
        coded(
            ErrorCode::ProviderUnavailable,
            format!("{} is not available: {detail}", self.provider.name()),
        )
    }
}

fn check_query(query: &SearchQuery) -> Result<()> {
    let problem = if query.text.chars().count() > TEXT_LIMIT {
        format!("the text has more than {TEXT_LIMIT} characters")
    } else if query.text.chars().any(char::is_control) {
        "the text has a control character".to_owned()
    } else if query.categories.len() > CATEGORY_LIMIT {
        format!("the search has more than {CATEGORY_LIMIT} categories")
    } else if !query.categories.iter().all(|id| valid_segment(id)) {
        "a category ID is not valid".to_owned()
    } else if !(1..=PAGE_LIMIT).contains(&query.page) {
        format!("the page is not from 1 to {PAGE_LIMIT}")
    } else {
        return Ok(());
    };
    Err(coded(ErrorCode::InvalidArguments, problem))
}

fn check_community(community: &str) -> Result<()> {
    crate::game_modules::valid_provider_community(community)
        .then_some(())
        .with_context(|| format!("invalid provider community {community:?}"))
}
