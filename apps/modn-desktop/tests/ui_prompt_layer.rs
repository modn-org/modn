use crate::ui_layers::{app_body, layer_body, rules, strip_comments, stylesheet};

fn declarations_of(selector: &str) -> Vec<(String, String)> {
    let cleaned = strip_comments(&stylesheet("protected.css"));
    rules(layer_body(&cleaned, "protected"))
        .into_iter()
        .find(|rule| rule.selector == selector)
        .unwrap_or_else(|| panic!("protected.css must style {selector}"))
        .declarations
}

#[test]
fn the_prompt_layer_resets_every_inherited_property_a_theme_can_set() {
    let declared = declarations_of(".modn-prompt");
    for required in [
        "background-color",
        "color",
        "font",
        "letter-spacing",
        "outline-color",
        "overflow-wrap",
        "text-align",
        "text-indent",
        "text-shadow",
        "text-transform",
        "visibility",
        "white-space",
        "width",
        "word-spacing",
    ] {
        assert!(
            declared.iter().any(|(property, _)| property == required),
            ".modn-prompt must set {required} in protected.css"
        );
    }
}

#[test]
fn every_element_in_the_prompt_layer_gets_application_colours() {
    let declared = declarations_of(".modn-prompt *");
    for required in ["background-color", "border-color", "color", "outline-color"] {
        assert!(
            declared.iter().any(|(property, _)| property == required),
            ".modn-prompt * must set {required} in protected.css"
        );
    }
}

#[test]
fn protected_text_uses_generic_fonts_a_theme_cannot_redefine() {
    let cleaned = strip_comments(&stylesheet("protected.css"));
    let mut checked = 0;
    for rule in rules(layer_body(&cleaned, "protected")) {
        for (property, value) in rule.declarations {
            if property == "font" || property == "font-family" {
                checked += 1;
                assert!(
                    value.ends_with("system-ui, sans-serif") && !value.contains(['"', '\'']),
                    "{} names a font that @font-face can redefine: {value}",
                    rule.selector
                );
            }
        }
    }
    assert_eq!(checked, 2, "the prompt and its content each set a font");
}

#[test]
fn protected_colours_match_the_default_tokens() {
    let tokens = strip_comments(&stylesheet("tokens.css"));
    let scheme = |selector: &str| -> Vec<(String, String)> {
        rules(&app_body(&tokens, "tokens.css"))
            .into_iter()
            .find(|rule| rule.selector == selector)
            .unwrap_or_else(|| panic!("tokens.css must define {selector}"))
            .declarations
    };
    let dark = scheme("[data-theme=\"dark\"]");
    let pairs: Vec<String> = scheme(":root")
        .into_iter()
        .filter(|(name, _)| name.starts_with("--modn-color-"))
        .map(|(name, light)| {
            let (_, dark) = dark
                .iter()
                .find(|(other, _)| *other == name)
                .unwrap_or_else(|| panic!("{name} has no dark value"));
            format!("light-dark({light}, {dark})")
        })
        .collect();
    let css = stylesheet("protected.css");
    let used: Vec<&str> = css
        .match_indices("light-dark(")
        .map(|(start, _)| {
            let end = css[start..].find(')').expect("closed light-dark()");
            &css[start..=start + end]
        })
        .collect();
    assert!(!used.is_empty(), "protected.css must set both schemes");
    for colour in used {
        assert!(
            pairs.iter().any(|pair| pair == colour),
            "{colour} is not a default colour pair in tokens.css"
        );
    }
}
