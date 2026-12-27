use super::order::OrderedRelease;
use super::plan::PlanRefusal;
use crate::approval::{ApprovalRefusal, Capabilities, Uncovered};
use crate::state::Store;
use crate::transactions::NativeInjectorPolicy;
use anyhow::Result;
use std::path::Path;

#[derive(Debug)]
pub(super) struct ResolvedRequirements {
    pub(super) needed: Vec<Capabilities>,
    pub(super) stored: Vec<Option<Capabilities>>,
    pub(super) native_injector: NativeInjectorPolicy,
    pub(super) native_refusals: Vec<PlanRefusal>,
    pub(super) approval_refusals: Vec<PlanRefusal>,
}

pub(super) fn resolve(
    order: &[OrderedRelease],
    installing: &[usize],
    store: Option<&Store>,
    installation: &Path,
    flags: &Capabilities,
) -> Result<ResolvedRequirements> {
    let mut needed = Vec::with_capacity(order.len());
    let mut stored = Vec::with_capacity(order.len());
    let mut uncovered = Vec::with_capacity(order.len());
    for ordered in order {
        let reference = ordered.package.reference();
        let capabilities = Capabilities::new(
            ordered.release.native_injector,
            ordered.package.package.executables.iter().cloned(),
        );
        let approval = match store {
            Some(store) => store.approval(installation, &reference.bucket, &reference.mod_id)?,
            None => None,
        };
        let approved = approval
            .as_ref()
            .map_or_else(|| flags.clone(), |stored| stored.union(flags));
        uncovered.push(capabilities.uncovered_by(&approved));
        needed.push(capabilities);
        stored.push(approval);
    }
    let mut native_refusals = Vec::new();
    let mut approval_refusals = Vec::new();
    for &index in installing {
        let reference = order[index].package.reference();
        let gaps = &uncovered[index];
        if needed[index].native_injector && gaps.native_injector {
            native_refusals.push(PlanRefusal::NativeInjector {
                reference: reference.clone(),
            });
        }
        if !gaps.executables.is_empty() {
            approval_refusals.push(PlanRefusal::ApprovalRequired {
                refusal: ApprovalRefusal::new(
                    reference,
                    Uncovered {
                        native_injector: false,
                        executables: gaps.executables.clone(),
                    },
                ),
            });
        }
    }
    let places_native = installing
        .iter()
        .any(|&index| needed[index].native_injector);
    let every_native_covered = installing
        .iter()
        .all(|&index| !uncovered[index].native_injector);
    let native_injector = if places_native && every_native_covered {
        NativeInjectorPolicy::Allow
    } else {
        NativeInjectorPolicy::Refuse
    };
    Ok(ResolvedRequirements {
        needed,
        stored,
        native_injector,
        native_refusals,
        approval_refusals,
    })
}
