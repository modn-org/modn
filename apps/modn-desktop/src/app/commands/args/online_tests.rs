use super::THUMBNAIL_BATCH_LIMIT;
use super::online::{OnlineSearch, categories, images, search, show, source};
use super::tests::strings;
use serde_json::{Value, json};

fn wanted(value: Value) -> Result<OnlineSearch, serde_json::Error> {
    serde_json::from_value(value)
}

fn plain() -> Value {
    json!({"text": "", "categories": [], "sort": "updated", "page": 1,
        "deprecated": false, "adult": false})
}

#[test]
fn a_search_passes_every_filter_as_a_value() {
    let every = json!({"text": " --adult ", "categories": ["17", "--json"], "sort": "downloads",
        "page": 3, "deprecated": true, "adult": true});
    let args = search("valheim", &wanted(every).expect("search")).expect("args");
    assert_eq!(
        strings(args),
        [
            "--game",
            "valheim",
            "online",
            "search",
            "--sort=downloads",
            "--page=3",
            "--category=17",
            "--category=--json",
            "--deprecated",
            "--adult",
            "--",
            "--adult",
        ]
    );
    let args = search("valheim", &wanted(plain()).expect("search")).expect("args");
    assert_eq!(strings(args)[4..], ["--sort=updated", "--page=1"]);
}

#[test]
fn a_search_accepts_every_order_and_nothing_else() {
    for sort in ["updated", "newest", "downloads", "rating"] {
        let mut value = plain();
        value["sort"] = sort.into();
        let args = search("valheim", &wanted(value).expect(sort)).expect("args");
        assert!(strings(args).contains(&format!("--sort={sort}")));
    }
    for (field, bad) in [
        ("sort", json!("--yes")),
        ("page", json!(-1)),
        ("extra", json!(1)),
    ] {
        let mut value = plain();
        value[field] = bad;
        assert!(wanted(value).is_err(), "{field}");
    }
}

#[test]
fn online_commands_keep_names_and_addresses_apart_from_options() {
    let named = strings(show("valheim", "--help").expect("args"));
    assert_eq!(named[2..], ["online", "show", "--", "--help"]);
    let urls = vec!["--json".to_string()];
    let loaded = strings(images("valheim", &urls).expect("args"));
    assert_eq!(loaded[2..], ["online", "images", "--", "--json"]);
    assert_eq!(
        strings(source("valheim").expect("args"))[2..],
        ["online", "source"]
    );
    assert_eq!(
        strings(categories("valheim").expect("args"))[2..],
        ["online", "categories"]
    );
    assert!(source("--state-dir").is_err());
    assert!(images("valheim", &[]).is_err());
    assert!(images("valheim", &vec![String::new(); THUMBNAIL_BATCH_LIMIT + 1]).is_err());
}
