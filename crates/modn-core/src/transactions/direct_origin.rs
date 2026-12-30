use super::{catalog, nexus, provider, NexusProvenance, ProviderInstall};
use anyhow::Result;
use rusqlite::Transaction;

#[derive(Clone, Copy)]
pub(crate) enum DirectOrigin<'a> {
    Nexus(&'a NexusProvenance),
    Provider(&'a ProviderInstall),
}

impl<'a> DirectOrigin<'a> {
    pub(crate) fn nexus(self) -> Option<&'a NexusProvenance> {
        match self {
            Self::Nexus(origin) => Some(origin),
            Self::Provider(_) => None,
        }
    }

    pub(crate) fn provider(self) -> Option<&'a ProviderInstall> {
        match self {
            Self::Provider(origin) => Some(origin),
            Self::Nexus(_) => None,
        }
    }

    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::Nexus(origin) => origin.validate(),
            Self::Provider(install) => install.validate(),
        }
    }

    pub(super) fn record(self, tx: &Transaction<'_>, package_id: &str) -> Result<()> {
        match self {
            Self::Nexus(origin) => nexus::record(tx, package_id, origin),
            Self::Provider(install) => provider::record(tx, package_id, &install.origin),
        }
    }
}

pub(super) struct OriginRecord<'a> {
    pub(super) origin: DirectOrigin<'a>,
    pub(super) dependency_ids: Vec<String>,
}

impl OriginRecord<'_> {
    pub(super) fn record(&self, tx: &Transaction<'_>, package_id: &str) -> Result<()> {
        self.origin.record(tx, package_id)?;
        catalog::link(tx, package_id, &self.dependency_ids)
    }
}
