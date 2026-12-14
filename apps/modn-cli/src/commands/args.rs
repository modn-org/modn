use crate::nxm::NxmLink;
use clap::Args;
use std::path::PathBuf;

/// Options shared by catalog and standalone archive installation.
#[derive(Args)]
pub(crate) struct InstallArgs {
    /// Mod ID, qualified bucket reference, archive path, or a direct
    /// `nxm://` Nexus link. A direct link may omit the grant query for a
    /// Premium account.
    pub(crate) target: String,
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
    /// Manually acquired archive for a cataloged mod or a missing dependency.
    /// Repeat for each archive; Modn matches each one to its release by BLAKE3 digest.
    #[arg(long, value_name = "ARCHIVE")]
    pub(crate) file: Vec<PathBuf>,
    /// Nexus "Mod Manager Download" link for a free Nexus account. The link
    /// expires quickly and may remain in your shell history.
    #[arg(long, value_name = "LINK")]
    pub(crate) nxm: Vec<String>,
    #[arg(
        long,
        help = "Confirm writing files into the game",
        conflicts_with = "dry_run"
    )]
    pub(crate) yes: bool,
    #[arg(
        long,
        help = "Preview operations without writing game files",
        conflicts_with = "yes"
    )]
    pub(crate) dry_run: bool,
    /// Download `https` archives again instead of using verified cache entries.
    #[arg(long)]
    pub(crate) no_cache: bool,
    /// With --dry-run, download missing `https` archives into the verified
    /// cache, so the preview can list their files. A direct `nxm://` target
    /// needs this flag to preview. Game files stay unchanged.
    #[arg(long)]
    pub(crate) download: bool,
    /// Independently authorize one exact game-relative tool executable in the archive.
    #[arg(long = "allow-executable", value_name = "GAME_RELATIVE_PATH")]
    pub(crate) allow_executable: Vec<String>,
    /// Manage a package whose manifest marks it as a native injector.
    #[arg(long)]
    pub(crate) allow_native_injector: bool,
    /// Install a standalone archive or a direct `nxm://` target only when
    /// its plan still has this review identity from `--dry-run --json`.
    #[arg(long, value_name = "IDENTITY", conflicts_with = "dry_run")]
    pub(crate) review: Option<String>,
    /// Install a standalone archive through its FOMOD installer. Bare
    /// `--fomod` takes the installer's default options; `--fomod=FILE` takes
    /// the options a JSON selections file names.
    #[arg(
        long,
        value_name = "SELECTIONS",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with = "allow_executable"
    )]
    pub(crate) fomod: Option<Option<PathBuf>>,
    #[arg(skip)]
    pub(crate) nxm_links: Vec<NxmLink>,
    /// Releases that install before the target in the same stack: the other
    /// missing mods of a collection.
    #[arg(skip)]
    pub(crate) companions: Vec<modn_core::buckets::BucketPackage>,
}

/// Options for refreshing every catalog or replacing an installed catalog mod.
#[derive(Args)]
pub(crate) struct UpdateArgs {
    /// Catalog name of the installed mod: `mod`, `game/mod` or `bucket/game/mod`.
    /// Omit it to refresh the official and every registered Git catalog.
    pub(crate) target: Option<String>,
    /// Release to install; defaults to the bucket's current release.
    #[arg(long)]
    pub(crate) version: Option<String>,
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
    /// Manually acquired archive of the target release.
    #[arg(long, value_name = "ARCHIVE")]
    pub(crate) file: Option<PathBuf>,
    /// Nexus "Mod Manager Download" link for a free Nexus account. The link
    /// expires quickly and may remain in your shell history.
    #[arg(long, value_name = "LINK")]
    pub(crate) nxm: Vec<String>,
    #[arg(
        long,
        help = "Confirm replacing the installed release in the game",
        conflicts_with = "dry_run"
    )]
    pub(crate) yes: bool,
    #[arg(
        long,
        help = "Show the installed and target releases and the files that change, without writing",
        conflicts_with = "yes"
    )]
    pub(crate) dry_run: bool,
    /// Download `https` archives again instead of using verified cache entries.
    #[arg(long)]
    pub(crate) no_cache: bool,
    /// With --dry-run, download the target archive into the verified cache.
    #[arg(long)]
    pub(crate) download: bool,
    /// Independently authorize one exact game-relative tool executable in the archive.
    #[arg(long = "allow-executable", value_name = "GAME_RELATIVE_PATH")]
    pub(crate) allow_executable: Vec<String>,
    /// Manage a package whose manifest marks it as a native injector.
    #[arg(long)]
    pub(crate) allow_native_injector: bool,
    #[arg(skip)]
    pub(crate) nxm_links: Vec<NxmLink>,
}

/// Options for changing a managed package's pin.
#[derive(Args)]
pub(crate) struct PinArgs {
    /// Managed-package ID or catalog name: mod, game/mod or bucket/game/mod.
    pub(crate) package: String,
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
}

/// Options for removing manager-owned packages.
#[derive(Args)]
pub(crate) struct UninstallArgs {
    /// Managed-package ID from `modn list`, or the catalog name it was installed
    /// under: `mod`, `game/mod` or `bucket/game/mod`.
    pub(crate) package: String,
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
    #[arg(
        long,
        help = "Confirm removing managed game files",
        conflicts_with = "dry_run"
    )]
    pub(crate) yes: bool,
    #[arg(
        long,
        help = "List the packages that would be removed, in order, and change nothing",
        conflicts_with = "yes"
    )]
    pub(crate) dry_run: bool,
    /// Also remove each dependency that no remaining package needs.
    #[arg(long = "include-deps")]
    pub(crate) include_deps: bool,
    /// Also remove every package that needs the selected one, dependents first.
    #[arg(long)]
    pub(crate) cascade: bool,
    /// Remove recorded files even when modified; requires --yes to execute.
    #[arg(long, conflicts_with_all = ["include_deps", "cascade"])]
    pub(crate) force: bool,
}

/// Explicit approval to claim individual manual files from a local archive.
#[derive(Args)]
pub(crate) struct AdoptArgs {
    #[arg(required_unless_present = "catalog")]
    pub(crate) archive: Option<PathBuf>,
    /// Adopt with the verified catalog release of this mod instead of an archive.
    #[arg(long, value_name = "MOD", conflicts_with = "archive")]
    pub(crate) catalog: Option<String>,
    #[arg(long)]
    pub(crate) path: Option<PathBuf>,
    /// Preview metadata only; byte matching and ownership checks remain pending.
    #[arg(long, conflicts_with_all = ["yes", "acknowledge"])]
    pub(crate) dry_run: bool,
    /// Acknowledge recording ownership of matching existing individual files.
    #[arg(long)]
    pub(crate) acknowledge: bool,
    /// Confirm the atomic ownership commit; game bytes remain unchanged.
    #[arg(long)]
    pub(crate) yes: bool,
}
