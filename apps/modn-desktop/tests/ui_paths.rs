use std::fs;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    let path = Path::new(ROOT).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

#[test]
fn installation_text_hides_the_windows_verbatim_prefix() {
    let library = format!(
        "{}{}",
        read("ui/js/library/header.js"),
        read("ui/js/library/dom.js")
    );
    for call in [
        "displayPath(ctx.path)",
        "option.textContent = displayPath(game.path)",
        "element('a', 'modn-link', displayPath(game.path))",
        "option.value = game.path",
    ] {
        assert!(library.contains(call), "the Library must use {call}");
    }
}

#[test]
fn card_text_hides_the_windows_verbatim_prefix() {
    let card = read("ui/js/home/card.js");
    for call in [
        "const path = displayPath(entry.path)",
        "'modn-game-card__path', displayPath(entry.path)",
        "${displayPath(entry.path)} from Modn",
    ] {
        assert!(card.contains(call), "card.js must use {call}");
    }
}
