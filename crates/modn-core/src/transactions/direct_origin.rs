use super::{nexus, provider, NexusProvenance, ProviderProvenance};
use anyhow::Result;
use rusqlite::Transaction;

#[derive(Clone, Copy)]
pub(crate) enum DirectOrigin<'a> {
    Nexus(&'a NexusProvenance),
    Provider(&'a ProviderProvenance),
}

impl<'a> DirectOrigin<'a> {
    pub(crate) fn nexus(self) -> Option<&'a NexusProvenance> {
        match self {
            Self::Nexus(origin) => Some(origin),
            Self::Provider(_) => None,
        }
    }

    pub(crate) fn provider(self) -> Option<&'a ProviderProvenance> {
        match self {
            Self::Provider(origin) => Some(origin),
            Self::Nexus(_) => None,
        }
    }

    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::Nexus(origin) => origin.validate(),
            Self::Provider(origin) => origin.validate(),
        }
    }

    pub(super) fn record(self, tx: &Transaction<'_>, package_id: &str) -> Result<()> {
        match self {
            Self::Nexus(origin) => nexus::record(tx, package_id, origin),
            Self::Provider(origin) => provider::record(tx, package_id, origin),
        }
    }
}
