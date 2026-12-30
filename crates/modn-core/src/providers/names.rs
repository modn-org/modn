use super::text::line;
use crate::buckets::VersionReq;
use anyhow::{bail, Result};
use serde::Serialize;
use std::fmt;

const PACKAGE_LIMIT: usize = 200;
const VERSION_LIMIT: usize = 64;
const SHOWN_LIMIT: usize = 80;

/// The name of one package on its provider, such as `denikson/BepInExPack`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct ProviderPackage(String);

impl ProviderPackage {
    /// Check a package name.
    ///
    /// # Errors
    ///
    /// Returns an error unless the name is made of segments of ASCII letters,
    /// digits, `-`, `_` and `.`, joined by `/`, with no `.` or `..` segment.
    pub fn new(value: &str) -> Result<Self> {
        if value.len() > PACKAGE_LIMIT || !value.split('/').all(valid_segment) {
            bail!("invalid provider package {:?}", line(value, SHOWN_LIMIT));
        }
        Ok(Self(value.to_owned()))
    }

    /// The name as the provider writes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderPackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One exact version of a provider package.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct ProviderPackageVersion(String);

impl ProviderPackageVersion {
    /// Check a version.
    ///
    /// # Errors
    ///
    /// Returns an error unless the version is made of ASCII letters, digits,
    /// `-`, `_`, `+` and `.`, and is not `.` or `..`.
    pub fn new(value: &str) -> Result<Self> {
        if value.len() > VERSION_LIMIT || !valid_segment(&value.replace('+', "-")) {
            bail!("invalid provider version {:?}", line(value, SHOWN_LIMIT));
        }
        Ok(Self(value.to_owned()))
    }

    /// The version as the provider writes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this version is lower than `other`.
    ///
    /// # Errors
    ///
    /// Returns an error when one of them is not a dotted number.
    pub fn is_older_than(&self, other: &Self) -> Result<bool> {
        VersionReq::parse(&format!("<{other}"))?.matches(&self.0)
    }
}

impl fmt::Display for ProviderPackageVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub(super) fn valid_segment(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
