//! Typed domain operation enums for Modn Desktop's Tauri command boundary.
//!
//! All webview calls enter through five closed, `deny_unknown_fields` commands:
//! `cli_query`, `cli_write`, `theme`, `nxm`, and `host`. Every write operation
//! enters through `cli_write`, which registers cancellation via
//! `state.runs.start(&run_id)` once before any preflight or backend call.
//!
//! Serde applies `deny_unknown_fields` to struct variants only, so an operation
//! that takes no arguments uses an empty struct variant (`ListGames {}`) and not
//! a unit variant, which would silently accept extra fields.

use super::fomod;
use crate::backend::Game;
use serde::Deserialize;
use std::path::PathBuf;

/// Game installation identity shared across desktop operations.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Installation {
    pub(crate) game_id: String,
    pub(crate) path: String,
}

impl Installation {
    pub(crate) fn into_game(self) -> Game {
        Game {
            game_id: self.game_id,
            path: PathBuf::from(self.path),
        }
    }
}

/// Explicit per-operation native-injector and tool-executable approvals.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Approvals {
    #[serde(default)]
    pub(crate) allow_native_injector: bool,
    #[serde(default)]
    pub(crate) allow_executables: Vec<String>,
}

/// Closed set of read-only and non-cancellable CLI operations.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum CliQuery {
    ListGames {},
    #[serde(rename_all = "camelCase")]
    ListInstallations {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    ListPackages {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    Catalog {
        installation: Installation,
        query: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    PlanInstall {
        installation: Installation,
        mod_id: String,
    },
    #[serde(rename_all = "camelCase")]
    LoadMedia {
        game_id: String,
        mod_id: String,
    },
    #[serde(rename_all = "camelCase")]
    SetPin {
        installation: Installation,
        package_id: String,
        pinned: bool,
    },
    #[serde(rename_all = "camelCase")]
    Recover {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    CollectionSuggestion {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    ListCollections {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    FeaturedCollection {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    DeclineCollection {
        game_id: String,
        bucket: String,
        collection: String,
    },
    #[serde(rename_all = "camelCase")]
    History {
        game_id: String,
    },
    DetectGames {},
    #[serde(rename_all = "camelCase")]
    ActivateGame {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    Play {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    FomodInstaller {
        archive: String,
    },
    Diagnostics {},
}

/// Closed set of cancellable CLI write operations.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum CliWrite {
    #[serde(rename_all = "camelCase")]
    InstallArchive {
        installation: Installation,
        archive: String,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    InstallMod {
        installation: Installation,
        mod_id: String,
        #[serde(default)]
        approvals: Approvals,
        nxm: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Uninstall {
        installation: Installation,
        package_id: String,
    },
    #[serde(rename_all = "camelCase")]
    Update {
        installation: Installation,
        package_id: String,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    Undo {
        operation_id: String,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    InstallCollection {
        installation: Installation,
        bucket: String,
        collection: String,
        #[serde(default)]
        skip: Vec<String>,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    ImportPack {
        installation: Installation,
        pack: String,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    InstallFomod {
        installation: Installation,
        archive: String,
        selections: fomod::Selections,
        #[serde(default)]
        approvals: Approvals,
    },
    #[serde(rename_all = "camelCase")]
    InstallNxmDirect {
        installation: Installation,
        nxm: String,
        #[serde(default)]
        approvals: Approvals,
        #[serde(default)]
        selections: Option<fomod::Selections>,
    },
    #[serde(rename_all = "camelCase")]
    AdoptCatalog {
        installation: Installation,
        mod_id: String,
    },
}

/// Closed set of theme operations.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ThemeOp {
    List {
        game: Option<String>,
    },
    Resolve {
        game: String,
    },
    Select {
        game: String,
        theme: Option<String>,
        variant: Option<String>,
    },
    Reset {
        game: Option<String>,
    },
    Import {},
}

/// Closed set of `nxm://` link and handler operations.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum NxmOp {
    TakeLinks {},
    Resolve {
        handle: String,
    },
    #[serde(rename_all = "camelCase")]
    PlanDirect {
        handle: String,
        installation: Installation,
    },
    Dismiss {
        handle: String,
    },
    HandlerStatus {},
    SetHandler {
        register: bool,
    },
}

/// Closed set of host-native dialog, clipboard, appearance, and run-control operations.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum HostOp {
    PickArchive {},
    PickPack {},
    #[serde(rename_all = "camelCase")]
    AddGame {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    RemoveGame {
        installation: Installation,
    },
    CopyDiagnostics {},
    OpenLogFolder {},
    SetAppearance {
        mode: String,
    },
    #[serde(rename_all = "camelCase")]
    CancelRun {
        run_id: String,
    },
}
