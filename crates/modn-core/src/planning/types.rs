use crate::archive::Inspection;
use crate::manager_roots::ManagerRoots;
use crate::state::Store;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

/// Proposed metadata-only file operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PlannedFile {
    /// Entry path inside the archive.
    pub source: String,
    /// Game-relative destination path.
    pub destination: String,
    /// Declared uncompressed size.
    pub bytes: u64,
    /// Recognized mod layout category.
    pub kind: String,
    /// Exclusive, newly created subdirectory owned as a unit, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_directory: Option<String>,
    /// Installation root that contains the destination: `game` or `content`.
    pub root: String,
}

/// Blocker that prevents a proposed installation.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PlanIssue {
    /// Stable machine-readable issue code.
    pub code: String,
    pub message: String,
    /// Exact game-relative tool executable path that explicit approval can clear, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
}

/// Whether a proposal may be submitted for approved installation.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum PlanStatus {
    /// No blockers; still requires explicit approval.
    Reviewable,
    Blocked,
}

impl fmt::Display for PlanStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Reviewable => "reviewable",
            Self::Blocked => "blocked",
        })
    }
}

/// Read-only installation proposal; not write authorization.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InstallPlan {
    pub archive_blake3: String,
    pub game_installation: PathBuf,
    pub status: PlanStatus,
    /// True: file contents have not been verified.
    pub metadata_only: bool,
    pub operations: Vec<PlannedFile>,
    pub blockers: Vec<PlanIssue>,
    /// Generated outputs intentionally omitted from installation and future ownership.
    pub skipped_generated_files: Vec<String>,
    /// Canonical appdata base, when the module declares a content root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_base: Option<PathBuf>,
    /// Validated content root, when the module declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_root: Option<PathBuf>,
    /// Settings files that stay as they are on the disk, because they belong to the player.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept_settings: Vec<String>,
    /// Game folders whose files the player or the game may change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings_folders: Vec<String>,
    /// Managed destinations this plan replaces, one per shared file.
    pub overrides: Vec<crate::transactions::claim::PlanOverride>,
}

impl InstallPlan {
    /// The blockers as text to append to an error, or an empty string.
    #[must_use]
    pub fn blocker_details(&self) -> String {
        if self.blockers.is_empty() {
            return String::new();
        }
        let blockers: Vec<String> = self
            .blockers
            .iter()
            .map(|blocker| format!("{}: {}", blocker.code, blocker.message))
            .collect();
        format!(": {}", blockers.join("; "))
    }
}

/// Whether a preview installs a new release, replaces an installed one, or
/// previews manual files for adoption.
#[non_exhaustive]
pub enum PreviewMode<'a> {
    /// Preview a new installation.
    Install,
    /// Preview individual manual files selected by the current game module.
    /// Existing targets are allowed only for adoption. Contents remain
    /// unverified. No directory or unknown descendant becomes an ownership claim.
    Adoption,
    /// Preview an update that replaces `replaced`.
    Update {
        /// Game-relative files and exclusive folders of the installed release.
        replaced: &'a [String],
        /// Package `replaced` belongs to, so its own claims stay owned by it.
        replaced_package: Option<&'a str>,
    },
}

/// Typed inputs for one archive preview. The defaults preview a new
/// installation without a store, an appdata base, or approved executables.
#[non_exhaustive]
pub struct PlanRequest<'a> {
    pub(crate) roots: &'a ManagerRoots,
    pub(crate) game_id: &'a str,
    pub(crate) game: &'a Path,
    pub(crate) archive: &'a Path,
    pub(crate) mode: PreviewMode<'a>,
    pub(crate) store: Option<&'a Store>,
    pub(crate) settings_store: Option<&'a Store>,
    pub(crate) appdata: Option<&'a Path>,
    pub(crate) approved: &'a [String],
}

impl<'a> PlanRequest<'a> {
    /// Start a preview of `archive` as a new installation.
    #[must_use]
    pub fn new(
        roots: &'a ManagerRoots,
        game_id: &'a str,
        game: &'a Path,
        archive: &'a Path,
    ) -> Self {
        Self {
            roots,
            game_id,
            game,
            archive,
            mode: PreviewMode::Install,
            store: None,
            settings_store: None,
            appdata: None,
            approved: &[],
        }
    }

    /// Set whether the preview installs, updates, or adopts.
    #[must_use]
    pub fn with_mode(mut self, mode: PreviewMode<'a>) -> Self {
        self.mode = mode;
        self
    }

    /// Name the active profile's store, so the plan lists the managed
    /// destinations it would take from a lower-priority package in
    /// `overrides`. Reading claims never writes.
    #[must_use]
    pub fn with_store(mut self, store: Option<&'a Store>) -> Self {
        self.store = store;
        self
    }

    /// Name a store that tells only which settings files Modn manages.
    ///
    /// Use it for a preview without [`Self::with_store`]. A settings file on
    /// the disk that no store knows counts as the file of the player.
    #[must_use]
    pub fn with_settings_store(mut self, store: Option<&'a Store>) -> Self {
        self.settings_store = store;
        self
    }

    /// Name an explicit appdata base for content roots.
    #[must_use]
    pub fn with_appdata(mut self, appdata: Option<&'a Path>) -> Self {
        self.appdata = appdata;
        self
    }

    /// Name the trusted per-destination tool-executable permissions.
    #[must_use]
    pub fn with_approved(mut self, approved: &'a [String]) -> Self {
        self.approved = approved;
        self
    }
}

/// Typed inputs for resolving one inspected archive into a plan.
#[non_exhaustive]
pub struct ResolveRequest<'a> {
    pub(crate) roots: &'a ManagerRoots,
    pub(crate) game_id: &'a str,
    pub(crate) inspection: &'a Inspection,
    pub(crate) game: &'a Path,
    pub(crate) store: Option<&'a Store>,
    pub(crate) settings_store: Option<&'a Store>,
    pub(crate) appdata: Option<&'a Path>,
    pub(crate) approved: &'a [String],
    pub(crate) replaced: &'a [String],
    pub(crate) replaced_package: Option<&'a str>,
}

impl<'a> ResolveRequest<'a> {
    /// Start resolving `inspection` with no store, appdata base, approved
    /// executables, or replaced paths.
    #[must_use]
    pub fn new(
        roots: &'a ManagerRoots,
        game_id: &'a str,
        inspection: &'a Inspection,
        game: &'a Path,
    ) -> Self {
        Self {
            roots,
            game_id,
            inspection,
            game,
            store: None,
            settings_store: None,
            appdata: None,
            approved: &[],
            replaced: &[],
            replaced_package: None,
        }
    }

    /// Name the store whose managed claims this plan is checked against.
    #[must_use]
    pub fn with_store(mut self, store: Option<&'a Store>) -> Self {
        self.store = store;
        self
    }

    /// Name an explicit appdata base for content roots.
    #[must_use]
    pub fn with_appdata(mut self, appdata: Option<&'a Path>) -> Self {
        self.appdata = appdata;
        self
    }

    /// Name the trusted per-destination tool-executable permissions.
    #[must_use]
    pub fn with_approved(mut self, approved: &'a [String]) -> Self {
        self.approved = approved;
        self
    }

    /// Name the game-relative paths of the installed release being replaced
    /// and the package they belong to.
    #[must_use]
    pub fn with_replaced(
        mut self,
        replaced: &'a [String],
        replaced_package: Option<&'a str>,
    ) -> Self {
        self.replaced = replaced;
        self.replaced_package = replaced_package;
        self
    }
}
