use super::{print, Site};
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState, SelectedState};
use anyhow::{bail, Result};
use clap::Args;
use modn_core::buckets::BucketStore;
use modn_core::error::{coded, ErrorCode};
use modn_core::history::HistoryContext;
use modn_core::plan_document::ReviewIdentity;
use modn_core::provider_pipeline::{
    ProviderChange, ProviderInstaller, ProviderReview, ResolvedPackage, ReviewedPackage,
    UnreadyNeed,
};
use modn_core::providers::{
    cataloged_packages, ProviderPackage, ProviderPackageVersion, NOT_REVIEWED,
};
use modn_core::transactions::NativeInjectorPolicy;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Install,
    Update,
}

#[derive(Args)]
pub(crate) struct OnlineChangeArgs {
    /// Name of the mod on its site, such as `team/mod`.
    package: String,
    /// Use this version instead of the newest one.
    #[arg(long, value_name = "VERSION")]
    version: Option<String>,
    /// Installed game directory. Omit to use the registered installation.
    #[arg(long)]
    path: Option<PathBuf>,
    /// Confirm writing files into the game.
    #[arg(long, conflicts_with = "dry_run")]
    yes: bool,
    /// Show what would change without writing game files.
    #[arg(long)]
    dry_run: bool,
    /// With --dry-run, download the archives into the cache, so the preview
    /// can list their files and code.
    #[arg(long, requires = "dry_run")]
    download: bool,
    /// Go on only when the preview still has this review identity.
    #[arg(long, value_name = "IDENTITY", conflicts_with = "dry_run")]
    review: Option<String>,
    /// Approve one exact game-relative tool executable.
    #[arg(long = "allow-executable", value_name = "GAME_RELATIVE_PATH")]
    allow_executable: Vec<String>,
    /// Approve native libraries, which the game can load by themselves.
    #[arg(long)]
    allow_native_injector: bool,
}

impl Site<'_> {
    pub(super) fn change(
        &self,
        change: Change,
        args: &OnlineChangeArgs,
        progress: &Progress,
        json: bool,
    ) -> Result<()> {
        progress.begin()?;
        let invalid = |error: anyhow::Error| coded(ErrorCode::InvalidArguments, error.to_string());
        let package = ProviderPackage::new(&args.package).map_err(invalid)?;
        let version = args.version.as_deref().map(ProviderPackageVersion::new);
        let version = version.transpose().map_err(invalid)?;
        let access = match change {
            _ if !args.dry_run => InstallationAccess::ArchiveInstall { approved: args.yes },
            Change::Install => InstallationAccess::ArchivePreview,
            Change::Update => InstallationAccess::Preview,
        };
        let SelectedState {
            mut store,
            game_id,
            root,
        } = ManagerState::load(self.roots)?
            .for_installation(self.roots, args.path.clone(), Some(self.game))?
            .open(access)?;
        if let Some(store) = store.as_mut() {
            store.set_control(progress.control().clone());
        }
        let catalog = BucketStore::new(self.roots).snapshot(Some(self.game))?;
        let client = self.client(progress.control());
        let installer = ProviderInstaller {
            roots: self.roots,
            game_id: &game_id,
            installation: &root,
            community: &self.community,
            client: &client,
            carried: cataloged_packages(self.provider, catalog.all_releases())
                .into_iter()
                .map(|(package, releases)| {
                    let references = releases.iter().map(|release| release.reference());
                    (package, references.collect())
                })
                .collect(),
        };
        let resolved = match (change, store.as_ref()) {
            (Change::Update, Some(store)) => {
                installer.resolve_update(store, &package, version.as_ref())
            }
            (_, store) => installer.resolve(store, &package, version.as_ref()),
        };
        let resolved = match resolved {
            Err(error) if args.dry_run => return self.unready(error.downcast()?, json),
            resolved => resolved?,
        };
        if resolved.is_empty() {
            return self.current(&package, json);
        }
        if args.dry_run && !args.download {
            let packages = resolved.iter().map(resolved_json).collect();
            return self.report(packages, None, json);
        }
        let review = installer.review(
            store.as_ref(),
            &self.roots.archive_cache(),
            resolved,
            &args.allow_executable,
        )?;
        if args.dry_run {
            let packages = review.packages.iter().map(reviewed_json).collect();
            return self.report(packages, Some(&review), json);
        }
        if let Some(identity) = &args.review {
            ensure_reviewed(identity, &review)?;
        }
        let Some(store) = store.as_mut() else {
            bail!("an approved installation opens writable state");
        };
        store.set_history_context(HistoryContext::new(game_id.clone(), root.clone()));
        let policy = if args.allow_native_injector {
            NativeInjectorPolicy::Allow
        } else {
            NativeInjectorPolicy::Refuse
        };
        if change == Change::Update {
            let changes = installer.update(store, &review, &args.allow_executable, policy)?;
            let value = json!({
                "changes": changes,
                "operation_id": store.committed_operation_id(),
            });
            return print(json, &value, |_| {
                for change in &changes {
                    print_change(change);
                }
            });
        }
        let installed = installer.install(store, &review, &args.allow_executable, policy)?;
        let value = json!({
            "packages": installed,
            "operation_id": store.committed_operation_id(),
        });
        print(json, &value, |_| {
            for package in &installed {
                if let Some(origin) = &package.provider {
                    println!(
                        "Installed {} {} ({} owned files)",
                        origin.package,
                        origin.version,
                        package.files.len()
                    );
                }
            }
        })
    }

    fn current(&self, package: &ProviderPackage, json: bool) -> Result<()> {
        let mut value = self.json();
        value["packages"] = json!([]);
        value["changes"] = json!([]);
        print(json, &value, |_| println!("{package} is up to date."))
    }

    fn unready(&self, need: UnreadyNeed, json: bool) -> Result<()> {
        let mut value = self.json();
        value["packages"] = json!([]);
        value["reviewable"] = json!(false);
        value["unready"] = json!(need);
        print(json, &value, |_| {
            println!("BLOCKER {}: {need}", need.code())
        })
    }

    fn report(
        &self,
        packages: Vec<Value>,
        review: Option<&ProviderReview>,
        json: bool,
    ) -> Result<()> {
        let mut value = self.json();
        value["packages"] = Value::Array(packages);
        value["reviewable"] =
            json!(review.map(|review| review.packages.iter().all(ReviewedPackage::reviewable)));
        value["review_identity"] = json!(review.map(|review| review.identity.as_str()));
        print(json, &value, |value| {
            println!("Dry run: {} ({})", self.provider.name(), self.community);
            println!("{NOT_REVIEWED}. Mods run with all rights of the game.");
            for package in value["packages"].as_array().into_iter().flatten() {
                print_package(self.provider.name(), package);
            }
            match review {
                Some(review) => println!("review identity: {}", review.identity),
                None => println!("Add --download to list the files."),
            }
        })
    }
}

fn print_change(change: &ProviderChange) {
    let Some(origin) = &change.package.provider else {
        return;
    };
    match &change.replaced_version {
        Some(old) => println!("Updated {} {old} -> {}", origin.package, origin.version),
        None => println!("Installed {} {}", origin.package, origin.version),
    }
}

fn ensure_reviewed(identity: &str, review: &ProviderReview) -> Result<()> {
    let reviewed: ReviewIdentity = identity
        .parse()
        .map_err(|message: String| coded(ErrorCode::PlanStale, message))?;
    if review.identity != reviewed {
        return Err(coded(
            ErrorCode::PlanStale,
            "the installation plan changed since review; run --dry-run --download again",
        ));
    }
    Ok(())
}

fn resolved_json(package: &ResolvedPackage) -> Value {
    json!({
        "package": package.install.origin.package,
        "version": package.install.origin.version,
        "replaced_version": package.replaces.as_ref().map(|old| &old.version),
        "source": package.install.download_url,
        "bytes": package.release.size,
        "needs": package.install.needs,
        "known_blake3": package.pin.as_ref().map(|pin| pin.as_str()),
        "plan": null,
        "replaced_names": {},
        "plugins": null,
        "native_libraries": null,
    })
}

fn reviewed_json(package: &ReviewedPackage) -> Value {
    let mut value = resolved_json(&package.resolved);
    value["plan"] = json!(package.plan);
    value["replaced_names"] = json!(package.replaced_names);
    value["plugins"] = json!(package.code.plugins);
    value["native_libraries"] = json!(package.code.native);
    value
}

fn print_package(site: &str, package: &Value) {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let old = package["replaced_version"].as_str();
    println!(
        "{} {}{}",
        text(&package["package"]),
        old.map_or_else(String::new, |old| format!("{old} -> ")),
        text(&package["version"])
    );
    if package["known_blake3"].is_null() {
        println!("  first download: {site} publishes no digest, so Modn cannot check these bytes");
    } else {
        println!("  known version: the archive must equal the first download");
    }
    for need in list(&package["needs"]) {
        println!(
            "  needs {} {} or later",
            text(&need["package"]),
            text(&need["version"])
        );
    }
    for (name, label) in [
        ("plugins", "PLUG-IN CODE"),
        (
            "native_libraries",
            "NATIVE CODE (needs --allow-native-injector)",
        ),
    ] {
        for file in list(&package[name]) {
            println!("  {label}: {}", text(&file));
        }
    }
    let plan = &package["plan"];
    for file in list(&plan["operations"]) {
        println!(
            "  {} => {}",
            text(&file["source"]),
            text(&file["destination"])
        );
    }
    for path in list(&plan["kept_settings"]) {
        println!("  keeps your {}", text(&path));
    }
    for entry in list(&plan["overrides"]) {
        let id = text(&entry["replaced_package"]);
        let name = package["replaced_names"][&id].as_str().unwrap_or(&id);
        println!("  replaces {} of {name}", text(&entry["destination"]));
    }
    for issue in list(&plan["blockers"]) {
        println!(
            "  BLOCKER {}: {}",
            text(&issue["code"]),
            text(&issue["message"])
        );
    }
}
