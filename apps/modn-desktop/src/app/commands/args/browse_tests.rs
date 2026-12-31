use super::browse::{BrowseFilters, browse};
use super::tests::{game, strings};
use serde_json::{Value, json};

fn filters(value: Value) -> Result<BrowseFilters, serde_json::Error> {
    serde_json::from_value(value)
}

fn plain() -> Value {
    json!({"text": "", "tags": [], "state": null, "sort": "name", "page": 1, "pageSize": 30})
}

#[test]
fn browse_passes_every_filter_as_a_value() {
    let every = json!({"text": " --yes ", "tags": ["ui", "--json"], "state": "not-installed",
        "sort": "required", "page": 3, "pageSize": 10});
    assert_eq!(
        strings(browse(&game(), &filters(every).expect("filters"))),
        [
            "--game",
            "balatro",
            "browse",
            "--path",
            r"C:\games\balatro",
            "--sort=required",
            "--page=3",
            "--page-size=10",
            "--state=not-installed",
            "--tag=ui",
            "--tag=--json",
            "--",
            "--yes",
        ]
    );
    assert_eq!(
        strings(browse(&game(), &filters(plain()).expect("filters"))).len(),
        8
    );
}

#[test]
fn browse_accepts_every_state_and_order_and_nothing_else() {
    for (field, values) in [
        (
            "state",
            vec!["installed", "not-installed", "update-available"],
        ),
        (
            "sort",
            vec!["name", "featured", "updated", "new", "required"],
        ),
    ] {
        for name in values {
            let mut value = plain();
            value[field] = name.into();
            let args = strings(browse(&game(), &filters(value).expect(name)));
            assert!(args.contains(&format!("--{field}={name}")), "{args:?}");
        }
        let mut value = plain();
        value[field] = "--yes".into();
        assert!(filters(value).is_err(), "{field}");
    }
}
