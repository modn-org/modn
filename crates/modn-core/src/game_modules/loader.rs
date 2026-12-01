use super::capabilities::{AllowedRoots, ReadProfile};
use super::deploy_data::{invalid as deploy_invalid, DeploySpec};
use super::launch_data::LaunchTargets;
use super::runtime;
use super::store_data::StoreIdentities;
use anyhow::{bail, Context, Result};
use mlua::Table;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Host API revision this build implements. Bucket contract v2 starts at
/// revision 3; earlier revisions are refused.
pub const HOST_API_VERSION: u32 = 3;
/// Oldest host API revision this build accepts. Earlier revisions are refused
/// because contract v2 renamed the Lua hash function from `sha256` to `blake3`.
pub const MIN_HOST_API_VERSION: u32 = 3;
pub(super) const MAX_MANIFEST_BYTES: u64 = 16 * 1024;
pub(super) const MAX_SCRIPT_BYTES: u64 = 256 * 1024;

pub(crate) const fn supported_api_version(version: u32) -> bool {
    version >= MIN_HOST_API_VERSION && version <= HOST_API_VERSION
}

/// Validated identity of one Lua game integration; no installation privileges implied.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameModuleInfo {
    /// Lowercase game identifier supplied by both manifest and script.
    pub game_id: String,
    /// Module version for diagnostics; not a host compatibility guarantee.
    pub version: String,
    pub api_version: u32,
}

/// Declared root for game content that lives outside the game installation.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ContentRootSpec {
    /// Known-folder base name. Only `appdata` is supported.
    pub base: String,
    /// Relative path below the base.
    pub path: String,
}

impl ContentRootSpec {
    fn validate(&self, api_version: u32) -> Result<()> {
        if api_version < 3 {
            bail!("content_root requires api_version 3");
        }
        if self.base != "appdata" {
            bail!(
                "unsupported content_root base {:?}; only \"appdata\" is supported",
                self.base
            );
        }
        if self.path.is_empty()
            || self.path.len() > 256
            || Path::new(&self.path).is_absolute()
            || crate::archive::validated_name(&self.path)
                .map_or(true, |normalized| normalized != self.path)
        {
            bail!(
                "content_root.path must be a relative, safe path below the base: {:?}",
                self.path
            );
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModuleManifest {
    pub(super) game_id: String,
    pub(super) version: String,
    pub(super) api_version: u32,
    pub(super) entrypoint: String,
    #[serde(default)]
    pub(super) min_modn_version: Option<String>,
    #[serde(default)]
    pub(super) content_root: Option<ContentRootSpec>,
    #[serde(default)]
    pub(super) stores: Option<StoreIdentities>,
    #[serde(default)]
    pub(super) launch: Option<LaunchTargets>,
    #[serde(default)]
    pub(super) deploy: Option<DeploySpec>,
}

pub(super) fn bounded_file(path: &Path, root: &Path, limit: u64) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("cannot inspect module file {}", path.display()))?;
    if !metadata.file_type().is_file() || metadata.len() > limit {
        bail!(
            "module file must be regular, unlinked and no larger than {limit} bytes: {}",
            path.display()
        );
    }
    let resolved = path.canonicalize()?;
    if !resolved.starts_with(root) {
        bail!("module file escapes its selected directory");
    }
    let mut bytes = Vec::new();
    File::open(path)
        .with_context(|| format!("cannot open module file {}", path.display()))?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        bail!("module file exceeds {limit}-byte limit");
    }
    Ok(bytes)
}

pub(super) fn valid_game_id(value: &str) -> bool {
    value.len() >= 2
        && value.len() <= 64
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(super) fn valid_version(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value != "."
        && value != ".."
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

pub(super) fn valid_entrypoint(value: &str) -> bool {
    value.len() <= 96
        && value.ends_with(".lua")
        && value != ".lua"
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && value != ".."
        && crate::archive::validated_name(value).is_ok()
}

pub(super) fn validate_manifest(manifest: &ModuleManifest) -> Result<()> {
    if let Some(minimum) = &manifest.min_modn_version {
        let required = Version::parse(minimum).with_context(|| {
            format!(
                "invalid min_modn_version {minimum:?}; expected a semantic version such as 0.3.0"
            )
        })?;
        let running =
            Version::parse(env!("CARGO_PKG_VERSION")).context("invalid Modn build version")?;
        if running.cmp_precedence(&required).is_lt() {
            bail!(
                "module {} needs Modn {required}, you have {running}",
                manifest.game_id
            );
        }
    }
    // A declared deploy object is checked before the shared host API gate so
    // its own version rule reports DEPLOY_MODULE_INVALID, not a generic refusal.
    if let Some(deploy) = &manifest.deploy {
        if manifest.api_version < 3 {
            return Err(deploy_invalid("deploy requires api_version 3"));
        }
        deploy.validate()?;
    }
    if !supported_api_version(manifest.api_version) {
        bail!(
            "incompatible host API: module declares {}, this build supports {}; the module must be republished for bucket contract v2",
            manifest.api_version,
            HOST_API_VERSION
        );
    }
    if let Some(content_root) = &manifest.content_root {
        content_root.validate(manifest.api_version)?;
    }
    if let Some(stores) = &manifest.stores {
        stores.validate()?;
    }
    if let Some(launch) = &manifest.launch {
        launch.validate(
            manifest
                .stores
                .as_ref()
                .unwrap_or(&StoreIdentities::default()),
        )?;
    }
    if !valid_game_id(&manifest.game_id) {
        bail!("invalid module game_id; use lowercase ASCII letters, digits and hyphens");
    }
    if !valid_version(&manifest.version) {
        bail!("invalid module version");
    }
    if !valid_entrypoint(&manifest.entrypoint) {
        bail!("entrypoint must be a single safe .lua filename in the module directory");
    }
    Ok(())
}

fn execute_module(script: &[u8], manifest: &ModuleManifest, roots: AllowedRoots) -> Result<()> {
    let source = std::str::from_utf8(script).context("Lua entrypoint must be UTF-8 source")?;
    if source.contains('\0') {
        bail!("Lua entrypoint cannot contain NUL bytes or binary chunks");
    }
    runtime::evaluate(
        source,
        &manifest.entrypoint,
        manifest.api_version,
        roots,
        ReadProfile::Standard,
        |_, output: Table| {
            let declared_api: u32 = output.get("api_version")?;
            let declared_game: String = output.get("game_id")?;
            let declared_version: Option<String> = output.get("version")?;
            if declared_api != manifest.api_version
                || declared_game != manifest.game_id
                || declared_version.is_some_and(|version| version != manifest.version)
            {
                return Err(mlua::Error::RuntimeError(
                    "Lua module identity or host API disagrees with manifest".into(),
                ));
            }
            Ok(())
        },
    )
}

/// Load a user-selected local module solely to validate its identity and host API.
///
/// The module executes in a new memory- and time-bounded Lua VM with no
/// host filesystem APIs. This is not approval, activation, installation, or
/// a formal security boundary against native VM vulnerabilities.
pub fn check_module(directory: &Path) -> Result<GameModuleInfo> {
    check_module_with_roots(directory, &[])
}

/// Check a local module with explicit, operator-approved read-only roots.
///
/// Root identifiers are opaque Lua indexes, not host path handles. This routine
/// does not create state, write to games, or authorize installation. A directory
/// granted here is only a candidate: game identity is determined by the module.
/// File access checks reject path traversal and linked components. Concurrent
/// external filesystem mutation is not protected by a snapshot.
pub fn check_module_with_roots(
    directory: &Path,
    allowed_roots: &[PathBuf],
) -> Result<GameModuleInfo> {
    let roots = AllowedRoots::validate(allowed_roots)?;
    let (info, script) = read_verified_module(directory)?;
    let manifest = ModuleManifest {
        game_id: info.game_id.clone(),
        version: info.version.clone(),
        api_version: info.api_version,
        entrypoint: info.entrypoint.clone(),
        min_modn_version: None,
        content_root: None,
        stores: None,
        launch: None,
        deploy: None,
    };
    execute_module(script.as_bytes(), &manifest, roots)
        .with_context(|| format!("module {} failed validation", manifest.game_id))?;
    Ok(info.into())
}

/// A game module whose manifest and Lua entrypoint were read and validated.
#[derive(Debug)]
pub struct VerifiedModule {
    pub(super) game_id: String,
    pub(super) version: String,
    pub(super) api_version: u32,
    pub(super) entrypoint: String,
    pub(super) content_root: Option<ContentRootSpec>,
    pub(super) stores: StoreIdentities,
    pub(super) launch: LaunchTargets,
    pub(super) deploy: Option<DeploySpec>,
    pub(super) digest: String,
}

impl VerifiedModule {
    /// The game identity declared by the verified manifest.
    #[must_use]
    pub fn game_id(&self) -> &str {
        &self.game_id
    }

    /// The module version declared by the verified manifest.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The host API version declared by the verified manifest.
    #[must_use]
    pub fn api_version(&self) -> u32 {
        self.api_version
    }

    /// The single Lua entrypoint filename declared by the verified manifest.
    #[must_use]
    pub fn entrypoint(&self) -> &str {
        &self.entrypoint
    }

    /// The content root declared by the module, when it names one.
    #[must_use]
    pub fn content_root(&self) -> Option<&ContentRootSpec> {
        self.content_root.as_ref()
    }

    /// The store identities declared by the module.
    #[must_use]
    pub fn stores(&self) -> &StoreIdentities {
        &self.stores
    }

    /// The launch targets declared by the module.
    #[must_use]
    pub fn launch(&self) -> &LaunchTargets {
        &self.launch
    }

    /// The deploy tool and outputs declared by the module, when it names them.
    #[must_use]
    pub fn deploy(&self) -> Option<&DeploySpec> {
        self.deploy.as_ref()
    }
}

impl From<VerifiedModule> for GameModuleInfo {
    fn from(value: VerifiedModule) -> Self {
        Self {
            game_id: value.game_id,
            version: value.version,
            api_version: value.api_version,
        }
    }
}

pub(super) fn read_verified_module(directory: &Path) -> Result<(VerifiedModule, String)> {
    let metadata = fs::symlink_metadata(directory)
        .with_context(|| format!("cannot inspect game module {}", directory.display()))?;
    if !metadata.file_type().is_dir() {
        bail!("module directory must be a real directory (not a link)");
    }
    let root: PathBuf = directory.canonicalize()?;
    let manifest_bytes = bounded_file(&root.join("module.json"), &root, MAX_MANIFEST_BYTES)?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let script = bounded_file(&root.join(&manifest.entrypoint), &root, MAX_SCRIPT_BYTES)?;
    verified(manifest, &manifest_bytes, &script)
}

fn parse_manifest(bytes: &[u8]) -> Result<ModuleManifest> {
    let manifest: ModuleManifest =
        serde_json::from_slice(bytes).context("invalid module.json manifest")?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn verified(
    manifest: ModuleManifest,
    manifest_bytes: &[u8],
    script: &[u8],
) -> Result<(VerifiedModule, String)> {
    let source = std::str::from_utf8(script).context("Lua entrypoint must be UTF-8 source")?;
    if source.contains('\0') {
        bail!("Lua entrypoint cannot contain NUL bytes or binary chunks");
    }
    Ok((
        VerifiedModule {
            game_id: manifest.game_id,
            version: manifest.version,
            api_version: manifest.api_version,
            entrypoint: manifest.entrypoint,
            content_root: manifest.content_root,
            stores: manifest.stores.unwrap_or_default(),
            launch: manifest.launch.unwrap_or_default(),
            deploy: manifest.deploy,
            digest: module_digest(manifest_bytes, script),
        },
        source.to_owned(),
    ))
}

/// BLAKE3 digest of the exact manifest bytes followed by the entrypoint bytes.
pub(super) fn module_digest(manifest: &[u8], script: &[u8]) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(manifest);
    hash.update(script);
    hash.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deploy_object() -> &'static str {
        r#","deploy":{"tool":"tools/redmod/bin/redMod.exe","args":["deploy"],"outputs":["r6/cache/modded"]}"#
    }

    fn module(api_version: u32, deploy: &str) -> Result<VerifiedModule> {
        let temp = tempfile::tempdir().expect("temp");
        fs::write(
            temp.path().join("module.json"),
            format!(
                r#"{{"game_id":"deploy-game","version":"0.1.0","api_version":{api_version},"entrypoint":"main.lua"{deploy}}}"#
            ),
        )
        .expect("manifest");
        fs::write(
            temp.path().join("main.lua"),
            r#"return { game_id = "deploy-game", api_version = mods_host.api_version }"#,
        )
        .expect("script");
        read_verified_module(temp.path()).map(|(module, _)| module)
    }

    #[test]
    fn reads_a_declared_deploy_object() {
        let module = module(3, deploy_object()).expect("valid deploy");
        let deploy = module.deploy().expect("declared deploy");
        assert_eq!(deploy.tool(), "tools/redmod/bin/redMod.exe");
        assert_eq!(deploy.args(), ["deploy".to_owned()]);
        assert_eq!(deploy.outputs(), ["r6/cache/modded".to_owned()]);
    }

    #[test]
    fn a_module_without_deploy_returns_none() {
        let module = module(3, "").expect("module without deploy");
        assert!(module.deploy().is_none());
    }

    #[test]
    fn deploy_requires_api_version_3() {
        let error = module(2, deploy_object()).expect_err("api_version 2 deploy");
        assert_eq!(
            crate::error::code_of(&error),
            Some(crate::error::ErrorCode::DeployModuleInvalid)
        );
        assert!(
            format!("{error:#}")
                .starts_with("DEPLOY_MODULE_INVALID: deploy requires api_version 3"),
            "{error:#}"
        );
    }

    #[test]
    fn an_invalid_deploy_object_is_refused() {
        let error =
            module(3, r#","deploy":{"tool":"Game.exe","outputs":[]}"#).expect_err("empty outputs");
        assert_eq!(
            crate::error::code_of(&error),
            Some(crate::error::ErrorCode::DeployModuleInvalid)
        );
        assert!(format!("{error:#}").contains("deploy.outputs"), "{error:#}");
    }
}
