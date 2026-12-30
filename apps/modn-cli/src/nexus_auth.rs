use crate::progress::Progress;
use anyhow::{bail, Context, Result};
use clap::Subcommand;
use modn_core::acquisition::NexusApiKey;
use modn_core::progress::OperationControl;
use std::env;
use std::io::{self, BufRead};
#[cfg(test)]
use std::sync::Mutex;

#[derive(Subcommand)]
pub(super) enum AuthCommand {
    /// Store, clear or report the Nexus Mods API key.
    Nexus {
        #[command(subcommand)]
        command: NexusAuthCommand,
    },
}

#[derive(Subcommand)]
pub(super) enum NexusAuthCommand {
    /// Read a Nexus API key from stdin and save it in the OS credential store.
    Set,
    /// Remove the saved Nexus API key from the OS credential store.
    Clear,
    /// Report whether a Nexus API key is available.
    Status,
    /// Sign in to Nexus Mods in the browser and save the API key it gives.
    Login {
        /// Print the approval page instead of opening a browser.
        #[arg(long)]
        no_browser: bool,
        /// The application slug that Nexus Mods registered for Modn.
        #[arg(long, value_name = "SLUG", default_value = "modn")]
        application: String,
        /// Seconds to wait for the approval.
        #[arg(long, value_name = "SECONDS", default_value_t = 300)]
        timeout: u64,
    },
}

pub(super) const ENV_VAR: &str = "MODN_NEXUS_API_KEY";
const SERVICE: &str = "modn";
const USER: &str = "nexus-api-key";

pub(super) trait SecretStore {
    fn get(&self) -> Result<Option<String>>;
    fn set(&self, secret: &str) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

pub(super) struct KeyringStore {
    service: String,
    user: String,
}

impl KeyringStore {
    pub(super) fn modn() -> Self {
        Self::new(SERVICE, USER)
    }

    fn new(service: &str, user: &str) -> Self {
        Self {
            service: service.to_owned(),
            user: user.to_owned(),
        }
    }

    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, &self.user)
            .context("the operating system credential store is unavailable")
    }
}

impl SecretStore for KeyringStore {
    fn get(&self) -> Result<Option<String>> {
        match self.entry()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(anyhow::Error::new(error)
                .context("read the Nexus API key from the credential store")),
        }
    }

    fn set(&self, secret: &str) -> Result<()> {
        self.entry()?.set_password(secret).map_err(|error| {
            anyhow::Error::new(error).context("save the Nexus API key to the credential store")
        })
    }

    fn delete(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(anyhow::Error::new(error)
                .context("remove the Nexus API key from the credential store")),
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct MemoryStore {
    secret: Mutex<Option<String>>,
}

#[cfg(test)]
impl MemoryStore {
    fn with_secret(secret: &str) -> Self {
        Self {
            secret: Mutex::new(Some(secret.to_owned())),
        }
    }
}

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn get(&self) -> Result<Option<String>> {
        Ok(self
            .secret
            .lock()
            .expect("memory store lock is not poisoned")
            .clone())
    }

    fn set(&self, secret: &str) -> Result<()> {
        *self
            .secret
            .lock()
            .expect("memory store lock is not poisoned") = Some(secret.to_owned());
        Ok(())
    }

    fn delete(&self) -> Result<()> {
        *self
            .secret
            .lock()
            .expect("memory store lock is not poisoned") = None;
        Ok(())
    }
}

pub(super) fn run(command: &AuthCommand, json: bool, progress: &Progress) -> Result<()> {
    match command {
        AuthCommand::Nexus { command } => match command {
            NexusAuthCommand::Set => set(json),
            NexusAuthCommand::Clear => clear(json),
            NexusAuthCommand::Status => status(json),
            NexusAuthCommand::Login {
                no_browser,
                application,
                timeout,
            } => {
                let sign_in = crate::nexus_sso::SignIn {
                    endpoint: crate::nexus_sso::SSO_ENDPOINT,
                    application,
                    heartbeat: crate::nexus_sso::HEARTBEAT,
                    timeout: std::time::Duration::from_secs(*timeout),
                };
                let mut open = |url: &str| {
                    eprintln!("Approve the sign-in at {url}");
                    if !no_browser {
                        crate::nexus_sso::open_in_browser(url);
                    }
                };
                login_with_control(
                    &KeyringStore::modn(),
                    &sign_in,
                    &mut open,
                    progress.control(),
                )?;
                print_login(json);
                Ok(())
            }
        },
    }
}

fn set(json: bool) -> Result<()> {
    save_key(&KeyringStore::modn(), io::stdin().lock())?;
    if json {
        println!(
            "{}",
            serde_json::json!({"nexus_api_key": "set", "source": "credential_store"})
        );
    } else {
        println!("Nexus API key saved to the credential store.");
    }
    Ok(())
}

fn save_key(store: &dyn SecretStore, reader: impl BufRead) -> Result<()> {
    let key = read_key(reader)?;
    store.set(key.expose_secret())
}

#[cfg(test)]
fn login(
    store: &dyn SecretStore,
    sign_in: &crate::nexus_sso::SignIn<'_>,
    open: &mut dyn FnMut(&str),
) -> Result<()> {
    login_with_control(store, sign_in, open, &OperationControl::default())
}

fn login_with_control(
    store: &dyn SecretStore,
    sign_in: &crate::nexus_sso::SignIn<'_>,
    open: &mut dyn FnMut(&str),
    control: &OperationControl,
) -> Result<()> {
    let key = sign_in.run_with_control(open, control)?;
    store.set(key.expose_secret())
}

fn print_login(json: bool) {
    if json {
        println!(
            "{}",
            serde_json::json!({"nexus_api_key": "set", "source": "credential_store", "method": "sso"})
        );
    } else {
        println!("Signed in to Nexus Mods. The API key is in the credential store.");
    }
}

fn clear(json: bool) -> Result<()> {
    clear_key(&KeyringStore::modn())?;
    if json {
        println!(
            "{}",
            serde_json::json!({"nexus_api_key": "cleared", "source": "credential_store"})
        );
    } else {
        println!("Nexus API key removed from the credential store.");
    }
    Ok(())
}

fn clear_key(store: &dyn SecretStore) -> Result<()> {
    store.delete()
}

fn status(json: bool) -> Result<()> {
    let status = key_status(&KeyringStore::modn(), |name| env::var(name).ok())?;
    print_status(status, json);
    Ok(())
}

fn key_status(store: &dyn SecretStore, env: impl Fn(&str) -> Option<String>) -> Result<KeyStatus> {
    if environment_key_from(env)?.is_some() {
        return Ok(KeyStatus::Environment);
    }
    if store_key(store)?.is_some() {
        return Ok(KeyStatus::Store);
    }
    Ok(KeyStatus::Missing)
}

fn print_status(status: KeyStatus, json: bool) {
    if json {
        let value = match status {
            KeyStatus::Environment => {
                serde_json::json!({"nexus_api_key": "set", "source": ENV_VAR})
            }
            KeyStatus::Store => {
                serde_json::json!({"nexus_api_key": "set", "source": "credential_store"})
            }
            KeyStatus::Missing => serde_json::json!({"nexus_api_key": "not_set"}),
        };
        println!("{value}");
    } else {
        println!("{}", status.line());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyStatus {
    Store,
    Environment,
    Missing,
}

impl KeyStatus {
    fn line(self) -> &'static str {
        match self {
            Self::Store => "Nexus API key: set (credential store)",
            Self::Environment => "Nexus API key: set (MODN_NEXUS_API_KEY)",
            Self::Missing => "Nexus API key: not set",
        }
    }
}

fn read_key(mut reader: impl BufRead) -> Result<NexusApiKey> {
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .context("read the Nexus API key from stdin")?;
    let value = line.trim();
    if value.is_empty() {
        bail!("no Nexus API key on stdin; pipe the key as the first line");
    }
    NexusApiKey::new(value).context("stdin does not contain a valid Nexus API key")
}

fn environment_key_from(env: impl Fn(&str) -> Option<String>) -> Result<Option<NexusApiKey>> {
    match env(ENV_VAR).filter(|value| !value.is_empty()) {
        Some(value) => Ok(Some(
            NexusApiKey::new(&value).context("MODN_NEXUS_API_KEY is not a valid Nexus API key")?,
        )),
        None => Ok(None),
    }
}

fn store_key(store: &dyn SecretStore) -> Result<Option<NexusApiKey>> {
    match store
        .get()
        .context("read the Nexus API key from the credential store")?
    {
        Some(value) if !value.is_empty() => Ok(Some(
            NexusApiKey::new(&value).context("the stored Nexus API key is invalid")?,
        )),
        _ => Ok(None),
    }
}

pub(super) fn resolve_key(
    store: &dyn SecretStore,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Option<NexusApiKey>> {
    match environment_key_from(env)? {
        Some(key) => Ok(Some(key)),
        None => store_key(store),
    }
}

pub(super) const MISSING_KEY: &str =
    "Nexus Mods needs an API key; run `modn auth nexus set` or set MODN_NEXUS_API_KEY.";

pub(super) fn load_key() -> Result<NexusApiKey> {
    #[cfg(test)]
    if let Some(key) = TEST_KEY.with(|cell| cell.borrow().clone()) {
        return match key {
            TestKey::Missing => bail!(MISSING_KEY),
            TestKey::Present(key) => Ok(key),
        };
    }
    resolve_key(&KeyringStore::modn(), |name| env::var(name).ok())?.context(MISSING_KEY)
}

#[cfg(test)]
#[derive(Clone)]
pub(super) enum TestKey {
    Missing,
    Present(NexusApiKey),
}

#[cfg(test)]
thread_local! {
    static TEST_KEY: std::cell::RefCell<Option<TestKey>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
struct TestKeyGuard;

#[cfg(test)]
impl Drop for TestKeyGuard {
    fn drop(&mut self) {
        TEST_KEY.with(|cell| cell.borrow_mut().take());
    }
}

#[cfg(test)]
pub(super) fn with_test_key<T>(key: TestKey, run: impl FnOnce() -> T) -> T {
    TEST_KEY.with(|cell| cell.borrow_mut().replace(key));
    let _guard = TestKeyGuard;
    run()
}

#[cfg(test)]
mod tests;
