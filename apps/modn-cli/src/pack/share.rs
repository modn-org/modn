//! `modn pack share`: serve a pack of the selected installation, with its
//! archives, directly from this PC, and print a ticket for
//! `modn pack import`. The PC must stay online while peers download.

use super::content::{self, ContentArgs, Signer};
use super::peer::{self, Network};
use anyhow::Result;
use clap::Args;
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::interrupt_token;
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Args)]
pub(crate) struct ShareArgs {
    #[command(flatten)]
    content: ContentArgs,
    /// The minisign secret key that signs the pack, from `modn catalog
    /// keygen`. Without it the pack is unsigned.
    #[arg(long)]
    key: Option<PathBuf>,
    /// The environment variable that holds the password of an encrypted key.
    #[arg(long)]
    password_env: Option<String>,
    /// A relay server URL to use instead of the default relays. Repeat for
    /// more relays.
    #[arg(long)]
    relay: Vec<String>,
}

pub(super) fn run(
    args: &ShareArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let network = Network::new(&args.relay)?;
    let secret = peer::secret_key(roots)?;
    let destination = format!("iroh:{}", secret.public());
    let signer = args
        .key
        .as_deref()
        .map(|key| Signer::load(key, args.password_env.as_deref()))
        .transpose()?;
    let content = content::collect(&args.content, roots, requested)?;
    content.confirm_redistribution(&destination, "sharing serves", args.content.yes, roots)?;
    let assets = content.assets(signer.as_ref(), &destination)?;
    let shared: Vec<String> = assets.iter().map(|(name, _)| name.clone()).collect();
    let runtime = peer::runtime()?;
    let serving = runtime.block_on(peer::serve(&network, secret, assets))?;
    let ticket = serving.ticket.to_string();
    if json {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "ticket": ticket,
                "endpoint": serving.router.endpoint().id().to_string(),
                "signer": signer.as_ref().map(Signer::fingerprint).transpose()?,
                "packages": content.pack.packages.len(),
                "shared": shared,
                "left_out": content.left_out,
            }))?
        );
    } else {
        println!(
            "Sharing {} packages and {} archives. Import with:\n  modn pack import {ticket}",
            content.pack.packages.len(),
            content.uploads.len()
        );
    }
    std::io::stdout().flush()?;
    eprintln!("Keep this command running until your peers finish; press Ctrl-C to stop.");
    runtime.block_on(async {
        while !interrupt_token().is_cancelled() {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        serving.router.shutdown().await
    })?;
    Ok(())
}
