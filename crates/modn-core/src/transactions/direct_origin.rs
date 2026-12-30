use super::update::Replacement;
use super::{catalog, nexus, provider, NexusProvenance, ProviderInstall};
use anyhow::Result;
use rusqlite::Transaction;

#[derive(Clone, Copy)]
pub(crate) enum DirectOrigin<'a> {
    Nexus(&'a NexusProvenance),
    Provider(&'a ProviderInstall),
    ProviderUpdate(&'a ProviderInstall, Replacement<'a>),
}

impl<'a> DirectOrigin<'a> {
    pub(crate) fn nexus(self) -> Option<&'a NexusProvenance> {
        match self {
            Self::Nexus(origin) => Some(origin),
            Self::Provider(_) | Self::ProviderUpdate(..) => None,
        }
    }

    pub(crate) fn provider(self) -> Option<&'a ProviderInstall> {
        match self {
            Self::Provider(install) | Self::ProviderUpdate(install, _) => Some(install),
            Self::Nexus(_) => None,
        }
    }

    pub(super) fn replacing(self) -> Option<Replacement<'a>> {
        match self {
            Self::ProviderUpdate(_, replacing) => Some(replacing),
            Self::Nexus(_) | Self::Provider(_) => None,
        }
    }

    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::Nexus(origin) => origin.validate(),
            Self::Provider(install) | Self::ProviderUpdate(install, _) => install.validate(),
        }
    }

    pub(super) fn record(self, tx: &Transaction<'_>, package_id: &str) -> Result<()> {
        match self {
            Self::Nexus(origin) => nexus::record(tx, package_id, origin),
            Self::Provider(install) | Self::ProviderUpdate(install, _) => {
                provider::record(tx, package_id, &install.origin)
            }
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
