use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    let path = Path::new(ROOT).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn hooks_const(name: &str) -> Vec<String> {
    let source = read("../../crates/modn-core/src/themes/hooks.rs");
    let declaration = format!("pub const {name}: &[&str] = &[");
    let start = source
        .find(&declaration)
        .unwrap_or_else(|| panic!("hooks.rs declares {name}"))
        + declaration.len();
    let rest = &source[start..];
    let end = rest
        .find("];")
        .unwrap_or_else(|| panic!("hooks.rs const {name} ends"));
    rest[..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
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
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_ui_files(&path, files);
        } else {
            let text = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"));
            files.push((path, text));
        }
    }
}

fn css_classes() -> BTreeSet<String> {
    let mut classes = BTreeSet::new();
    for (path, text) in ui_files() {
        if !path.extension().is_some_and(|extension| extension == "css") {
            continue;
        }
        let mut rest = text.as_str();
        while let Some(index) = rest.find(".modn-") {
            let after = &rest[index + 1..];
            let name: String = after
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
                .collect();
            rest = &after[name.len()..];
            if !name.is_empty() {
                classes.insert(name);
            }
        }
    }
    classes
}

fn camel_case(kebab: &str) -> String {
    let mut camel = String::new();
    for (index, part) in kebab.split('-').enumerate() {
        if index == 0 {
            camel.push_str(part);
        } else {
            let mut characters = part.chars();
            if let Some(first) = characters.next() {
                camel.extend(first.to_uppercase());
                camel.push_str(characters.as_str());
            }
        }
    }
    camel
}

fn attribute_appears(attribute: &str, ui: &str) -> bool {
    let kebab = attribute.strip_prefix("data-").unwrap_or(attribute);
    let camel = camel_case(kebab);
    ui.contains(&format!("data-{kebab}"))
        || ui.contains(&format!("dataset.{camel}"))
        || ui.contains(&format!("['{camel}']"))
}

fn tokens_define(tokens: &str, property: &str) -> bool {
    tokens
        .lines()
        .map(str::trim)
        .any(|line| line.starts_with(&format!("{property}:")))
}

#[test]
fn stable_hooks_exist_in_the_ui() {
    let classes: BTreeSet<String> = hooks_const("STABLE_CLASSES").into_iter().collect();
    let attributes = hooks_const("STABLE_DATA_ATTRIBUTES");
    let properties = hooks_const("STABLE_CUSTOM_PROPERTIES");
    assert!(!classes.is_empty(), "hooks.rs lists no stable class");
    assert!(
        !attributes.is_empty(),
        "hooks.rs lists no stable data attribute"
    );
    assert!(
        !properties.is_empty(),
        "hooks.rs lists no stable custom property"
    );
    let css = css_classes();
    let ui: String = ui_files()
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    let tokens = read("ui/css/tokens.css");

    let mut missing = Vec::new();
    for class in &classes {
        if !css.contains(class) {
            missing.push(format!(
                "class .{class} is in STABLE_CLASSES but has no rule in ui/css"
            ));
        }
    }
    for attribute in &attributes {
        if !attribute_appears(attribute, &ui) {
            missing.push(format!(
                "attribute [{attribute}] is in STABLE_DATA_ATTRIBUTES but not in ui/"
            ));
        }
    }
    for property in &properties {
        if !tokens_define(&tokens, property) {
            missing.push(format!(
                "property {property} is in STABLE_CUSTOM_PROPERTIES but not defined in ui/css/tokens.css"
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "hooks missing in UI ({}):\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn every_styled_class_is_stable() {
    let stable: BTreeSet<String> = hooks_const("STABLE_CLASSES").into_iter().collect();
    let missing: Vec<String> = css_classes()
        .into_iter()
        .filter(|class| !stable.contains(class))
        .map(|class| format!(".{class} has a rule in ui/css but is missing from STABLE_CLASSES"))
        .collect();
    assert!(
        missing.is_empty(),
        "classes missing from STABLE_CLASSES ({}):\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn protected_hooks_use_the_reserved_prefixes() {
    let stable = hooks_const("STABLE_CLASSES");
    let prefixes = hooks_const("PROTECTED_CLASS_PREFIXES");
    assert!(
        !prefixes.is_empty(),
        "hooks.rs lists no protected class prefix"
    );
    for prefix in &prefixes {
        assert!(
            prefix == "modn-review" || prefix == "modn-approval",
            "protected prefix .{prefix} must be .modn-review or .modn-approval"
        );
    }
    let protected: Vec<&str> = stable
        .iter()
        .map(String::as_str)
        .filter(|class| prefixes.iter().any(|prefix| class.starts_with(prefix)))
        .collect();
    assert!(
        !protected.is_empty(),
        "STABLE_CLASSES lists no protected hook"
    );
    for class in protected {
        assert!(
            class.starts_with("modn-review") || class.starts_with("modn-approval"),
            "protected hook .{class} must start with .modn-review or .modn-approval"
        );
    }
}

#[test]
fn protected_reachable_attributes_are_stable_data_attributes() {
    let stable = hooks_const("STABLE_DATA_ATTRIBUTES");
    let reachable = hooks_const("PROTECTED_REACHABLE_ATTRIBUTES");
    assert!(
        !reachable.is_empty(),
        "hooks.rs lists no protected reachable attribute"
    );
    for attribute in &reachable {
        assert!(
            stable.iter().any(|candidate| candidate == attribute),
            "protected reachable attribute [{attribute}] must be in STABLE_DATA_ATTRIBUTES"
        );
    }
}

#[test]
fn reserved_hooks_stay_inside_their_regions() {
    for (path, text) in ui_files() {
        let relative = path
            .strip_prefix(Path::new(ROOT).join("ui"))
            .expect("a UI path")
            .to_string_lossy()
            .replace('\\', "/");
        if text.contains("modn-review") {
            assert!(
                [
                    "js/details/plan.js",
                    "css/details.css",
                    "css/base.css",
                    "css/protected.css"
                ]
                .contains(&relative.as_str()),
                "{relative} uses the install-review hooks outside their region"
            );
        }
        if text.contains("modn-approval") {
            assert!(
                ["js/library/ask.js", "css/library.css", "css/protected.css"]
                    .contains(&relative.as_str()),
                "{relative} uses the approval hooks outside their region"
            );
        }
    }
}

const PROTECTED_CONTEXT_ELEMENTS: &[(&str, &str, &str)] = &[(
    "modn-prompt",
    "ui/js/prompt.js",
    "layer.className = 'modn-prompt'",
)];

#[test]
fn every_context_element_is_a_context_hook() {
    let prompt = read("ui/js/prompt.js");
    assert!(
        prompt.contains("document.body.append(layer)"),
        "the prompt layer must be a child of <body>, outside .modn-app"
    );
    assert!(
        prompt.contains("showModal()"),
        "the prompt layer must open in the top layer"
    );
    assert!(
        !read("ui/index.html").contains("modn-prompt"),
        "index.html must not place the prompt layer inside .modn-app"
    );

    let context = hooks_const("PROTECTED_CONTEXT_CLASSES");
    assert!(!context.is_empty(), "hooks.rs lists no context hook");
    let mut missing = Vec::new();
    for (classes, file, needle) in PROTECTED_CONTEXT_ELEMENTS {
        let source = read(file);
        if !source.contains(needle) {
            missing.push(format!("{file} no longer builds {needle}"));
            continue;
        }
        for class in classes.split(' ') {
            let reserved = class.starts_with("modn-review") || class.starts_with("modn-approval");
            if !reserved && !context.iter().any(|known| known == class) {
                missing.push(format!(
                    ".{class} in {file} holds a protected region but is not a context hook"
                ));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "context hook problems ({}):\n{}",
        missing.len(),
        missing.join("\n")
    );
}
