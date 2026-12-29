use crate::error::{coded, ErrorCode};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PROVIDER_LIMIT: usize = 16;
const NAME_LIMIT: usize = 64;

/// The community of one game on each online provider, from the optional
/// `providers` object of a module.
///
/// A provider that this build does not know stays in the object and has no
/// effect. Lua never receives the object.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct ProviderCommunities(BTreeMap<String, String>);

impl ProviderCommunities {
    /// The community of the game on `provider`, if the module names one.
    #[must_use]
    pub fn get(&self, provider: &str) -> Option<&str> {
        self.0.get(provider).map(String::as_str)
    }

    pub(super) fn validate(&self) -> Result<()> {
        let valid = self.0.len() <= PROVIDER_LIMIT
            && self
                .0
                .iter()
                .all(|(provider, community)| valid_name(provider) && valid_name(community));
        if valid {
            return Ok(());
        }
        Err(coded(
            ErrorCode::ModuleProviderInvalid,
            "MODULE_PROVIDER_INVALID: providers must map at most 16 provider ids to community ids of lowercase letters, digits and hyphens",
        ))
    }
}

pub(crate) fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= NAME_LIMIT
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use crate::game_modules::loader::read_verified_module;
    use std::fs;

    fn community(providers: &str) -> anyhow::Result<Option<String>> {
        let temp = tempfile::tempdir().expect("temp");
        fs::write(
            temp.path().join("module.json"),
            format!(
                r#"{{"game_id":"provider-game","version":"0.1.0","api_version":3,"entrypoint":"main.lua","providers":{providers}}}"#
            ),
        )
        .expect("manifest");
        fs::write(temp.path().join("main.lua"), "return {}").expect("script");
        let (module, _) = read_verified_module(temp.path())?;
        Ok(module.providers().get("thunderstore").map(str::to_owned))
    }

    #[test]
    fn a_module_names_its_community_and_unknown_providers_have_no_effect() {
        let found = community(r#"{"thunderstore":"lethal-company","later":"game"}"#);
        assert_eq!(found.expect("valid").as_deref(), Some("lethal-company"));
        assert_eq!(community(r#"{"later":"game"}"#).expect("valid"), None);
        assert_eq!(community("{}").expect("valid"), None);
    }

    #[test]
    fn unsafe_community_names_are_refused() {
        for providers in [
            r#"{"thunderstore":""}"#,
            r#"{"thunderstore":"../valheim"}"#,
            r#"{"thunderstore":"Valheim"}"#,
            r#"{"thunderstore":"valheim?page=2"}"#,
            r#"{"Thunder Store":"valheim"}"#,
        ] {
            let error = format!("{:#}", community(providers).expect_err(providers));
            assert!(error.starts_with("MODULE_PROVIDER_INVALID:"), "{error}");
        }
    }
}
