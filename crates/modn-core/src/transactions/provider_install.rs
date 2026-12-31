use super::catalog::{CatalogReference, ReleaseDeclarations};
use super::{NativeInjectorPolicy, ProviderProvenance};
use crate::buckets::{PackageSource, VersionReq};
use crate::error::{coded, ErrorCode};
use crate::history::HistoryRelease;
use crate::integrity::{package_intact, usable_content_root};
use crate::providers::{ProviderPackage, ProviderPackageVersion};
use crate::state::Store;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One package that a provider package needs, with its lowest version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProviderNeed {
    /// Package name on the same provider.
    pub package: String,
    /// Lowest version that satisfies the need.
    pub version: String,
    /// The bucket mod that carries the package and satisfies the need too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CatalogReference>,
}

impl ProviderNeed {
    /// Need `version` or a later version of `package`.
    #[must_use]
    pub fn new(
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
        catalog: Option<CatalogReference>,
    ) -> Self {
        Self {
            package: package.to_string(),
            version: version.to_string(),
            catalog,
        }
    }

    /// The need as a version requirement, such as `>=1.31.0`.
    #[must_use]
    pub fn requirement(&self) -> String {
        format!(">={}", self.version)
    }

    /// Whether `version` is high enough. An unknown version and one that
    /// cannot be compared count as high enough.
    #[must_use]
    pub fn accepts(&self, version: Option<&str>) -> bool {
        let Some(version) = version else {
            return true;
        };
        VersionReq::parse(&self.requirement())
            .and_then(|lowest| lowest.matches(version))
            .unwrap_or(true)
    }
}

/// What one game installation has for a [`ProviderNeed`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProviderNeedState {
    /// The intact managed package with this ID.
    Ready(String),
    /// The managed package with this ID has missing or changed files.
    Damaged(String),
    /// A managed package that is too old.
    Older {
        /// The installed version.
        version: String,
        /// The bucket mod, when the package came from a bucket.
        catalog: Option<CatalogReference>,
    },
    /// No managed package.
    Missing,
}

/// Everything that an install records for one provider package.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProviderInstall {
    /// Provider, package and exact version.
    pub origin: ProviderProvenance,
    /// Address that serves the archive again.
    pub download_url: String,
    /// Packages that must be managed and intact in the same installation.
    pub needs: Vec<ProviderNeed>,
    /// True when the package places a native library that the game can load.
    pub native_injector: bool,
}

impl ProviderInstall {
    /// Record `origin`, whose archive comes from `download_url`.
    #[must_use]
    pub fn new(origin: ProviderProvenance, download_url: String, needs: Vec<ProviderNeed>) -> Self {
        Self {
            origin,
            download_url,
            needs,
            native_injector: false,
        }
    }

    /// Mark whether the package places a native library.
    #[must_use]
    pub fn with_native_injector(mut self, native_injector: bool) -> Self {
        self.native_injector = native_injector;
        self
    }

    /// The install that a history record describes, or `None` for a release
    /// that no provider served.
    #[must_use]
    pub fn of_release(release: &HistoryRelease) -> Option<Self> {
        let origin = release.provider.clone()?;
        let Some(PackageSource::Https { url }) = &release.source else {
            return None;
        };
        let declared = release.declarations.as_ref();
        Some(Self {
            origin,
            download_url: url.clone(),
            needs: declared.map_or_else(Vec::new, |declared| declared.provider_needs.clone()),
            native_injector: declared.is_some_and(|declared| declared.native_injector),
        })
    }

    /// Refuse this package under `policy` when it places a native library.
    ///
    /// # Errors
    ///
    /// Returns [`super::NativeInjectorNotAllowed`] without the user's opt-in.
    pub fn ensure_native_injector_allowed(&self, policy: NativeInjectorPolicy) -> Result<()> {
        policy.check(&self.origin.package, self.native_injector)
    }

    pub(crate) fn source(&self) -> PackageSource {
        PackageSource::Https {
            url: self.download_url.clone(),
        }
    }

    pub(crate) fn declarations(&self) -> ReleaseDeclarations {
        ReleaseDeclarations {
            native_injector: self.native_injector,
            provider_needs: self.needs.clone(),
            ..ReleaseDeclarations::default()
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        self.origin.validate()?;
        for need in &self.needs {
            ProviderPackage::new(&need.package).context("invalid provider requirement")?;
            ProviderPackageVersion::new(&need.version).context("invalid provider requirement")?;
        }
        Ok(())
    }
}

impl Store {
    /// Report what `game` has for `need` of a package of `provider`.
    ///
    /// A package of the provider or the bucket mod that carries it counts. Only
    /// a version that is known to be lower is too old. This read does not lock;
    /// an install repeats it under the transaction lock.
    ///
    /// # Errors
    ///
    /// Returns an error when manager state or the game cannot be read.
    pub fn provider_need_state(
        &self,
        game: &Path,
        provider: &str,
        need: &ProviderNeed,
    ) -> Result<ProviderNeedState> {
        let game = self.transaction_root(game)?;
        let found = self.installed(&game)?.into_iter().find(|package| {
            let provided = package.provider.as_ref().is_some_and(|origin| {
                origin.provider == provider && origin.package == need.package
            });
            provided || (need.catalog.is_some() && package.catalog == need.catalog)
        });
        let Some(package) = found else {
            return Ok(ProviderNeedState::Missing);
        };
        let content = usable_content_root(self, &game)?;
        if !package_intact(self, &game, content.as_deref(), &package) {
            return Ok(ProviderNeedState::Damaged(package.id));
        }
        Ok(match package.version {
            Some(version) if !need.accepts(Some(&version)) => ProviderNeedState::Older {
                version,
                catalog: package.catalog,
            },
            _ => ProviderNeedState::Ready(package.id),
        })
    }

    /// The archive digest that Modn recorded when it first installed this exact
    /// version, in any game, or `None` when it never did.
    ///
    /// The provider publishes no digest, so a later download must have it.
    ///
    /// # Errors
    ///
    /// Returns an error when manager state cannot be read.
    pub fn provider_archive_pin(&self, origin: &ProviderProvenance) -> Result<Option<String>> {
        let recorded = self
            .history(None)?
            .into_iter()
            .rev()
            .flat_map(|operation| operation.packages)
            .flat_map(|package| [package.release_before, package.release_after])
            .flatten()
            .find(|release| release.provider.as_ref() == Some(origin))
            .and_then(|release| release.archive_blake3);
        Ok(recorded.map(|pin| pin.strip_prefix("blake3:").unwrap_or(&pin).to_owned()))
    }

    pub(super) fn ready_provider_needs(
        &self,
        game: &Path,
        install: &ProviderInstall,
        replaced: Option<&str>,
    ) -> Result<Vec<String>> {
        let origin = &install.origin;
        let itself = self
            .installed(game)?
            .into_iter()
            .filter(|package| replaced != Some(package.id.as_str()))
            .filter_map(|package| package.provider)
            .find(|other| other.same_package(origin));
        if let Some(installed) = itself {
            return Err(coded(
                ErrorCode::AlreadyInstalled,
                format!(
                    "{} {} is already installed; uninstall it before installing it again",
                    installed.package, installed.version
                ),
            ));
        }
        let mut ids = Vec::new();
        for need in &install.needs {
            match self.provider_need_state(game, &origin.provider, need)? {
                ProviderNeedState::Ready(id) => ids.push(id),
                ProviderNeedState::Damaged(_)
                | ProviderNeedState::Older { .. }
                | ProviderNeedState::Missing => {
                    return Err(coded(
                        ErrorCode::DependencyMissing,
                        format!(
                            "{} needs {} {} or later, installed and intact; install or restore it first",
                            origin.package, need.package, need.version
                        ),
                    ))
                }
            }
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    }
}
