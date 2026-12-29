use std::fs;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const MIN_RATIO: f64 = 4.5;

fn tokens() -> String {
    let path = Path::new(ROOT).join("ui/css/tokens.css");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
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
