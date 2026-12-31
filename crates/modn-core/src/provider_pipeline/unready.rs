use crate::error::ErrorCode;
use crate::providers::ProviderDependency;
use crate::transactions::CatalogReference;
use serde::Serialize;
use std::fmt;

/// Why Modn does not use or fetch a needed package by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
#[non_exhaustive]
pub enum UnreadyReason {
    /// Files of the installed package are missing or changed.
    Damaged {
        /// Managed package ID.
        id: String,
    },
    /// The installed version is too low.
    Older {
        /// The installed version.
        installed: String,
        /// The bucket mod, when the package came from a bucket.
        #[serde(skip_serializing_if = "Option::is_none")]
        catalog: Option<CatalogReference>,
    },
    /// A trusted bucket has the package, and it is not installed.
    InBucket {
        /// The bucket mod.
        catalog: CatalogReference,
    },
}

/// A needed package that the user must handle before the install.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct UnreadyNeed {
    /// Package name on the provider.
    pub package: String,
    /// Lowest version that satisfies the need.
    pub version: String,
    /// What is wrong with it.
    #[serde(flatten)]
    pub reason: UnreadyReason,
}

impl UnreadyNeed {
    pub(super) fn new(need: &ProviderDependency, reason: UnreadyReason) -> Self {
        Self {
            package: need.package.to_string(),
            version: need.version.to_string(),
            reason,
        }
    }

    /// The stable code of this refusal.
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        ErrorCode::DependencyMissing
    }
}

impl fmt::Display for UnreadyNeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            package, version, ..
        } = self;
        match &self.reason {
            UnreadyReason::Damaged { id } => write!(
                f,
                "{package} is installed, but its files are missing or changed; repair {id} first"
            ),
            UnreadyReason::Older { installed, .. } => write!(
                f,
                "{package} {version} or later is needed, and {installed} is installed; update it first"
            ),
            UnreadyReason::InBucket { catalog } => write!(
                f,
                "{package} is needed, and the bucket {} has it as {}; run 'modn install {catalog}' first",
                catalog.bucket, catalog.mod_id
            ),
        }
    }
}

impl std::error::Error for UnreadyNeed {}
