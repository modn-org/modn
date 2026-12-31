#![expect(
    clippy::duplicate_mod,
    reason = "shared test fixtures are included by each test module"
)]

use std::fs;
use std::path::Path;

#[path = "../acquisition_cli.rs"]
mod acquisition_cli;
#[path = "../adoption_candidates_cli.rs"]
mod adoption_candidates_cli;
#[path = "../adoption_catalog_cli.rs"]
mod adoption_catalog_cli;
#[path = "../approval_bucket_cli.rs"]
mod approval_bucket_cli;
#[path = "../approval_policy_cli.rs"]
mod approval_policy_cli;
#[path = "../archive_cli.rs"]
mod archive_cli;
#[path = "../asset_cli.rs"]
mod asset_cli;
#[path = "../browse_cli.rs"]
mod browse_cli;
#[path = "../bucket_release_selection_cli.rs"]
mod bucket_release_selection_cli;
#[path = "../bucket_update_cli.rs"]
mod bucket_update_cli;
#[path = "../buckets_cli.rs"]
mod buckets_cli;
#[path = "../case_collision_cli.rs"]
mod case_collision_cli;
#[path = "../catalog_checkver_cli.rs"]
mod catalog_checkver_cli;
#[path = "../catalog_checkver_git_tag_cli.rs"]
mod catalog_checkver_git_tag_cli;
#[path = "../catalog_checkver_summary_cli.rs"]
mod catalog_checkver_summary_cli;
#[path = "../catalog_checkver_update_cli.rs"]
mod catalog_checkver_update_cli;
#[path = "../catalog_cli.rs"]
mod catalog_cli;
#[path = "../catalog_cli_hash.rs"]
mod catalog_cli_hash;
#[path = "../catalog_dependencies_cli.rs"]
mod catalog_dependencies_cli;
#[path = "../catalog_executable_cli.rs"]
mod catalog_executable_cli;
#[path = "../catalog_follow_cli.rs"]
mod catalog_follow_cli;
#[path = "../catalog_init_cli.rs"]
mod catalog_init_cli;
#[allow(
    clippy::too_many_lines,
    reason = "behavior tests read as one scenario each"
)]
#[path = "../catalog_mirrors_cli.rs"]
mod catalog_mirrors_cli;
#[path = "../catalog_rotation_cli.rs"]
mod catalog_rotation_cli;
#[path = "../catalog_rotation_statements_cli.rs"]
mod catalog_rotation_statements_cli;
#[allow(
    clippy::too_many_lines,
    reason = "behavior tests read as one scenario each"
)]
#[path = "../catalog_sequence_cli.rs"]
mod catalog_sequence_cli;
#[path = "../checkver_ignored_cli.rs"]
mod checkver_ignored_cli;
#[path = "../cli.rs"]
mod cli;
#[path = "../collection_cli.rs"]
mod collection_cli;
#[path = "../collection_install_cli.rs"]
mod collection_install_cli;
#[path = "../collection_suggest_cli.rs"]
mod collection_suggest_cli;
#[path = "../conflicts_cli.rs"]
mod conflicts_cli;
#[path = "../constraints_cli.rs"]
mod constraints_cli;
#[path = "../content_root_cli.rs"]
mod content_root_cli;
#[path = "../content_root_executable_cli.rs"]
mod content_root_executable_cli;
#[path = "../content_root_scan_doctor_cli.rs"]
mod content_root_scan_doctor_cli;
#[path = "../cyberpunk_framework_doctor_cli.rs"]
mod cyberpunk_framework_doctor_cli;
#[path = "../cyberpunk_package_compat.rs"]
mod cyberpunk_package_compat;
#[path = "../dependency_plan_cli.rs"]
mod dependency_plan_cli;
#[path = "../deploy_cli.rs"]
mod deploy_cli;
#[path = "../diagnostics_log_cli.rs"]
mod diagnostics_log_cli;
#[path = "../download_acquire_cli.rs"]
mod download_acquire_cli;
#[path = "../dry_run_contract.rs"]
mod dry_run_contract;
#[path = "../embedded_policy_cli.rs"]
mod embedded_policy_cli;
#[path = "../error_codes_cli.rs"]
mod error_codes_cli;
#[path = "../error_codes_wired_cli.rs"]
mod error_codes_wired_cli;
#[path = "../fomod_cli.rs"]
mod fomod_cli;
#[path = "../framework_bootstrap_cli.rs"]
mod framework_bootstrap_cli;
#[path = "../framework_cli.rs"]
mod framework_cli;
#[path = "../framework_scan_budget.rs"]
mod framework_scan_budget;
#[path = "../game_detect_cli.rs"]
mod game_detect_cli;
#[path = "../git_catalog_signing_cli.rs"]
mod git_catalog_signing_cli;
#[cfg(unix)]
#[path = "../git_interrupt_cli.rs"]
mod git_interrupt_cli;
#[path = "../git_pack_wrapper_cli.rs"]
mod git_pack_wrapper_cli;
#[path = "../git_source_cli.rs"]
mod git_source_cli;
#[path = "../git_source_update_cli.rs"]
mod git_source_update_cli;
#[path = "../history_cli.rs"]
mod history_cli;
#[path = "../install_catalog_cli.rs"]
mod install_catalog_cli;
#[path = "../installation_only_cli.rs"]
mod installation_only_cli;
#[path = "../kept_archive_cli.rs"]
mod kept_archive_cli;
#[path = "../known_buckets_cli.rs"]
mod known_buckets_cli;
#[path = "../lifecycle_cli.rs"]
mod lifecycle_cli;
#[allow(
    dead_code,
    reason = "the shared profile fixture exposes helpers for other test modules"
)]
#[path = "../list_profile_cli.rs"]
mod list_profile_cli;
#[path = "../local_main.rs"]
mod local_main;
#[path = "../media_cli.rs"]
mod media_cli;
#[allow(
    clippy::too_many_lines,
    reason = "each gate sentence reads as one scenario"
)]
#[path = "../milestone8_gate_cli.rs"]
mod milestone8_gate_cli;
#[path = "../milestone_gate.rs"]
mod milestone_gate;
#[path = "../module_cli.rs"]
mod module_cli;
#[path = "../module_discover_cli.rs"]
mod module_discover_cli;
#[path = "../module_signer_change_cli.rs"]
mod module_signer_change_cli;
#[path = "../module_state_dir_cli.rs"]
mod module_state_dir_cli;
#[path = "../module_trust_cli.rs"]
mod module_trust_cli;
#[path = "../module_trust_gate.rs"]
mod module_trust_gate;
#[path = "../module_update_signer_cli.rs"]
mod module_update_signer_cli;
#[path = "../module_update_zip_cli.rs"]
mod module_update_zip_cli;
#[path = "../module_write_targets_cli.rs"]
mod module_write_targets_cli;
#[path = "../mvp_commands.rs"]
mod mvp_commands;
#[path = "../native_injector_cli.rs"]
mod native_injector_cli;
#[path = "../nexus_auth_cli.rs"]
mod nexus_auth_cli;
#[path = "../nexus_provenance_cli.rs"]
mod nexus_provenance_cli;
#[path = "../nxm_resolve_cli.rs"]
mod nxm_resolve_cli;
#[path = "../official_catalog.rs"]
mod official_catalog;
#[path = "../online_cli.rs"]
mod online_cli;
#[path = "../online_install_cli.rs"]
mod online_install_cli;
#[path = "../online_replaced_cli.rs"]
mod online_replaced_cli;
#[path = "../online_settings_cli.rs"]
mod online_settings_cli;
#[path = "../online_update_cli.rs"]
mod online_update_cli;
#[allow(dead_code, reason = "shared test fixture helpers")]
#[path = "../override_cli.rs"]
mod override_cli;
#[path = "../override_recovery_cli.rs"]
mod override_recovery_cli;
#[path = "../ownership_cli.rs"]
mod ownership_cli;
#[path = "../ownership_properties.rs"]
mod ownership_properties;
#[path = "../pack_cli.rs"]
mod pack_cli;
#[path = "../pack_module_cli.rs"]
mod pack_module_cli;
#[path = "../pack_publish_cli.rs"]
mod pack_publish_cli;
#[path = "../pack_share_cli.rs"]
mod pack_share_cli;
#[path = "../path_safety.rs"]
mod path_safety;
#[path = "../plan_document_cli.rs"]
mod plan_document_cli;
#[path = "../play_cli.rs"]
mod play_cli;
#[path = "../priority_cli.rs"]
mod priority_cli;
#[path = "../profile_cli.rs"]
mod profile_cli;
#[path = "../profile_enable_cli.rs"]
mod profile_enable_cli;
#[path = "../profile_switch_cli.rs"]
mod profile_switch_cli;
#[allow(
    dead_code,
    reason = "the shared profile fixture exposes helpers for other test modules"
)]
#[path = "../profiles_gate_cli.rs"]
mod profiles_gate_cli;
#[path = "../progress_cli.rs"]
mod progress_cli;
#[path = "../redscript_archivexl_cli.rs"]
mod redscript_archivexl_cli;
#[path = "../restore_cli.rs"]
mod restore_cli;
#[path = "../seed_cli.rs"]
mod seed_cli;
#[path = "../settings_cli.rs"]
mod settings_cli;
#[path = "../sevenz_cli.rs"]
mod sevenz_cli;
#[path = "../source_fallback_cli.rs"]
mod source_fallback_cli;
#[path = "../stack_install_cli.rs"]
mod stack_install_cli;
#[path = "../state_migration_cli.rs"]
mod state_migration_cli;
#[path = "../state_selection_cli.rs"]
mod state_selection_cli;
#[path = "../theme_cli.rs"]
mod theme_cli;
#[path = "../transaction_cli.rs"]
mod transaction_cli;
#[path = "../trusted_modules.rs"]
mod trusted_modules;
#[path = "../undo_cli.rs"]
mod undo_cli;
#[path = "../undo_fidelity_cli.rs"]
mod undo_fidelity_cli;
#[path = "../undo_preflight_cli.rs"]
mod undo_preflight_cli;
#[path = "../undo_release_metadata_cli.rs"]
mod undo_release_metadata_cli;
#[path = "../undo_release_metadata_policy_cli.rs"]
mod undo_release_metadata_policy_cli;
#[path = "../update_attempts_cli.rs"]
mod update_attempts_cli;
#[path = "../update_cli.rs"]
mod update_cli;
#[path = "../update_fallback_current_cli.rs"]
mod update_fallback_current_cli;
#[path = "../update_refresh_cli.rs"]
mod update_refresh_cli;
#[path = "../update_shared_cli.rs"]
mod update_shared_cli;
#[path = "../zip_catalog_cli.rs"]
mod zip_catalog_cli;
#[path = "../zip_catalog_hostile_cli.rs"]
mod zip_catalog_hostile_cli;

#[test]
fn every_top_level_test_file_is_registered() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let harness = fs::read_to_string(tests.join("integration/main.rs")).expect("harness");
    let manifest = fs::read_to_string(tests.join("../Cargo.toml")).expect("manifest");
    let mut unregistered = Vec::new();
    for entry in fs::read_dir(&tests).expect("tests directory") {
        let path = entry.expect("tests entry").path();
        if !path.is_file() || path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let stem = path
            .file_stem()
            .expect("test file name")
            .to_string_lossy()
            .into_owned();
        let registered = harness.contains(&format!("../{stem}.rs"))
            || manifest.contains(&format!("name = \"{stem}\""));
        if !registered {
            unregistered.push(stem);
        }
    }
    assert!(
        unregistered.is_empty(),
        "test files registered in neither the harness nor Cargo.toml: {unregistered:?}"
    );
}
