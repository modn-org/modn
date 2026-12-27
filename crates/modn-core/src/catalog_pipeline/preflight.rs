use super::plan::{CatalogPlan, PlanRefusal};
use crate::approval::{ApprovalRefusal, Uncovered};
use crate::transactions::CatalogReference;
use anyhow::Result;

/// The installing native injectors that no flag or stored approval covers, in install order.
///
/// A dry run reports them; [`preflight_native_injector`] refuses the first one.
pub fn unapproved_native_injectors(
    plan: &CatalogPlan,
) -> impl Iterator<Item = &CatalogReference> + '_ {
    plan.refusals.iter().filter_map(|refusal| match refusal {
        PlanRefusal::NativeInjector { reference } => Some(reference),
        _ => None,
    })
}

/// Refuse the first installing native injector that no flag or stored approval covers.
///
/// The planner records [`PlanRefusal::NativeInjector`] in installing order only
/// when the native injector is not covered by `--allow-native-injector` or a
/// stored approval. A dry run skips this preflight so its report can show the
/// refusal. An installed native dependency is not installing and needs no flag.
///
/// # Errors
///
/// Returns an [`ApprovalRefusal`] with code `NATIVE_INJECTOR_NOT_ALLOWED` and
/// the release reference, in today's CLI JSON/text envelope.
pub fn preflight_native_injector(plan: &CatalogPlan) -> Result<()> {
    let Some(reference) = unapproved_native_injectors(plan).next() else {
        return Ok(());
    };
    Err(ApprovalRefusal::new(reference.clone(), Uncovered::native_injector()).into_error())
}
