use super::{age, error_json, print, Site};
use crate::batch::{Batch, BATCH_TIME};
use crate::download::HttpTransport;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::Result;
use clap::Args;
use modn_core::error::{coded, ErrorCode};
use modn_core::progress::{interrupt_token, OperationControl};
use modn_core::providers::{
    Listing, PackagePage, ProviderClient, ProviderPackage, ProviderPackageVersion,
};
use modn_core::transactions::{ManagedPackage, ProviderProvenance};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Args)]
pub(crate) struct OnlineOutdatedArgs {
    /// Installed game directory. Omit to use the registered installation.
    #[arg(long)]
    path: Option<PathBuf>,
}

impl Site<'_> {
    pub(super) fn outdated(
        &self,
        args: &OnlineOutdatedArgs,
        control: &OperationControl,
        json: bool,
    ) -> Result<()> {
        let selected = ManagerState::load(self.roots)?
            .for_installation(self.roots, args.path.clone(), Some(self.game))?
            .open(InstallationAccess::ArchivePreview)?;
        let installed = match &selected.store {
            Some(store) => store.installed(&selected.root)?,
            None => Vec::new(),
        };
        let mods: Vec<(&ManagedPackage, &ProviderProvenance)> = installed
            .iter()
            .filter_map(|package| Some((package, package.provider.as_ref()?)))
            .filter(|(_, origin)| origin.provider == self.provider.id())
            .collect();
        let pages = self.pages(&mods, control)?;
        let rows: Vec<Value> = mods
            .iter()
            .zip(pages)
            .map(|((package, origin), page)| {
                let row = page.and_then(|page| row(origin, &page));
                let mut row = row.unwrap_or_else(
                    |error| json!({"newest": null, "outdated": null, "error": error_json(&error)}),
                );
                row["id"] = json!(package.id);
                row["package"] = json!(origin.package);
                row["installed"] = json!(origin.version);
                row["pinned"] = json!(package.pinned);
                row
            })
            .collect();
        let mut value = self.json();
        value["mods"] = Value::Array(rows);
        print(json, &value, |value| {
            for row in value["mods"].as_array().into_iter().flatten() {
                print_row(row);
            }
        })
    }

    fn pages(
        &self,
        mods: &[(&ManagedPackage, &ProviderProvenance)],
        control: &OperationControl,
    ) -> Result<Vec<Result<Listing<PackagePage>>>> {
        let names = mods.iter().map(|(_, origin)| Some(origin.package.clone()));
        let (provider, community) = (self.provider, self.community.clone());
        let cache = self.roots.archive_cache_root().to_path_buf();
        let batch = Batch {
            limit: BATCH_TIME,
            control,
            interrupt: Some(interrupt_token()),
        };
        let pages = batch.run(
            names.collect(),
            move |name: &String| {
                let control = OperationControl::default();
                let client = ProviderClient::new(provider, &HttpTransport, &control, &cache);
                client.package(&community, &ProviderPackage::new(name)?)
            },
            |name| {
                coded(
                    ErrorCode::ProviderUnavailable,
                    format!(
                        "the answer for {name} did not arrive in {} seconds",
                        BATCH_TIME.as_secs()
                    ),
                )
            },
        )?;
        Ok(pages.into_iter().flatten().collect())
    }
}

fn row(origin: &ProviderProvenance, page: &Listing<PackagePage>) -> Result<Value> {
    let newest = page.value.entry.version.as_ref();
    let installed = ProviderPackageVersion::new(&origin.version)?;
    let outdated = newest
        .map(|newest| installed.is_older_than(newest))
        .transpose()?;
    Ok(json!({
        "newest": newest,
        "outdated": outdated,
        "stale_seconds": age(page.stale),
        "error": null,
    }))
}

fn print_row(row: &Value) {
    let text = |name: &str| row[name].as_str().unwrap_or_default();
    let state = if let Some(message) = row["error"]["message"].as_str() {
        format!("no answer: {message}")
    } else if row["outdated"] == true {
        format!("{} is available", text("newest"))
    } else if row["outdated"] == false {
        "current".to_owned()
    } else {
        "the site names no version".to_owned()
    };
    let old = row["stale_seconds"]
        .as_u64()
        .map_or_else(String::new, |age| {
            format!(", from an answer that is {} minutes old", age / 60)
        });
    let pinned = if row["pinned"] == true {
        ", pinned"
    } else {
        ""
    };
    println!(
        "{} {}  {state}{old}{pinned}",
        text("package"),
        text("installed")
    );
}
