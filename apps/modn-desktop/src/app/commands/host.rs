use super::domain::{HostOp, Installation};
use super::{appearance, games, library, link, profiles, settings};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::app::updater;
use serde_json::{Value, json};

#[tauri::command]
pub(crate) async fn host(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: HostOp,
) -> Result<Value, CommandError> {
    let _work = state.gate.enter()?;
    match request {
        HostOp::PickArchive {} => Ok(json!(library::pick_archive(&app).await?)),
        HostOp::PickPack {} => Ok(json!(library::pick_pack(&app).await?)),
        HostOp::AddGame { game_id } => Ok(json!(games::add_game(&app, &state, game_id).await?)),
        HostOp::RemoveGame { installation } => Ok(json!(
            games::remove_game(&app, &state, installation.into_game()).await?
        )),
        HostOp::DeleteProfile { installation, name } => Ok(json!(
            profiles::delete_profile(&app, &state, installation.into_game(), name).await?
        )),
        HostOp::DisableMod {
            installation,
            package_id,
            name,
        } => Ok(json!(
            profiles::disable_mod(&app, &state, installation.into_game(), &package_id, name)
                .await?
        )),
        HostOp::RepairMod {
            installation,
            package_id,
            name,
        } => Ok(json!(
            profiles::repair_mod(&app, &state, installation.into_game(), &package_id, name).await?
        )),
        HostOp::CopyDiagnostics { installation } => {
            let game = installation.map(Installation::into_game);
            library::copy_diagnostics(&state, game.as_ref()).await?;
            Ok(Value::Null)
        }
        HostOp::OpenLogFolder {} => {
            library::open_log_folder(&state)?;
            Ok(Value::Null)
        }
        HostOp::OpenLink { url } => {
            link::open(&url)?;
            Ok(Value::Null)
        }
        HostOp::SetAppearance { mode } => appearance::set_appearance(&app, &state, mode),
        HostOp::AutoImages {} => Ok(json!({"enabled": state.auto_images()})),
        HostOp::SetAutoImages { enabled } => {
            state.set_auto_images(enabled)?;
            Ok(json!({"enabled": enabled}))
        }
        HostOp::CancelThumbnails { batch_id } => {
            state.thumbnail_runs.cancel(&batch_id);
            Ok(Value::Null)
        }
        HostOp::CancelRun { run_id } => {
            state.runs.cancel(&run_id);
            Ok(Value::Null)
        }
        HostOp::PruneCache {} => settings::prune_cache(&app, &state).await,
        HostOp::UpdateSettings {} => Ok(settings::update_settings(
            &state,
            &app.package_info().version.to_string(),
        )),
        HostOp::SetUpdateSettings {
            channel,
            check_on_startup,
        } => settings::set_update_settings(
            &state,
            channel,
            check_on_startup,
            &app.package_info().version.to_string(),
        ),
        HostOp::CheckForUpdate {} => updater::check_for_update(&app, &state).await,
    }
}
