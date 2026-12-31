use crate::browse::BrowseArgs;
use crate::collections::CollectionCommand;
use crate::conflicts::ConflictsArgs;
use crate::media::MediaArgs;
use crate::pack::PackCommand;
use crate::profile::ProfileCommand;
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

mod args;
mod catalog;
mod deploy;
mod theme;

pub(super) use args::{AdoptArgs, InstallArgs, PinArgs, UninstallArgs, UpdateArgs};
pub(super) use catalog::CatalogCommand;
pub(super) use deploy::DeployArgs;
pub(super) use theme::ThemeCommand;

#[derive(Parser)]
#[command(name = "modn", about = "Game mod inspection and guarded management")]
pub(super) struct Cli {
    #[arg(long, global = true)]
    pub(super) json: bool,

    /// Stream operation events as JSON lines on stderr; stdin line `cancel` cancels.
    #[arg(long, global = true, value_name = "FORMAT")]
    pub(super) progress: Option<crate::progress::ProgressFormat>,

    #[arg(long, global = true, value_name = "DIR")]
    pub(super) state_dir: Option<PathBuf>,

    /// Select an official or explicitly trusted Lua game policy by ID.
    #[arg(long = "game", global = true, value_name = "ID")]
    pub(super) game_id: Option<String>,

    /// Use one local module source directory for this command only (development).
    #[arg(long = "module-src", alias = "src", global = true, value_name = "DIR")]
    pub(super) module_source: Option<PathBuf>,

    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// Install a cataloged mod, an explicit local ZIP/7z archive, or a
    /// direct Nexus `nxm://` link.
    Install(InstallArgs),
    /// Claim matching manual files without changing game bytes.
    Adopt(AdoptArgs),
    /// Refresh every catalog, or replace an installed catalog mod with another release.
    Update(UpdateArgs),
    /// Prevent updates of a managed package, by ID or catalog name.
    Pin(PinArgs),
    /// Allow updates of a managed package again.
    Unpin(PinArgs),
    /// Search mod manifests across configured buckets.
    Search {
        /// Match mod ID or display name (omit to list all).
        query: Option<String>,
    },
    /// Show the mods of one game by page, with filters and an order.
    Browse(BrowseArgs),
    /// Browse the online mod site of a game. Modn did not review its mods.
    Online {
        #[command(subcommand)]
        command: crate::online::OnlineCommand,
    },
    /// Download the pinned media of a cataloged mod into the cache.
    Media(MediaArgs),
    /// List and show the curated mod collections of the buckets.
    Collection {
        #[command(subcommand)]
        command: CollectionCommand,
    },
    /// Export and import pack lockfiles of exact package releases.
    Pack {
        #[command(subcommand)]
        command: PackCommand,
    },
    /// Show or remove verified archives in the download cache.
    Cache {
        #[command(subcommand)]
        command: CacheCommand,
    },
    /// Inspect the local official bucket and registered community catalogs.
    Bucket {
        #[command(subcommand)]
        command: BucketCommand,
    },
    /// Create a signing key pair, sign a catalog, verify one or pin an archive.
    Catalog {
        #[command(subcommand)]
        command: CatalogCommand,
    },
    /// Validate, register, list, select and resolve game themes.
    Theme {
        #[command(subcommand)]
        command: ThemeCommand,
    },
    /// Describe an archive's FOMOD installer for an option wizard.
    Fomod {
        #[command(subcommand)]
        command: crate::fomod_show::FomodCommand,
    },
    /// Match a Nexus Mods `nxm://` link to the catalog release it downloads.
    Nxm {
        #[command(subcommand)]
        command: crate::nxm::NxmCommand,
    },
    /// List and manage named profiles and the priority of their packages.
    Profile {
        #[command(subcommand)]
        command: ProfileCommand,
    },
    /// Report overlapping file claims between managed packages.
    Conflicts(ConflictsArgs),
    /// List manager-owned packages (unmanaged mods are never included).
    List {
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Remove a managed package; --force removes changed owned files only.
    Uninstall(UninstallArgs),
    /// List committed install, update and uninstall operations, newest first.
    History,
    /// Undo one committed operation, or the newest one.
    Undo(UndoArgs),
    /// Safely roll back interrupted installs/uninstalls.
    Recover {
        #[arg(long, help = "Confirm rollback of interrupted transactions")]
        yes: bool,
    },
    /// Inspect ZIP, JAR, or 7z metadata without extracting files.
    Inspect { archive: PathBuf },
    /// Inspect asset structures without selecting a game or opening manager state.
    Asset {
        #[command(subcommand)]
        command: AssetCommand,
    },
    /// Check local Lua policy or manage explicitly trusted module snapshots.
    Module {
        #[command(subcommand)]
        command: ModuleCommand,
    },
    /// Manage credentials for remote mod sources.
    Auth {
        #[command(subcommand)]
        command: crate::nexus_auth::AuthCommand,
    },
    Game {
        #[command(subcommand)]
        command: GameCommand,
    },
    /// Launch a registered game installation with its module's launch target.
    Play {
        /// Game ID to launch.
        game: String,
        /// Select one installation when several are registered.
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Run the selected game module's declared deploy tool and record its outputs.
    Deploy(DeployArgs),
    /// Inspect known mod directories without modifying game files.
    Scan(crate::inventory::ScanArgs),
    /// Run the selected game module's diagnostics and report managed-file drift.
    Doctor {
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Seed redistributable archives to peers, list them or stop.
    Seed(crate::seed::SeedArgs),
    /// Serve the seeded archives to peers until a signal stops it.
    Serve,
}

#[derive(Subcommand)]
pub(super) enum AssetCommand {
    /// Inspect DDS or RDAR v12 structural metadata without decoding payloads.
    Inspect { path: PathBuf },
}

#[derive(Subcommand)]
pub(super) enum ModuleCommand {
    /// Copy executable Lua policy into the runtime registry after explicit trust.
    Register {
        directory: PathBuf,
        #[arg(long, help = "Accept execution of this third-party Lua policy")]
        trust: bool,
    },
    /// List retained releases and verify their bytes.
    List,
    /// Remove a snapshot without changing installed packages or game files.
    Remove { game: String },
    /// Keep the active release and refuse automatic updates and rollback.
    Pin { game: String },
    /// Allow updates and rollback of the module again.
    Unpin { game: String },
    /// Fetch the source bucket and switch to a newer retained release.
    Update { game: String },
    /// Switch the active release pointer to an older retained release.
    Rollback {
        game: String,
        #[arg(long, value_name = "VERSION")]
        to: Option<String>,
    },
    /// List community catalogs that the main bucket names as module sources.
    /// It registers and trusts nothing. --game shows only catalogs with a
    /// module for that game.
    Discover,
    /// Load a local game module and report its identity and API compatibility.
    Check {
        directory: PathBuf,
        /// Explicitly permit read-only discovery and inspection within this directory.
        #[arg(long = "allow-root", value_name = "DIR")]
        allow_roots: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(super) enum GameCommand {
    /// Register an installation using its game's Lua module.
    Add {
        game: String,
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Show registered installations.
    List,
    /// Find installations in the Steam, GOG and Epic libraries.
    Detect {
        /// Register each new confirmed installation (writes manager state only).
        #[arg(long)]
        register: bool,
    },
    /// Unregister an installation only when no managed mods or pending operations remain.
    Remove {
        game: String,
        #[arg(long)]
        path: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(super) enum CacheCommand {
    /// List cached archives, optionally of one mod.
    Show {
        #[arg(value_name = "MOD")]
        mod_id: Option<String>,
    },
    /// Remove the cached archives of one mod, unused archives with --unused, or all of them with --all.
    Rm {
        #[arg(value_name = "MOD")]
        mod_id: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        unused: bool,
        /// Also remove copies of archives from a file that a mod or an undo still needs.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub(super) enum BucketCommand {
    /// Explicitly fetch and validate a community catalog snapshot.
    Sync {
        name: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        revision: Option<String>,
        /// Follow the catalog signer key: a bare minisign key line or a
        /// `.pub` file. Modn finds the catalog hosts in the key's signed
        /// record on the Mainline DHT when the registered hosts fail.
        #[arg(long)]
        key: Option<String>,
        /// Store the signed record of the followed key on the DHT again
        /// during each sync. Off by default; Modn remembers the choice.
        #[arg(long, conflicts_with = "no_republish")]
        republish: bool,
        /// Stop storing the signed record again.
        #[arg(long)]
        no_republish: bool,
    },
    /// List community buckets that the official main bucket lists by name.
    Known,
    /// Download, verify and replace the official main bucket.
    Update { name: Option<String> },
    /// Register a local bucket directory after validating its complete contents.
    Add { name: String, path: PathBuf },
    /// Forget a local bucket registration without changing its files.
    Remove { name: String },
    /// Trust modules from a signed Git catalog and import its releases.
    TrustModules {
        bucket: String,
        #[arg(long, help = "Accept execution of this bucket's Lua modules")]
        yes: bool,
        #[arg(long, value_name = "KEY_ID")]
        fingerprint: Option<String>,
    },
    /// Stop trusting a bucket's modules; retained releases are refused at use.
    UntrustModules { bucket: String },
    /// List the local official bucket and registered community buckets.
    List,
    /// Show the status of the official main bucket and registered buckets.
    Status,
    /// Inspect one exact bucket/game/package reference.
    Show { package: String },
}

/// Options for reversing one committed operation.
#[derive(Args)]
pub(super) struct UndoArgs {
    /// Operation ID from `modn history`; omit it to undo the newest operation.
    pub(super) id: Option<String>,
    #[arg(long)]
    pub(super) path: Option<PathBuf>,
    #[arg(
        long,
        help = "Confirm changing game files back",
        conflicts_with = "dry_run"
    )]
    pub(super) yes: bool,
    #[arg(
        long,
        help = "Show the inverse operation and its packages without writing",
        conflicts_with = "yes"
    )]
    pub(super) dry_run: bool,
    /// Independently authorize one exact game-relative tool executable in a restored archive.
    #[arg(long = "allow-executable", value_name = "GAME_RELATIVE_PATH")]
    pub(super) allow_executable: Vec<String>,
    /// Restore a package whose manifest marks it as a native injector.
    #[arg(long)]
    pub(super) allow_native_injector: bool,
}
