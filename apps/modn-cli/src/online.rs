use crate::batch::{Batch, BATCH_TIME};
use crate::download::HttpTransport;
use crate::progress::Progress;
use anyhow::{Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use modn_core::buckets::{BucketPackage, BucketStore};
use modn_core::error::{code_of, coded, ErrorCode};
use modn_core::game_modules::{provider_communities, ModuleSelection};
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::{interrupt_token, OperationControl};
use modn_core::providers::{
    cataloged_packages, Provider, ProviderClient, ProviderEntry, ProviderPackage, SearchQuery,
    SortOrder, NOT_REVIEWED, PROVIDERS,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

mod install;
mod outdated;

use install::Change;

const SHOWN_VERSIONS: usize = 10;
const IMAGE_LIMIT: usize = 50;

#[derive(Subcommand)]
pub(super) enum OnlineCommand {
    /// Show the online mod site of the game. This makes no request.
    Source,
    /// Search the online mod site of the game.
    Search(SearchArgs),
    /// List the categories that a search can use.
    Categories,
    /// Show the details and versions of one online mod.
    Show {
        /// Name of the mod on its site, such as `team/mod`.
        package: String,
    },
    /// Install an online mod with the mods it needs. Modn did not review them.
    Install(install::OnlineChangeArgs),
    /// Update an installed online mod with the mods it needs.
    Update(install::OnlineChangeArgs),
    /// List the installed online mods with their newest versions.
    Outdated(outdated::OnlineOutdatedArgs),
    /// Download images of online mods into the cache.
    Images {
        /// Image URLs from a search or a details page, 50 at most.
        #[arg(required = true, value_name = "URL")]
        urls: Vec<String>,
    },
}

#[derive(Args)]
pub(super) struct SearchArgs {
    /// Free text (omit to list all).
    #[arg(default_value = "", hide_default_value = true)]
    query: String,
    /// Show mods with this category ID; repeat it for more categories.
    #[arg(long = "category", value_name = "ID")]
    categories: Vec<String>,
    /// Order of the results.
    #[arg(long, value_enum, default_value_t = Sort::Updated)]
    sort: Sort,
    /// Page number.
    #[arg(long, default_value_t = 1)]
    page: u32,
    /// Also show mods that their author no longer supports.
    #[arg(long)]
    deprecated: bool,
    /// Also show adult content.
    #[arg(long)]
    adult: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Sort {
    Updated,
    Newest,
    Downloads,
    Rating,
}

impl From<Sort> for SortOrder {
    fn from(sort: Sort) -> Self {
        match sort {
            Sort::Updated => Self::Updated,
            Sort::Newest => Self::Newest,
            Sort::Downloads => Self::Downloads,
            Sort::Rating => Self::Rating,
        }
    }
}

struct Site<'a> {
    roots: &'a ManagerRoots,
    game: &'a str,
    provider: &'static dyn Provider,
    community: String,
}

pub(super) fn run(
    command: OnlineCommand,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let game = game.ok_or_else(|| {
        coded(
            ErrorCode::InvalidArguments,
            "online commands require --game <game-id>",
        )
    })?;
    let site = Site::of(roots, game)?;
    let Some(site) = site else {
        if matches!(command, OnlineCommand::Source) {
            return print(json, &json!({"game": game, "provider": null}), |_| {
                println!("{game} has no online mod site.");
            });
        }
        return Err(coded(
            ErrorCode::ProviderUnsupported,
            format!("the module of {game} names no online mod site that this Modn knows"),
        ));
    };
    let control = progress.control();
    match command {
        OnlineCommand::Source => print(json, &site.json(), |_| {
            println!("{} ({})", site.provider.name(), site.community);
        }),
        OnlineCommand::Search(args) => site.search(args, control, json),
        OnlineCommand::Categories => site.categories(control, json),
        OnlineCommand::Show { package } => site.show(&package, control, json),
        OnlineCommand::Images { urls } => site.images(urls, control, json),
        OnlineCommand::Install(args) => site.change(Change::Install, &args, progress, json),
        OnlineCommand::Update(args) => site.change(Change::Update, &args, progress, json),
        OnlineCommand::Outdated(args) => site.outdated(&args, control, json),
    }
}

fn print(json: bool, value: &Value, text: impl FnOnce(&Value)) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        text(value);
    }
    Ok(())
}

fn age(stale: Option<Duration>) -> Value {
    json!(stale.map(|age| age.as_secs()))
}

impl<'a> Site<'a> {
    fn of(roots: &'a ManagerRoots, game: &'a str) -> Result<Option<Self>> {
        let communities = provider_communities(&ModuleSelection::resolve(roots, game)?)?;
        Ok(PROVIDERS.iter().find_map(|&provider| {
            Some(Self {
                roots,
                game,
                provider,
                community: communities.get(provider.id())?.to_owned(),
            })
        }))
    }

    fn json(&self) -> Value {
        json!({
            "game": self.game,
            "provider": {"id": self.provider.id(), "name": self.provider.name()},
            "community": self.community,
            "notice": NOT_REVIEWED,
        })
    }

    fn client<'c>(&self, control: &'c OperationControl) -> ProviderClient<'c> {
        ProviderClient::new(
            self.provider,
            &HttpTransport,
            control,
            self.roots.archive_cache_root(),
        )
    }

    fn search(&self, args: SearchArgs, control: &OperationControl, json: bool) -> Result<()> {
        let mut query = SearchQuery::new(&self.community);
        query.text = args.query;
        query.categories = args.categories;
        query.sort = args.sort.into();
        query.page = args.page;
        query.deprecated = args.deprecated;
        query.adult = args.adult;
        let client = self.client(control);
        let found = client.search(&query)?;
        client.prune()?;
        let catalog = BucketStore::new(self.roots).snapshot(Some(self.game))?;
        let carried = cataloged_packages(self.provider, catalog.all_releases());
        let entries: Result<Vec<Value>> = found
            .value
            .entries
            .iter()
            .map(|entry| entry_json(entry, &carried))
            .collect();
        let mut value = self.json();
        value["stale_seconds"] = age(found.stale);
        value["page"] = json!(query.page);
        value["has_more"] = json!(found.value.has_more);
        value["total"] = json!(found.value.total);
        value["entries"] = json!(entries?);
        print(json, &value, |value| {
            self.print_head(found.stale);
            for entry in value["entries"].as_array().into_iter().flatten() {
                print_entry(entry);
            }
            if found.value.has_more {
                println!("More mods follow on --page {}.", query.page + 1);
            }
        })
    }

    fn categories(&self, control: &OperationControl, json: bool) -> Result<()> {
        let found = self.client(control).categories(&self.community)?;
        let mut value = self.json();
        value["stale_seconds"] = age(found.stale);
        value["categories"] = json!(found.value);
        print(json, &value, |_| {
            for category in &found.value {
                println!("{} {}", category.id, category.name);
            }
        })
    }

    fn show(&self, package: &str, control: &OperationControl, json: bool) -> Result<()> {
        let package = ProviderPackage::new(package)
            .map_err(|error| coded(ErrorCode::InvalidArguments, error.to_string()))?;
        let found = self.client(control).package(&self.community, &package)?;
        let page = &found.value;
        let catalog = BucketStore::new(self.roots).snapshot(Some(self.game))?;
        let carried = cataloged_packages(self.provider, catalog.all_releases());
        let mut value = self.json();
        value["stale_seconds"] = age(found.stale);
        value["entry"] = entry_json(&page.entry, &carried)?;
        value["description"] = json!(page.description);
        value["versions"] = json!(page.versions);
        print(json, &value, |value| {
            self.print_head(found.stale);
            print_entry(&value["entry"]);
            println!("  {}", page.entry.page_url);
            for version in page.versions.iter().take(SHOWN_VERSIONS) {
                let day = version.released_on.as_deref().unwrap_or("unknown date");
                println!("  {} ({day})", version.version);
            }
            if page.versions.len() > SHOWN_VERSIONS {
                println!(
                    "  and {} more versions",
                    page.versions.len() - SHOWN_VERSIONS
                );
            }
        })
    }

    fn images(&self, urls: Vec<String>, control: &OperationControl, json: bool) -> Result<()> {
        if urls.len() > IMAGE_LIMIT {
            return Err(coded(
                ErrorCode::InvalidArguments,
                format!("one command downloads at most {IMAGE_LIMIT} images"),
            ));
        }
        self.client(control).prune()?;
        let (provider, cache) = (self.provider, self.roots.archive_cache_root().to_path_buf());
        let batch = Batch {
            limit: BATCH_TIME,
            control,
            interrupt: Some(interrupt_token()),
        };
        let images = batch.run(
            urls.iter().cloned().map(Some).collect(),
            move |url: &String| {
                let control = OperationControl::default();
                let client = ProviderClient::new(provider, &HttpTransport, &control, &cache);
                client.image(url)
            },
            |url| {
                coded(
                    ErrorCode::ProviderUnavailable,
                    format!(
                        "the image did not arrive in {} seconds: {url}",
                        BATCH_TIME.as_secs()
                    ),
                )
            },
        )?;
        let images: Vec<Value> = urls
            .iter()
            .zip(&images)
            .map(|(url, image)| match image {
                Some(Ok(image)) => json!({
                    "url": url,
                    "id": image.id,
                    "path": image.path,
                    "type": image.media_type.mime(),
                    "error": null,
                }),
                Some(Err(error)) => json!({"url": url, "error": error_json(error)}),
                None => json!({"url": url, "error": null}),
            })
            .collect();
        print(json, &json!({"images": images}), |value| {
            for image in value["images"].as_array().into_iter().flatten() {
                let url = image["url"].as_str().unwrap_or_default();
                match image["path"].as_str() {
                    Some(path) => println!("{url} {path}"),
                    None => println!(
                        "{url} failed: {}",
                        image["error"]["message"].as_str().unwrap_or_default()
                    ),
                }
            }
        })
    }

    fn print_head(&self, stale: Option<Duration>) {
        println!(
            "{} ({}). {NOT_REVIEWED}.",
            self.provider.name(),
            self.community
        );
        if let Some(age) = stale {
            println!(
                "{} does not answer. This answer is {} minutes old.",
                self.provider.name(),
                age.as_secs() / 60
            );
        }
    }
}

fn error_json(error: &anyhow::Error) -> Value {
    let code = code_of(error).unwrap_or(ErrorCode::DownloadFailed);
    json!({"code": code.as_str(), "message": format!("{error:#}")})
}

fn entry_json(
    entry: &ProviderEntry,
    carried: &BTreeMap<ProviderPackage, Vec<&BucketPackage>>,
) -> Result<Value> {
    let mut value = serde_json::to_value(entry).context("online entry")?;
    let release = carried.get(&entry.package).and_then(|them| them.first());
    value["catalog"] = json!(release.map(|release| {
        json!({"bucket": release.bucket, "mod": release.package.id, "name": release.package.name})
    }));
    Ok(value)
}

fn print_entry(entry: &Value) {
    let text = |name: &str| entry[name].as_str().unwrap_or_default().to_owned();
    let mut facts = Vec::new();
    if let Some(version) = entry["version"].as_str() {
        facts.push(version.to_owned());
    }
    if let Some(count) = entry["downloads"].as_u64() {
        facts.push(format!("{count} downloads"));
    }
    if let Some(count) = entry["rating"].as_u64() {
        facts.push(format!("rating {count}"));
    }
    if let Some(day) = entry["updated_on"].as_str() {
        facts.push(format!("updated {day}"));
    }
    for (name, mark) in [("deprecated", "deprecated"), ("adult", "adult content")] {
        if entry[name] == true {
            facts.push(mark.to_owned());
        }
    }
    println!(
        "{}  {}  ({})",
        text("package"),
        text("name"),
        facts.join(", ")
    );
    println!("  {}", text("summary"));
    if let Some(id) = entry["catalog"]["mod"].as_str() {
        let bucket = entry["catalog"]["bucket"].as_str().unwrap_or_default();
        println!("  The bucket {bucket} has this mod too: {id}");
    }
}
