use std::fs;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const MIN_RATIO: f64 = 4.5;

fn read(relative: &str) -> String {
    let path = Path::new(ROOT).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn tokens() -> String {
    read("ui/css/tokens.css")
}

fn block<'a>(css: &'a str, selector: &str) -> &'a str {
    let start = css
        .find(selector)
        .unwrap_or_else(|| panic!("tokens.css has no {selector} block"))
        + selector.len();
    let rest = &css[start..];
    let end = rest
        .find('}')
        .unwrap_or_else(|| panic!("the {selector} block has no end"));
    &rest[..end]
}

fn value(block: &str, name: &str) -> String {
    let prefix = format!("{name}: ");
    block
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(&prefix))
        .map(|rest| rest.trim_end_matches(';').to_string())
        .unwrap_or_else(|| panic!("{name} is missing"))
}

fn channel(hex: &str, start: usize) -> f64 {
    u8::from_str_radix(&hex[start..start + 2], 16).expect("hex channel") as f64 / 255.0
}

fn luminance(value: &str) -> f64 {
    let hex = value.strip_prefix('#').expect("hex colour");
    assert_eq!(hex.len(), 6, "opaque hex colour: {value}");
    let linear = |start: usize| {
        let channel = channel(hex, start);
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(0) + 0.7152 * linear(2) + 0.0722 * linear(4)
}

fn ratio(foreground: &str, background: &str) -> f64 {
    let (high, low) = {
        let foreground = luminance(foreground);
        let background = luminance(background);
        if foreground > background {
            (foreground, background)
        } else {
            (background, foreground)
        }
    };
    (high + 0.05) / (low + 0.05)
}

fn assert_readable(mode: &str, foreground: &str, background: &str) {
    let ratio = ratio(foreground, background);
    assert!(
        ratio >= MIN_RATIO,
        "{mode}: {foreground} on {background} has contrast {ratio:.2}"
    );
}

#[test]
fn text_tokens_meet_the_contrast_floor_in_both_modes() {
    let css = tokens();
    for (mode, selector) in [("light", ":root {"), ("dark", "[data-theme=\"dark\"] {")] {
        let block = block(&css, selector);
        for surface in ["--modn-color-surface", "--modn-color-surface-raised"] {
            let background = value(block, surface);
            for text in [
                "--modn-color-text",
                "--modn-color-text-muted",
                "--modn-color-primary",
                "--modn-color-danger",
                "--modn-color-success",
            ] {
                assert_readable(mode, &value(block, text), &background);
            }
        }
        for button in ["--modn-color-primary", "--modn-color-primary-hover"] {
            assert_readable(
                mode,
                &value(block, "--modn-color-on-primary"),
                &value(block, button),
            );
        }
    }
}

fn dims(line: &str) -> bool {
    let line = line.trim();
    (line.starts_with("opacity:") && line != "opacity: 1;")
        || (line.starts_with("filter:") && line.contains("opacity("))
}

#[test]
fn only_disabled_controls_and_pictures_are_dimmed() {
    let mut dimmed = 0;
    for file in ["base", "home", "library", "details", "theme", "protected"] {
        let css = read(&format!("ui/css/{file}.css")).replace("\r\n", "\n");
        for rule in css.split('}') {
            let Some((selector, body)) = rule.split_once('{') else {
                continue;
            };
            if !body.lines().any(dims) {
                continue;
            }
            dimmed += 1;
            for part in selector.split(',').map(str::trim) {
                assert!(
                    part.ends_with(":disabled") || part.ends_with(" .modn-game-card__media"),
                    "{file}.css dims text in {part}"
                );
            }
        }
    }
    assert!(dimmed >= 3, "found {dimmed} dimmed rules");
}

#[test]
fn each_control_state_uses_a_checked_colour_pair() {
    for (file, selector, colour) in [
        (
            "library",
            ".modn-input::placeholder {",
            "color: var(--modn-color-text-muted);",
        ),
        (
            "library",
            ".modn-input,\n.modn-select {",
            "border: 1px solid var(--modn-color-text-muted);",
        ),
        (
            "base",
            ".modn-rail__link:hover {",
            "background: var(--modn-color-surface);\n  box-shadow: inset 0 0 0 1px var(--modn-color-border);",
        ),
        (
            "library",
            ".modn-tab--active {",
            "background: var(--modn-color-surface-raised);\n  color: var(--modn-color-text);",
        ),
        (
            "theme",
            ".modn-theme-button[aria-expanded=\"true\"] {",
            "background: var(--modn-color-surface-raised);\n  color: var(--modn-color-text);",
        ),
    ] {
        let css = read(&format!("ui/css/{file}.css")).replace("\r\n", "\n");
        assert!(block(&css, selector).contains(colour), "{file}: {selector}");
        let rules = css.matches(selector.trim_end_matches(" {")).count();
        assert_eq!(rules, 1, "{file}: another rule changes {selector}");
    }
}

#[test]
fn the_page_is_dark_before_the_scripts_run() {
    assert!(read("ui/index.html").contains("<html lang=\"en\" data-theme=\"dark\">"));
}

#[test]
fn the_protected_copy_uses_the_default_token_colours() {
    let css = tokens();
    let light = block(&css, ":root {");
    let dark = block(&css, "[data-theme=\"dark\"] {");
    let names: Vec<&str> = dark
        .lines()
        .filter_map(|line| line.trim().split_once(": "))
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("--modn-color-"))
        .collect();
    let pairs: Vec<String> = names
        .iter()
        .map(|name| format!("{}, {})", value(light, name), value(dark, name)))
        .collect();
    let protected = read("ui/css/protected.css");
    let mut checked = 0;
    for colour in protected.split("light-dark(").skip(1) {
        checked += 1;
        assert!(
            pairs.iter().any(|pair| colour.starts_with(pair)),
            "protected.css has a colour that is not a token: {}",
            &colour[..18]
        );
    }
    assert!(checked >= 10, "checked {checked} colours");
}
