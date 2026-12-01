use std::fs;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    let path = Path::new(ROOT).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn rule_declares(css: &str, selector: &str, declaration: &str) -> bool {
    css.split('}')
        .any(|block| block.contains(selector) && block.contains(declaration))
}

#[test]
fn progress_fill_sits_on_the_button_bottom_edge() {
    let css = read("ui/css/library.css");
    for declaration in [
        "position: absolute;",
        "bottom: 0;",
        "height: var(--modn-space-xs);",
    ] {
        assert!(
            rule_declares(&css, ".modn-op__progress", declaration),
            "the progress track must declare {declaration}"
        );
    }
    assert!(
        rule_declares(
            &css,
            ".modn-op__bar",
            "background: var(--modn-color-on-primary);"
        ),
        "the fill must use the button text colour"
    );
    let op = read("ui/js/op-button.js");
    assert!(
        op.contains("button.append(caption, progress);"),
        "the progress track must live inside the operation button"
    );
}
