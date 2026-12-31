use super::domain::{CliQuery, CliWrite, NxmOp, ThemeOp};
use super::{
    adoption, args, call_cli, fomod, games, library, nxm, online, operations, profiles, settings,
    themes, write_cli,
};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::app::updater;
use serde_json::{Value, json};
use std::path::Path;

#[tauri::command]
pub(crate) async fn cli_query(
    state: tauri::State<'_, AppState>,
    request: CliQuery,
) -> Result<Value, CommandError> {
    let _work = state.gate.enter()?;
    match request {
        CliQuery::ListGames {} => games::list_games(&state).await,
        CliQuery::ListInstallations { game_id } => games::list_installations(&state, game_id).await,
        CliQuery::ListPackages { installation } => {
            call_cli(&state, args::list_packages(&installation.into_game())).await
        }
        CliQuery::Catalog {
            installation,
            query,
        } => library::catalog(&state, installation.game_id, query).await,
        CliQuery::Browse {
            installation,
            filters,
        } => {
            call_cli(
                &state,
                args::browse::browse(&installation.into_game(), &filters),
            )
            .await
        }
        CliQuery::PlanInstall {
            installation,
            mod_id,
        } => {
            call_cli(
                &state,
                args::plan_install(&installation.into_game(), &mod_id),
            )
            .await
        }
        CliQuery::LoadMedia {
            game_id,
            bucket,
            mod_id,
        } => {
            let args = args::media(&game_id, &args::CatalogMod { bucket, mod_id })?;
            library::load_media(&state, args).await
        }
        CliQuery::LoadCollectionImage {
            game_id,
            bucket,
            collection,
            batch_id,
        } => {
            let args = args::collection_image(&game_id, &bucket, &collection)?;
            library::load_collection_image(&state, args, batch_id).await
        }
        CliQuery::LoadThumbnails {
            game_id,
            mods,
            batch_id,
        } => library::load_thumbnails(&state, game_id, mods, batch_id).await,
        CliQuery::SetPin {
            installation,
            package_id,
            pinned,
        } => {
            call_cli(
                &state,
                args::pin(&installation.into_game(), &package_id, pinned)?,
            )
            .await
        }
        CliQuery::ListProfiles { installation } => {
            call_cli(&state, args::profile::profiles(&installation.into_game())).await
        }
        CliQuery::CreateProfile {
            installation,
            name,
            copy_of,
        } => {
            call_cli(
                &state,
                args::profile::create_profile(
                    &installation.into_game(),
                    &name,
                    copy_of.as_deref(),
                )?,
            )
            .await
        }
        CliQuery::PlanProfileSwitch { installation, name } => {
            profiles::plan_switch(&state, installation.into_game(), &name).await
        }
        CliQuery::PlanProfileOrder {
            installation,
            name,
            packages,
        } => {
            profiles::call(
                &state,
                args::profile::plan_profile_order(&installation.into_game(), &name, &packages)?,
            )
            .await
        }
        CliQuery::SetProfileOrder {
            installation,
            name,
            packages,
        } => {
            profiles::call(
                &state,
                args::profile::set_profile_order(&installation.into_game(), &name, &packages)?,
            )
            .await
        }
        CliQuery::ListConflicts { installation } => {
            call_cli(&state, args::profile::conflicts(&installation.into_game())).await
        }
        CliQuery::ApplyProfile { installation, name } => {
            profiles::call(
                &state,
                args::profile::apply_profile(&installation.into_game(), &name)?,
            )
            .await
        }
        CliQuery::EnableMod {
            installation,
            package_id,
        } => profiles::enable_mod(&state, installation.into_game(), &package_id).await,
        CliQuery::Recover { game_id } => call_cli(&state, args::recover(&game_id)?).await,
        CliQuery::CollectionSuggestion { installation } => {
            call_cli(&state, args::collection_suggest(&installation.into_game())?).await
        }
        CliQuery::ListCollections { game_id } => {
            call_cli(&state, args::collection_list(&game_id)?).await
        }
        CliQuery::FeaturedCollection { game_id } => {
            call_cli(&state, args::featured_collection(&game_id)?).await
        }
        CliQuery::DeclineCollection {
            game_id,
            bucket,
            collection,
        } => {
            call_cli(
                &state,
                args::collection_decline(&game_id, &bucket, &collection)?,
            )
            .await
        }
        CliQuery::History { game_id } => call_cli(&state, args::history(&game_id)).await,
        CliQuery::DetectGames {} => games::detect_games(&state).await,
        CliQuery::ActivateGame { installation } => {
            games::activate_game(&state, installation.into_game()).await
        }
        CliQuery::Play { installation } => games::play(&state, installation.into_game()).await,
        CliQuery::FomodInstaller { archive } => fomod::fomod_installer(&state, archive).await,
        CliQuery::CheckHealth { installation } => {
            library::check_health(&state, &installation.into_game()).await
        }
        CliQuery::OnlineSource { game_id } => {
            online::ask(&state, args::online::source(&game_id)?).await
        }
        CliQuery::SearchOnline { game_id, search } => {
            online::ask(&state, args::online::search(&game_id, &search)?).await
        }
        CliQuery::OnlineCategories { game_id } => {
            online::ask(&state, args::online::categories(&game_id)?).await
        }
        CliQuery::OnlineMod { game_id, package } => {
            online::ask(&state, args::online::show(&game_id, &package)?).await
        }
        CliQuery::LoadOnlineImages {
            game_id,
            urls,
            batch_id,
        } => online::load_images(&state, &game_id, &urls, &batch_id).await,
        CliQuery::Diagnostics {} => Ok(Value::String(library::diagnostics(&state).await?)),
        CliQuery::BucketStatus {} => settings::bucket_status(&state).await,
        CliQuery::CacheStatus {} => settings::cache_status(&state).await,
        CliQuery::NexusAuthStatus {} => settings::nexus_auth_status(&state).await,
        CliQuery::NexusAuthClear {} => settings::nexus_auth_clear(&state).await,
    }
}

#[tauri::command]
pub(crate) async fn cli_write(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    run_id: String,
    request: CliWrite,
) -> Result<Value, CommandError> {
    let _work = state.gate.enter()?;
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
        } => {
            write_cli(
                &app,
                &state,
                run,
                args::uninstall(&installation.into_game(), &package_id),
            )
            .await
        }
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
        } => {
            write_cli(
                &app,
                &state,
                run,
                args::undo(
                    &operation_id,
                    approvals.allow_native_injector,
                    &approvals.allow_executables,
                )?,
            )
            .await
        }
        CliWrite::InstallCollection {
            installation,
            bucket,
            collection,
            skip,
            approvals,
        } => {
            write_cli(
                &app,
                &state,
                run,
                args::collection_install(
                    &installation.into_game(),
                    &bucket,
                    &collection,
                    &skip,
                    approvals.allow_native_injector,
                    &approvals.allow_executables,
                )?,
            )
            .await
        }
        CliWrite::ImportPack {
            installation,
            pack,
            approvals,
        } => {
            write_cli(
                &app,
                &state,
                run,
                args::pack_import(
                    &installation.into_game(),
                    Path::new(&pack),
                    approvals.allow_native_injector,
                    &approvals.allow_executables,
                )?,
            )
            .await
        }
        CliWrite::InstallFomod {
            installation,
            archive,
            selections,
            approvals,
        } => {
            fomod::install_fomod(
                &app,
                &state,
                run,
                installation.into_game(),
                archive,
                selections,
                approvals,
            )
            .await
        }
        CliWrite::SwitchProfile { installation, name } => {
            write_cli(
                &app,
                &state,
                run,
                args::profile::switch_profile(&installation.into_game(), &name)?,
            )
            .await
        }
        CliWrite::AdoptCatalog {
            installation,
            mod_id,
        } => adoption::adopt_catalog(&app, &state, run, installation.into_game(), mod_id).await,
        CliWrite::ReviewOnline {
            installation,
            package,
            change,
        } => {
            online::review(
                &app,
                &state,
                run,
                installation.into_game(),
                &package,
                change,
            )
            .await
        }
        CliWrite::ChangeOnline {
            installation,
            package,
            change,
            review,
            approvals,
        } => {
            let args = args::online::commit(
                &installation.into_game(),
                change,
                &package,
                approvals.allow_native_injector,
                &approvals.allow_executables,
                &review,
            )?;
            write_cli(&app, &state, run, args).await
        }
        CliWrite::InstallNxmDirect {
            installation,
            nxm,
            approvals,
            selections,
        } => {
            operations::install_nxm_direct(
                &app,
                &state,
                run,
                installation.into_game(),
                nxm,
                approvals,
                selections,
            )
            .await
        }
        CliWrite::UpdateMainBucket {} => settings::update_main_bucket(&app, &state, run).await,
        CliWrite::NexusAuthLogin {} => settings::nexus_auth_login(&app, &state, run).await,
        CliWrite::InstallUpdate { version } => {
            updater::install_update(&app, &state, run, &version).await
        }
    }
}

#[tauri::command]
pub(crate) async fn theme(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: ThemeOp,
) -> Result<Value, CommandError> {
    let _work = state.gate.enter()?;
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
    let _work = state.gate.enter()?;
    match request {
        NxmOp::TakeLinks {} => Ok(json!(nxm::take_nxm_links(&state))),
        NxmOp::Resolve { handle } => nxm::resolve_nxm(&state, handle).await,
        NxmOp::PlanDirect {
            handle,
            installation,
        } => nxm::plan_nxm_direct(&state, handle, installation.into_game()).await,
        NxmOp::Dismiss { handle } => {
            nxm::dismiss_nxm(&state, handle);
            Ok(Value::Null)
        }
        NxmOp::HandlerStatus {} => nxm::nxm_handler_status(&state),
        NxmOp::SetHandler { register } => nxm::set_nxm_handler(&state, register),
    }
}
