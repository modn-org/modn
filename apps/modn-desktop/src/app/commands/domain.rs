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

use super::{
    adoption, appearance, args, collections, fomod, games, history, library, nxm, operations,
    packages, run_blocking, themes,
};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::backend::Game;
use serde::Deserialize;
use serde_json::{Value, json};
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
    Resolve { handle: String },
    Dismiss { handle: String },
    HandlerStatus {},
    SetHandler { register: bool },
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

#[tauri::command]
pub(crate) async fn cli_query(
    state: tauri::State<'_, AppState>,
    request: CliQuery,
) -> Result<Value, CommandError> {
    match request {
        CliQuery::ListGames {} => games::list_games(&state).await,
        CliQuery::ListInstallations { game_id } => games::list_installations(&state, game_id).await,
        CliQuery::ListPackages { installation } => {
            let cli_args = args::list_packages(&installation.into_game());
            let backend = state.backend()?;
            run_blocking(&state.busy, move || backend.call(&cli_args)).await
        }
        CliQuery::Catalog {
            installation,
            query,
        } => library::catalog(&state, installation.game_id, query).await,
        CliQuery::PlanInstall {
            installation,
            mod_id,
        } => {
            let cli_args = args::plan_install(&installation.into_game(), &mod_id);
            let backend = state.backend()?;
            run_blocking(&state.busy, move || backend.call(&cli_args)).await
        }
        CliQuery::LoadMedia { game_id, mod_id } => {
            library::load_media(&state, game_id, mod_id).await
        }
        CliQuery::SetPin {
            installation,
            package_id,
            pinned,
        } => packages::set_pin(&state, installation.into_game(), package_id, pinned).await,
        CliQuery::Recover { game_id } => packages::recover(&state, game_id).await,
        CliQuery::CollectionSuggestion { installation } => {
            collections::collection_suggestion(&state, installation.into_game()).await
        }
        CliQuery::ListCollections { game_id } => {
            collections::list_collections(&state, game_id).await
        }
        CliQuery::FeaturedCollection { game_id } => {
            collections::featured_collection(&state, game_id).await
        }
        CliQuery::DeclineCollection {
            game_id,
            bucket,
            collection,
        } => collections::decline_collection(&state, game_id, bucket, collection).await,
        CliQuery::History { game_id } => history::history(&state, game_id).await,
        CliQuery::DetectGames {} => games::detect_games(&state).await,
        CliQuery::ActivateGame { installation } => {
            games::activate_game(&state, installation.into_game()).await
        }
        CliQuery::Play { installation } => games::play(&state, installation.into_game()).await,
        CliQuery::FomodInstaller { archive } => fomod::fomod_installer(&state, archive).await,
        CliQuery::Diagnostics {} => Ok(Value::String(library::diagnostics(&state).await?)),
    }
}

#[tauri::command]
pub(crate) async fn cli_write(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    run_id: String,
    request: CliWrite,
) -> Result<Value, CommandError> {
    // Structural guarantee: every write operation registers cancellation once
    // before any preflight check, arg builder, or backend call runs.
    let run = state.runs.start(&run_id)?;
    match request {
        CliWrite::InstallArchive {
            installation,
            archive,
            approvals,
        } => {
            operations::install_archive(
                &app,
                &state,
                run,
                installation.into_game(),
                archive,
                approvals,
            )
            .await
        }
        CliWrite::InstallMod {
            installation,
            mod_id,
            approvals,
            nxm: nxm_handle,
        } => {
            operations::install_mod(
                &app,
                &state,
                run,
                installation.into_game(),
                mod_id,
                approvals,
                nxm_handle,
            )
            .await
        }
        CliWrite::Uninstall {
            installation,
            package_id,
        } => operations::uninstall(&app, &state, run, installation.into_game(), package_id).await,
        CliWrite::Update {
            installation,
            package_id,
            approvals,
        } => {
            operations::update(
                &app,
                &state,
                run,
                installation.into_game(),
                package_id,
                approvals,
            )
            .await
        }
        CliWrite::Undo {
            operation_id,
            approvals,
        } => history::undo(&app, &state, run, operation_id, approvals).await,
        CliWrite::InstallCollection {
            installation,
            bucket,
            collection,
            skip,
            approvals,
        } => {
            let target = collections::CollectionInstall {
                bucket,
                collection,
                skip,
            };
            collections::install_collection(
                &app,
                &state,
                run,
                installation.into_game(),
                target,
                approvals,
            )
            .await
        }
        CliWrite::ImportPack {
            installation,
            pack,
            approvals,
        } => {
            collections::import_pack(&app, &state, run, installation.into_game(), pack, approvals)
                .await
        }
        CliWrite::InstallFomod {
            installation,
            archive,
            selections,
        } => {
            fomod::install_fomod(
                &app,
                &state,
                run,
                installation.into_game(),
                archive,
                selections,
            )
            .await
        }
        CliWrite::AdoptCatalog {
            installation,
            mod_id,
        } => adoption::adopt_catalog(&app, &state, run, installation.into_game(), mod_id).await,
    }
}

#[tauri::command]
pub(crate) async fn theme(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: ThemeOp,
) -> Result<Value, CommandError> {
    match request {
        ThemeOp::List { game } => themes::list_themes(&state, game).await,
        ThemeOp::Resolve { game } => themes::resolve_theme(&state, game).await,
        ThemeOp::Select {
            game,
            theme,
            variant,
        } => themes::select_theme(&state, game, theme, variant).await,
        ThemeOp::Reset { game } => themes::reset_theme(&state, game).await,
        ThemeOp::Import {} => themes::import_theme(&app, &state).await,
    }
}

#[tauri::command]
pub(crate) async fn nxm(
    state: tauri::State<'_, AppState>,
    request: NxmOp,
) -> Result<Value, CommandError> {
    match request {
        NxmOp::TakeLinks {} => Ok(json!(nxm::take_nxm_links(&state))),
        NxmOp::Resolve { handle } => nxm::resolve_nxm(&state, handle).await,
        NxmOp::Dismiss { handle } => {
            nxm::dismiss_nxm(&state, handle);
            Ok(Value::Null)
        }
        NxmOp::HandlerStatus {} => nxm::nxm_handler_status(),
        NxmOp::SetHandler { register } => nxm::set_nxm_handler(&state, register),
    }
}

#[tauri::command]
pub(crate) async fn host(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: HostOp,
) -> Result<Value, CommandError> {
    match request {
        HostOp::PickArchive {} => Ok(json!(library::pick_archive(&app).await?)),
        HostOp::PickPack {} => Ok(json!(library::pick_pack(&app).await?)),
        HostOp::AddGame { game_id } => Ok(json!(games::add_game(&app, &state, game_id).await?)),
        HostOp::RemoveGame { installation } => Ok(json!(
            games::remove_game(&app, &state, installation.into_game()).await?
        )),
        HostOp::CopyDiagnostics {} => {
            library::copy_diagnostics(&state).await?;
            Ok(Value::Null)
        }
        HostOp::OpenLogFolder {} => {
            library::open_log_folder(&state)?;
            Ok(Value::Null)
        }
        HostOp::SetAppearance { mode } => appearance::set_appearance(&app, &state, mode),
        HostOp::CancelRun { run_id } => {
            state.runs.cancel(&run_id);
            Ok(Value::Null)
        }
    }
}
