use super::args::CatalogMod;
use super::args::browse::BrowseFilters;
use super::args::online::{OnlineChange, OnlineSearch};
use super::fomod;
use crate::backend::Game;
use serde::Deserialize;
use std::path::PathBuf;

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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Approvals {
    #[serde(default)]
    pub(crate) allow_native_injector: bool,
    #[serde(default)]
    pub(crate) allow_executables: Vec<String>,
}

// Serde applies `deny_unknown_fields` to struct variants only. An operation with
// no arguments is therefore `ListGames {}`: a unit variant accepts extra fields.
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
    Browse {
        installation: Installation,
        filters: BrowseFilters,
    },
    #[serde(rename_all = "camelCase")]
    PlanInstall {
        installation: Installation,
        mod_id: String,
    },
    #[serde(rename_all = "camelCase")]
    LoadMedia {
        game_id: String,
        bucket: String,
        mod_id: String,
    },
    #[serde(rename_all = "camelCase")]
    LoadCollectionImage {
        game_id: String,
        bucket: String,
        collection: String,
        batch_id: String,
    },
    #[serde(rename_all = "camelCase")]
    LoadThumbnails {
        game_id: String,
        mods: Vec<CatalogMod>,
        batch_id: String,
    },
    #[serde(rename_all = "camelCase")]
    SetPin {
        installation: Installation,
        package_id: String,
        pinned: bool,
    },
    #[serde(rename_all = "camelCase")]
    ListProfiles {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    CreateProfile {
        installation: Installation,
        name: String,
        copy_of: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    PlanProfileSwitch {
        installation: Installation,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    PlanProfileOrder {
        installation: Installation,
        name: String,
        packages: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    SetProfileOrder {
        installation: Installation,
        name: String,
        packages: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    ListConflicts {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    ApplyProfile {
        installation: Installation,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    EnableMod {
        installation: Installation,
        package_id: String,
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
    CheckHealth {
        installation: Installation,
    },
    #[serde(rename_all = "camelCase")]
    OnlineSource {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    SearchOnline {
        game_id: String,
        search: OnlineSearch,
    },
    #[serde(rename_all = "camelCase")]
    OnlineCategories {
        game_id: String,
    },
    #[serde(rename_all = "camelCase")]
    OnlineMod {
        game_id: String,
        package: String,
    },
    #[serde(rename_all = "camelCase")]
    LoadOnlineImages {
        game_id: String,
        urls: Vec<String>,
        batch_id: String,
    },
    Diagnostics {},
    BucketStatus {},
    CacheStatus {},
    NexusAuthStatus {},
    NexusAuthClear {},
}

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
    SwitchProfile {
        installation: Installation,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    AdoptCatalog {
        installation: Installation,
        mod_id: String,
    },
    ReviewOnline {
        installation: Installation,
        package: String,
        change: OnlineChange,
    },
    ChangeOnline {
        installation: Installation,
        package: String,
        change: OnlineChange,
        review: String,
        #[serde(default)]
        approvals: Approvals,
    },
    UpdateMainBucket {},
    NexusAuthLogin {},
    InstallUpdate {
        version: String,
    },
}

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
    #[serde(rename_all = "camelCase")]
    DeleteProfile {
        installation: Installation,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    DisableMod {
        installation: Installation,
        package_id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    RepairMod {
        installation: Installation,
        package_id: String,
        name: String,
    },
    CopyDiagnostics {
        #[serde(default)]
        installation: Option<Installation>,
    },
    OpenLogFolder {},
    OpenLink {
        url: String,
    },
    SetAppearance {
        mode: String,
    },
    AutoImages {},
    SetAutoImages {
        enabled: bool,
    },
    #[serde(rename_all = "camelCase")]
    CancelThumbnails {
        batch_id: String,
    },
    #[serde(rename_all = "camelCase")]
    CancelRun {
        run_id: String,
    },
    PruneCache {},
    UpdateSettings {},
    #[serde(rename_all = "camelCase")]
    SetUpdateSettings {
        channel: String,
        check_on_startup: bool,
    },
    CheckForUpdate {},
}
