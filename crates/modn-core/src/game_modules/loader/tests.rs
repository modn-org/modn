use super::*;
use std::fs;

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

fn nexus_module(extra: &str) -> Result<VerifiedModule> {
    let temp = tempfile::tempdir().expect("temp");
    fs::write(
        temp.path().join("module.json"),
        format!(
            r#"{{"game_id":"nexus-game","version":"0.1.0","api_version":3,"entrypoint":"main.lua"{extra}}}"#
        ),
    )
    .expect("manifest");
    fs::write(
        temp.path().join("main.lua"),
        r#"return { game_id = "nexus-game", api_version = mods_host.api_version }"#,
    )
    .expect("script");
    read_verified_module(temp.path()).map(|(module, _)| module)
}

#[test]
fn a_module_may_declare_or_omit_a_nexus_domain() {
    let module = nexus_module(r#","nexus_domain":"cyberpunk2077""#).expect("valid nexus_domain");
    assert_eq!(
        module.nexus_domain().map(|domain| domain.as_str()),
        Some("cyberpunk2077")
    );
    let module = nexus_module("").expect("omitted nexus_domain");
    assert_eq!(module.nexus_domain(), None);
}

#[test]
fn lua_never_receives_the_nexus_domain() {
    let temp = tempfile::tempdir().expect("temp");
    fs::write(
        temp.path().join("module.json"),
        r#"{"game_id":"nexus-game","version":"0.1.0","api_version":3,"entrypoint":"main.lua","nexus_domain":"cyberpunk2077"}"#,
    )
    .expect("manifest");
    fs::write(
        temp.path().join("main.lua"),
        r#"if mods_host.nexus_domain ~= nil then error("nexus_domain leaked to Lua") end return { game_id = "nexus-game", api_version = mods_host.api_version }"#,
    )
    .expect("script");
    check_module(temp.path()).expect("module runs without Lua exposure");
}

#[test]
fn a_malformed_nexus_domain_is_refused() {
    let long = "a".repeat(65);
    for domain in [
        "",
        "Cyberpunk2077",
        "cyber_punk",
        "cyber punk",
        "-cyberpunk",
        "cyberpunk-",
        long.as_str(),
    ] {
        let extra = format!(r#","nexus_domain":"{domain}""#);
        let error = nexus_module(&extra).expect_err(domain);
        assert_eq!(
            crate::error::code_of(&error),
            Some(crate::error::ErrorCode::ModuleNexusDomainInvalid),
            "{domain}"
        );
        let message = format!("{error:#}");
        assert!(
            message.starts_with("MODULE_NEXUS_DOMAIN_INVALID:"),
            "{domain}: {message}"
        );
    }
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
