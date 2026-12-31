use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: http://modn-theme.localhost http://modn-media.localhost; font-src 'self' http://modn-theme.localhost; connect-src ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";
const THEME_ORIGIN: &str = "http://modn-theme.localhost";
const MEDIA_ORIGIN: &str = "http://modn-media.localhost";

fn read(relative: &str) -> String {
    let path = Path::new(ROOT).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn ui_files() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    collect_ui_files(&Path::new(ROOT).join("ui"), &mut files);
    files.sort_by(|left, right| left.0.cmp(&right.0));
    files
}

fn collect_ui_files(directory: &Path, files: &mut Vec<(PathBuf, String)>) {
    let entries = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("cannot list {directory:?}: {error}"));
    for entry in entries {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        if path.is_dir() {
            collect_ui_files(&path, files);
        } else {
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"));
            files.push((path, text));
        }
    }
}

fn css_files() -> Vec<(PathBuf, String)> {
    ui_files()
        .into_iter()
        .filter(|(path, _)| path.extension().is_some_and(|ext| ext == "css"))
        .collect()
}

fn js_files() -> Vec<(PathBuf, String)> {
    ui_files()
        .into_iter()
        .filter(|(path, _)| path.extension().is_some_and(|ext| ext == "js"))
        .collect()
}

#[test]
fn tauri_config_matches_the_security_decisions() {
    let config: Value = serde_json::from_str(&read("tauri.conf.json")).expect("valid config");
    assert_eq!(config["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(config["app"]["security"]["csp"].as_str(), Some(CSP));
    assert_eq!(config["build"]["frontendDist"].as_str(), Some("ui"));
    assert_eq!(config["bundle"]["active"].as_bool(), Some(false));
    assert_eq!(config["app"]["withGlobalTauri"].as_bool(), Some(true));
    assert_eq!(config["app"]["windows"][0]["title"].as_str(), Some("Modn"));
}

#[test]
fn bundle_config_enables_nsis_with_cli_sidecar_and_notices() {
    let bundle_cfg: Value =
        serde_json::from_str(&read("tauri.bundle.conf.json")).expect("valid bundle config");
    assert!(
        bundle_cfg.get("app").is_none(),
        "bundle overlay must not override app security settings"
    );
    let bundle = &bundle_cfg["bundle"];
    assert_eq!(bundle["active"].as_bool(), Some(true));
    assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
    assert_eq!(bundle["externalBin"], serde_json::json!(["binaries/modn"]));
    assert_eq!(
        bundle["windows"]["nsis"]["installMode"].as_str(),
        Some("currentUser")
    );
    assert_eq!(
        bundle["resources"]["THIRD_PARTY_NOTICES.md"].as_str(),
        Some("THIRD_PARTY_NOTICES.md")
    );
    assert_eq!(
        bundle["resources"]["../../LICENSE"].as_str(),
        Some("LICENSE")
    );
}

#[test]
fn icon_ico_has_multi_resolution_png_frames() {
    let bytes = fs::read(Path::new(ROOT).join("icons/icon.ico"))
        .expect("read apps/modn-desktop/icons/icon.ico");
    assert!(bytes.len() >= 6, "icon.ico must have a 6-byte header");
    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let icon_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    assert_eq!(reserved, 0);
    assert_eq!(icon_type, 1);
    assert!(count >= 4, "icon.ico must have multiple resolutions");
    assert!(bytes.len() >= 6 + count * 16);

    let mut sizes = Vec::new();
    for index in 0..count {
        let entry = &bytes[6 + index * 16..6 + (index + 1) * 16];
        let width = if entry[0] == 0 {
            256
        } else {
            usize::from(entry[0])
        };
        let height = if entry[1] == 0 {
            256
        } else {
            usize::from(entry[1])
        };
        assert_eq!(width, height, "icon entry must be square");
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        assert!(offset + size <= bytes.len());
        assert_eq!(
            &bytes[offset..offset + 8],
            b"\x89PNG\r\n\x1a\n",
            "icon entry {width}x{height} must contain a PNG payload"
        );
        sizes.push(width);
    }
    for required in [16, 32, 48, 256] {
        assert!(
            sizes.contains(&required),
            "icon.ico missing required {required}px frame (found {sizes:?})"
        );
    }
}

#[test]
fn installer_hooks_define_postinstall_and_preuninstall() {
    let hooks = read("installer/hooks.nsh");
    assert!(hooks.contains("!macro NSIS_HOOK_POSTINSTALL"));
    assert!(hooks.contains("bucket update"));
    assert!(hooks.contains("!macro NSIS_HOOK_PREUNINSTALL"));
    assert!(hooks.contains("$UpdateMode <> 1"));
    assert!(hooks.contains("--unregister-nxm-handler --silent"));
}

fn csp_directives(csp: &str) -> Vec<(String, Vec<String>)> {
    csp.split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut tokens = part.split_whitespace().map(str::to_string);
            let name = tokens.next().expect("a directive has a name");
            (name, tokens.collect())
        })
        .collect()
}

fn directive<'a>(directives: &'a [(String, Vec<String>)], name: &str) -> Vec<&'a str> {
    let (_, values) = directives
        .iter()
        .find(|(directive, _)| directive == name)
        .unwrap_or_else(|| panic!("{name} is missing from the policy"));
    values.iter().map(String::as_str).collect()
}

#[test]
fn the_linux_policy_differs_only_in_the_two_asset_origins() {
    let config: Value = serde_json::from_str(&read("tauri.linux.conf.json")).expect("valid config");
    let expected = CSP
        .replace(THEME_ORIGIN, "modn-theme:")
        .replace(MEDIA_ORIGIN, "modn-media:");
    assert_eq!(
        config["app"],
        serde_json::json!({ "security": { "csp": expected } })
    );
    assert_eq!(
        config["bundle"],
        serde_json::json!({ "icon": ["icons/icon.png"] })
    );
}

#[test]
fn csp_allows_the_theme_origin_for_images_and_fonts_only() {
    let config: Value = serde_json::from_str(&read("tauri.conf.json")).expect("valid config");
    let csp = config["app"]["security"]["csp"]
        .as_str()
        .expect("the app sets a policy");
    let directives = csp_directives(csp);
    assert_eq!(
        directive(&directives, "img-src"),
        ["'self'", "data:", THEME_ORIGIN, MEDIA_ORIGIN],
        "img-src must add exactly the theme and media origins"
    );
    assert_eq!(
        directive(&directives, "font-src"),
        ["'self'", THEME_ORIGIN],
        "font-src must add exactly the theme origin"
    );
    let mentioning: Vec<&str> = directives
        .iter()
        .filter(|(_, values)| values.iter().any(|value| value == THEME_ORIGIN))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        mentioning,
        ["img-src", "font-src"],
        "the theme origin must appear in no other directive"
    );
    for name in ["script-src", "style-src"] {
        assert_eq!(
            directive(&directives, name),
            ["'self'"],
            "{name} must stay restricted to the app"
        );
    }
    assert!(
        !csp.contains("unsafe-inline") && !csp.contains("unsafe-eval"),
        "the policy must not allow inline or eval"
    );
    assert!(!csp.contains('*'), "the policy must not grant a wildcard");
    assert!(
        !directive(&directives, "connect-src").contains(&THEME_ORIGIN),
        "the webview must not connect to the theme origin"
    );
    let media: Vec<&str> = directives
        .iter()
        .filter(|(_, values)| values.iter().any(|value| value == MEDIA_ORIGIN))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(media, ["img-src"], "the media origin serves images only");
}

#[test]
fn ui_assets_have_no_remote_or_inline_content() {
    for (path, text) in ui_files() {
        assert!(
            !text.contains("http://") && !text.contains("https://"),
            "{path:?} must not reference a remote origin"
        );
        assert!(
            !text.to_ascii_lowercase().contains("style="),
            "{path:?} must not use a style attribute"
        );
        assert!(
            !text.to_ascii_lowercase().contains("<style"),
            "{path:?} must not use an inline style element"
        );
        assert!(
            !has_event_handler(&text),
            "{path:?} must not use on* attributes"
        );
        assert_scripts_are_external(&path, &text);
    }
}

fn assert_scripts_are_external(path: &Path, text: &str) {
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(start) = lower[cursor..].find("<script") {
        let start = cursor + start;
        let end = lower[start..]
            .find('>')
            .unwrap_or_else(|| panic!("unterminated script tag in {path:?}"));
        let tag = &lower[start..start + end + 1];
        assert!(tag.contains("src="), "{path:?} has an inline script tag");
        let body_start = start + end + 1;
        let close = lower[body_start..]
            .find("</script")
            .unwrap_or_else(|| panic!("unterminated script element in {path:?}"));
        let body = text[body_start..body_start + close].trim();
        assert!(body.is_empty(), "{path:?} has an inline script body");
        cursor = body_start + close + "</script".len();
    }
}

fn has_event_handler(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(open) = rest.find('<') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            break;
        };
        for token in after[..close].split_whitespace() {
            if let Some(equals) = token.find('=') {
                let name = token[..equals].trim_end_matches('/');
                let letters = name.strip_prefix("on").unwrap_or_default();
                if !letters.is_empty() && letters.bytes().all(|byte| byte.is_ascii_lowercase()) {
                    return true;
                }
            }
        }
        rest = &after[close + 1..];
    }
    false
}

#[test]
fn css_variables_are_defined_in_tokens() {
    let tokens = read("ui/css/tokens.css");
    let mut definitions = Vec::new();
    for line in tokens.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("--modn-")
            && let Some((name, _)) = rest.split_once(':')
        {
            definitions.push(format!("--modn-{name}"));
        }
    }
    assert!(!definitions.is_empty(), "tokens.css defines no variables");
    for (path, text) in css_files() {
        for usage in var_usages(&text) {
            assert!(
                definitions.iter().any(|definition| definition == &usage),
                "{path:?} uses undefined {usage}"
            );
        }
    }
}

fn var_usages(text: &str) -> Vec<String> {
    let mut usages = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find("var(--modn-") {
        let after = &rest[index + "var(".len()..];
        let Some(end) = after.find(')') else {
            break;
        };
        usages.push(after[..end].to_string());
        rest = &after[end..];
    }
    usages
}

#[test]
fn relative_javascript_imports_resolve() {
    for (path, text) in js_files() {
        let directory = path.parent().expect("javascript file has a directory");
        for specifier in relative_imports(&text) {
            let target = directory.join(&specifier);
            assert!(target.is_file(), "{path:?} imports missing {specifier}");
        }
    }
}

fn relative_imports(text: &str) -> Vec<String> {
    let mut imports = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find("from '") {
        let after = &rest[index + "from '".len()..];
        let Some(end) = after.find('\'') else {
            break;
        };
        let specifier = &after[..end];
        if let Some(relative) = specifier.strip_prefix("./") {
            imports.push(relative.to_string());
        }
        rest = &after[end..];
    }
    imports
}

#[test]
fn capability_grants_no_plugin_permissions() {
    let capability: Value =
        serde_json::from_str(&read("capabilities/default.json")).expect("valid capability");
    let permissions = capability["permissions"]
        .as_array()
        .expect("permissions array");
    for permission in permissions {
        let permission = permission.as_str().expect("permission string");
        let lower = permission.to_ascii_lowercase();
        for prefix in ["dialog:", "fs:", "shell:", "http:"] {
            assert!(
                !lower.starts_with(prefix),
                "capability must not grant {permission}"
            );
        }
        assert!(
            permission == "core:default" || permission.starts_with("allow-"),
            "capability grants unexpected {permission}"
        );
    }
    let windows = capability["windows"].as_array().expect("windows array");
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].as_str(), Some("main"));
}

#[test]
fn manifest_names_no_remote_plugins() {
    let manifest = read("Cargo.toml");
    for forbidden in ["tauri-plugin-fs", "tauri-plugin-shell", "tauri-plugin-http"] {
        assert!(!manifest.contains(forbidden), "manifest names {forbidden}");
    }
}
