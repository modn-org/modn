mod capabilities;
mod deploy_data;
mod executable;
mod folders;
mod import;
mod launch_data;
mod loader;
mod official;
pub(crate) mod policy;
mod provider_data;
mod registry;
mod resolver;
mod runtime;
mod selection;
mod settings_data;
mod store_data;
mod visibility;

pub use deploy_data::DeploySpec;
#[cfg(test)]
pub(crate) use import::FAIL_NEXT_CATALOG_COMMIT;
pub(crate) use import::{ignored_catalog_modules, stage_catalog_modules_at};
pub use import::{
    stage_catalog_modules, CatalogModuleReport, IgnoredModule, ModuleIgnoreReason,
    StagedCatalogImport,
};
pub use launch_data::LaunchTargets;
pub use loader::{
    check_module, check_module_with_roots, ContentRootSpec, GameModuleInfo, VerifiedModule,
    HOST_API_VERSION, MIN_HOST_API_VERSION,
};
pub(crate) use provider_data::valid_name as valid_provider_community;
pub use provider_data::ProviderCommunities;
pub use registry::{
    ActivationRepair, ImportReport, ModulePin, ModuleRegistry, ModuleSource, ModuleTrust,
    RegisteredModule, RegistryOpen, ReleaseFiles, ReleaseOutcome,
};
pub use resolver::available_games;
pub use selection::{ModuleOrigin, ModuleSelection, ModuleSelectionError};
pub use store_data::StoreIdentities;
pub use visibility::{hidden_modules, HiddenModule};

/// Read the selected module's declared content root without executing it.
pub fn content_root_spec(selection: &ModuleSelection) -> anyhow::Result<Option<ContentRootSpec>> {
    selection.verify()?;
    Ok(selection.module().content_root().cloned())
}

/// Read the selected module's declared store identities without executing it.
pub fn store_identities(selection: &ModuleSelection) -> anyhow::Result<StoreIdentities> {
    selection.verify()?;
    Ok(selection.module().stores().clone())
}

/// Read the selected module's declared launch targets without executing it.
pub fn launch_targets(selection: &ModuleSelection) -> anyhow::Result<LaunchTargets> {
    selection.verify()?;
    Ok(selection.module().launch().clone())
}

/// Read the selected module's declared deploy tool without executing it.
pub fn deploy_spec(selection: &ModuleSelection) -> anyhow::Result<Option<DeploySpec>> {
    selection.verify()?;
    Ok(selection.module().deploy().cloned())
}

/// Read the selected module's declared Nexus Mods game domain without
/// executing it.
pub fn nexus_domain(
    selection: &ModuleSelection,
) -> anyhow::Result<Option<crate::acquisition::NexusGameDomain>> {
    selection.verify()?;
    Ok(selection.module().nexus_domain().cloned())
}

/// Read the communities that the selected module names on online providers,
/// without executing it.
pub fn provider_communities(selection: &ModuleSelection) -> anyhow::Result<ProviderCommunities> {
    selection.verify()?;
    Ok(selection.module().providers().clone())
}
