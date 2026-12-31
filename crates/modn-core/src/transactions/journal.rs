use crate::error::{coded, ErrorCode};
use crate::state::{RootKind, Store};
use anyhow::{bail, Context, Result};
use fs2::FileExt;
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

mod rows;

pub(crate) use rows::{close, open, NewJournal};
pub(super) use rows::{mark_committed, record_files, record_replaced, ReplacedFile};

/// Installed package and its manager-owned file manifest.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct ManagedPackage {
    pub id: String,
    pub pinned: bool,
    pub game_installation: PathBuf,
    pub archive_blake3: String,
    /// Exact owned files installed through the recorded source ZIP.
    pub files: Vec<OwnedFile>,
    /// Exclusive game-relative directory roots, owned in their entirety.
    pub directories: Vec<String>,
    /// Catalog identity, when the package was installed from a bucket.
    pub catalog: Option<super::CatalogReference>,
    /// Nexus Mods origin, when the package was installed directly from an `nxm://` link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nexus: Option<super::NexusProvenance>,
    /// Online provider origin, when the package was installed from one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<super::ProviderProvenance>,
    /// Catalog mod ID, or the standalone archive stem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    /// Release version, when recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Release source descriptor, when recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<crate::buckets::PackageSource>,
    /// Declared catalog data recorded with this package.
    #[serde(skip)]
    pub declarations: Option<super::catalog::ReleaseDeclarations>,
}

impl ManagedPackage {
    /// The files and the exclusive folders that this package owns.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        let files = self.files.iter().map(|file| file.destination.clone());
        files.chain(self.directories.iter().cloned()).collect()
    }

    pub(crate) fn ensure_unpinned(&self) -> Result<()> {
        if !self.pinned {
            return Ok(());
        }
        let id = &self.id;
        Err(coded(
            ErrorCode::PackagePinned,
            format!("managed package {id} is pinned; run `modn unpin {id}` to update it"),
        ))
    }
}

/// Manifest record for a file owned by a managed package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OwnedFile {
    /// Installation root that contains the destination: `game` or `content`.
    pub root: String,
    /// Root-relative destination path.
    pub destination: String,
    /// Verified installed BLAKE3 digest.
    pub blake3: String,
    /// Verified installed file size.
    pub bytes: u64,
}

#[derive(Clone)]
pub(super) struct JournalFile {
    pub(super) ordinal: usize,
    pub(super) root: RootKind,
    pub(super) destination: String,
    pub(super) archive_entry: String,
    pub(super) blake3: String,
    pub(super) bytes: u64,
}

pub(super) struct JournalDirectory {
    pub(super) root: RootKind,
    pub(super) path: String,
    pub(super) identity: Option<String>,
}

#[derive(Clone)]
pub(super) struct Roots {
    pub(super) game: PathBuf,
    pub(super) content: Option<PathBuf>,
}

impl Roots {
    pub(super) fn path(&self, root: RootKind) -> Result<&Path> {
        match root {
            RootKind::Game => Ok(&self.game),
            RootKind::Content => self
                .content
                .as_deref()
                .context("installation has no content root"),
        }
    }

    pub(super) fn target(&self, root: RootKind, relative: &str) -> Result<PathBuf> {
        target_path(self.path(root)?, relative)
    }
}

pub(crate) struct Journal {
    pub(crate) id: String,
    pub(super) action: String,
    pub(super) status: String,
    pub(crate) game: PathBuf,
    pub(super) files: Vec<JournalFile>,
    pub(super) directories: Vec<JournalDirectory>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JournalAction {
    Install,
    Uninstall,
    Cleanup,
    ProfileToggle,
    ProfileApply,
    ProfileSwitch,
    Deploy,
    DeployRestore,
}

impl JournalAction {
    fn parse(label: &str) -> Option<Self> {
        match label {
            "install" => Some(Self::Install),
            "uninstall" => Some(Self::Uninstall),
            "cleanup" => Some(Self::Cleanup),
            "profile_toggle" => Some(Self::ProfileToggle),
            "profile_apply" => Some(Self::ProfileApply),
            "profile-switch" => Some(Self::ProfileSwitch),
            "deploy" => Some(Self::Deploy),
            "deploy_restore" => Some(Self::DeployRestore),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Uninstall => "uninstall",
            Self::Cleanup => "cleanup",
            Self::ProfileToggle => "profile_toggle",
            Self::ProfileApply => "profile_apply",
            Self::ProfileSwitch => "profile-switch",
            Self::Deploy => "deploy",
            Self::DeployRestore => "deploy_restore",
        }
    }

    fn allows(self, status: JournalStatus) -> bool {
        match self {
            Self::Deploy | Self::DeployRestore => status == JournalStatus::Pending,
            Self::Install => true,
            Self::Uninstall
            | Self::Cleanup
            | Self::ProfileToggle
            | Self::ProfileApply
            | Self::ProfileSwitch => {
                matches!(status, JournalStatus::Pending | JournalStatus::Committed)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JournalStatus {
    Staging,
    Pending,
    Committed,
}

impl JournalStatus {
    fn parse(label: &str) -> Option<Self> {
        match label {
            "staging" => Some(Self::Staging),
            "pending" => Some(Self::Pending),
            "committed" => Some(Self::Committed),
            _ => None,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Staging => "staging",
            Self::Pending => "pending",
            Self::Committed => "committed",
        }
    }
}

pub(super) fn parse_state(action: &str, status: &str) -> Result<(JournalAction, JournalStatus)> {
    let action = JournalAction::parse(action)
        .with_context(|| format!("unknown journal action {action:?}"))?;
    let status = JournalStatus::parse(status)
        .with_context(|| format!("unknown journal status {status:?}"))?;
    if !action.allows(status) {
        bail!(
            "unknown transaction state: {} {}",
            action.label(),
            status.label()
        );
    }
    Ok((action, status))
}

pub(super) fn parse_root_kind(label: &str) -> Result<RootKind> {
    RootKind::from_label(label).with_context(|| format!("unknown journal root {label:?}"))
}

pub(super) fn digest(path: &Path) -> Result<String> {
    let mut reader = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    io::copy(&mut reader, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
}

pub(super) fn lock_file(store: &Store) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(store.state_root.join(".transactions.lock"))?)
}

pub(crate) fn lock_transactions(store: &Store) -> Result<File> {
    let lock = lock_file(store)?;
    lock.lock_exclusive()
        .context("cannot acquire exclusive transaction lock")?;
    Ok(lock)
}

pub(crate) fn lock_store(store: &Store) -> Result<File> {
    let lock = lock_transactions(store)?;
    store.release_changed_settings()?;
    Ok(lock)
}
pub(crate) fn target_path(game: &Path, relative: &str) -> Result<PathBuf> {
    let canonical = game.canonicalize()?;
    let mut current = canonical.clone();
    let parts: Vec<_> = relative.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(['\\', ':']))
    {
        bail!("invalid destination path: {relative}");
    }
    for part in &parts[..parts.len() - 1] {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => bail!("linked or non-directory ancestor: {}", current.display()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(canonical.join(relative)),
            Err(e) => return Err(e.into()),
        }
        if !current.canonicalize()?.starts_with(&canonical) {
            bail!("destination escapes game root");
        }
    }
    let target = canonical.join(relative);
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            bail!("linked destination: {}", target.display());
        }
    }
    Ok(target)
}

pub(super) fn temp_path(target: &Path, id: &str, n: usize) -> Result<PathBuf> {
    Ok(target
        .parent()
        .context("target has no parent")?
        .join(format!(".modn-txn-{id}-{n}.tmp")))
}

pub(super) fn backup_path(target: &Path, id: &str, n: usize) -> Result<PathBuf> {
    Ok(target
        .parent()
        .context("target has no parent")?
        .join(format!(".modn-txn-{id}-{n}.old")))
}

pub(super) fn restore_path(target: &Path, id: &str, n: usize) -> Result<PathBuf> {
    Ok(target
        .parent()
        .context("target has no parent")?
        .join(format!(".modn-txn-{id}-{n}.restore")))
}

impl Store {
    pub(crate) fn ensure_no_pending(&self) -> Result<()> {
        self.ensure_pending_only(None)
    }

    pub(crate) fn has_unfinished(&self) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM pending_transactions)
                 OR EXISTS(SELECT 1 FROM pending_stacks)",
            [],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn ensure_idle(&self) -> Result<()> {
        self.ensure_no_pending()?;
        let stacks: i64 =
            self.connection
                .query_row("SELECT COUNT(*) FROM pending_stacks", [], |row| row.get(0))?;
        if stacks > 0 {
            return Err(coded(
                ErrorCode::PendingTransaction,
                "unfinished installation stack detected; run 'modn recover' before another write",
            ));
        }
        Ok(())
    }

    pub(super) fn ensure_pending_only(&self, allowed: Option<&str>) -> Result<()> {
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM pending_transactions WHERE id IS NOT ?1",
            [allowed],
            |row| row.get(0),
        )?;
        if count > 0 {
            return Err(coded(
                ErrorCode::PendingTransaction,
                "unfinished transaction detected; run 'modn recover' before another write",
            ));
        }
        Ok(())
    }
}
