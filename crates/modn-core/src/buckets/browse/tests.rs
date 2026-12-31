use super::{BrowseCounts, BrowsePage, BrowseQuery, BrowseSort, BrowseState, BrowseTag};
use crate::buckets::{BucketCollection, BucketPackage, BucketSnapshot};
use crate::transactions::{CatalogReference, ManagedPackage};
use serde_json::{json, Value};

const GAME: &str = "test-game";
const CURRENT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OLD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn release(bucket: &str, id: &str, fields: &Value) -> BucketPackage {
    let mut value = json!({
        "schema_version": 2,
        "id": id,
        "game": GAME,
        "name": id,
        "version": "2.0",
        "blake3": CURRENT,
        "sources": [{"kind": "manual", "filename": "a.zip"}],
    });
    for (key, field) in fields.as_object().expect("fields") {
        value[key] = field.clone();
    }
    BucketPackage {
        bucket: bucket.to_owned(),
        package: serde_json::from_value(value).expect("package manifest"),
    }
}

fn installed(id: &str, bucket: Option<&str>, version: &str, pinned: bool) -> ManagedPackage {
    ManagedPackage {
        id: format!("package-{id}"),
        pinned,
        game_installation: "game".into(),
        archive_blake3: if version == "1.0" { OLD } else { CURRENT }.to_owned(),
        files: Vec::new(),
        directories: Vec::new(),
        catalog: bucket.map(|bucket| CatalogReference::new(bucket.into(), GAME.into(), id.into())),
        nexus: None,
        provider: None,
        mod_id: Some(id.to_owned()),
        version: Some(version.to_owned()),
        source: None,
        declarations: None,
    }
}

fn featured(bucket: &str, mods: &[&str]) -> BucketCollection {
    BucketCollection {
        bucket: bucket.to_owned(),
        collection: serde_json::from_value(json!({
            "schema_version": 1,
            "id": "featured",
            "game": GAME,
            "name": "Featured",
            "summary": "Picked mods",
            "mods": mods,
        }))
        .expect("collection"),
    }
}

fn catalog() -> BucketSnapshot {
    BucketSnapshot::new(
        vec![
            release(
                "main",
                "alpha",
                &json!({"name": "Zebra", "tags": ["ui", "tools"], "released_on": "2026-01-02"}),
            ),
            release(
                "main",
                "beta",
                &json!({"name": "apple", "tags": ["ui"], "dependencies": ["gamma"],
                    "released_on": "2026-03-04", "listed_on": "2026-01-01"}),
            ),
            release(
                "main",
                "gamma",
                &json!({"name": "Mango", "tags": ["library"], "listed_on": "2026-02-02"}),
            ),
            release(
                "extra",
                "alpha",
                &json!({"name": "Zebra", "tags": ["tools"], "dependencies": ["gamma"]}),
            ),
            release("main", "elsewhere", &json!({"game": "other-game"})),
        ],
        vec![release("main", "alpha", &json!({"version": "1.0"}))],
    )
    .with_collections(vec![
        featured("extra", &["gamma"]),
        featured("main", &["alpha", "beta"]),
    ])
}

fn packages() -> Vec<ManagedPackage> {
    vec![
        installed("alpha", Some("main"), "1.0", false),
        installed("beta", Some("main"), "2.0", false),
        installed("own-mod", None, "0.1", false),
    ]
}

fn names(page: &BrowsePage) -> Vec<String> {
    page.items
        .iter()
        .map(|item| {
            let bucket = item.release.as_ref().map_or("-", |r| r.bucket.as_str());
            format!("{bucket}/{}", item.name)
        })
        .collect()
}

fn browse(query: &BrowseQuery) -> BrowsePage {
    catalog().browse(GAME, &packages(), query)
}

fn sorted_by(sort: BrowseSort) -> Vec<String> {
    names(&browse(&BrowseQuery {
        sort,
        ..BrowseQuery::default()
    }))
}

#[test]
fn releases_and_own_packages_are_joined_by_bucket_and_mod() {
    let page = browse(&BrowseQuery::default());

    assert_eq!(
        names(&page),
        [
            "main/apple",
            "main/Mango",
            "-/own-mod",
            "extra/Zebra",
            "main/Zebra"
        ]
    );
    let joined: Vec<_> = page
        .items
        .iter()
        .map(|item| item.package.as_ref().map(|package| package.id.as_str()))
        .collect();
    assert_eq!(
        joined,
        [
            Some("package-beta"),
            None,
            Some("package-own-mod"),
            None,
            Some("package-alpha")
        ]
    );
    let counts = BrowseCounts {
        all: 5,
        installed: 3,
        not_installed: 2,
        update_available: 1,
    };
    assert_eq!((page.total, page.game, page.states), (5, counts, counts));
}

#[test]
fn a_package_without_a_bucket_never_matches_a_release_or_another_package() {
    let mut second = installed("beta", None, "3.0", false);
    second.id = "package-second".into();
    let packages = [installed("beta", None, "2.0", false), second];
    let page = catalog().browse(GAME, &packages, &BrowseQuery::default());

    let owned: Vec<_> = page
        .items
        .iter()
        .filter_map(|item| Some((item.release.is_some(), item.package.as_ref()?.id.as_str())))
        .collect();
    assert_eq!(owned, [(false, "package-beta"), (false, "package-second")]);
    assert_eq!(page.game.not_installed, 4);
}

#[test]
fn an_update_is_another_archive_and_not_another_version_label() {
    let mut relabelled = installed("beta", Some("main"), "0.9", false);
    relabelled.archive_blake3 = CURRENT.into();
    let mut rebuilt = installed("gamma", Some("main"), "2.0", false);
    rebuilt.archive_blake3 = OLD.into();
    let page = catalog().browse(GAME, &[relabelled, rebuilt], &BrowseQuery::default());

    let updates: Vec<_> = page
        .updates
        .iter()
        .map(|update| update.package_id.as_str())
        .collect();
    assert_eq!(updates, ["package-gamma"]);
}

#[test]
fn several_tags_must_all_match_and_their_counts_follow_the_result() {
    let page = browse(&BrowseQuery {
        tags: vec!["ui".into(), "tools".into()],
        ..BrowseQuery::default()
    });

    assert_eq!(names(&page), ["main/Zebra"]);
    let tag = |name: &str, count| BrowseTag {
        name: name.into(),
        count,
    };
    assert_eq!(page.tags, [tag("tools", 1), tag("ui", 1)]);
    assert_eq!(page.game.all, 5);
    assert_eq!(
        browse(&BrowseQuery::default()).tags,
        [tag("library", 1), tag("tools", 2), tag("ui", 2)]
    );
}

#[test]
fn the_text_matches_the_id_or_the_name_in_any_case() {
    for (text, expected) in [
        ("ALPHA", vec!["extra/Zebra", "main/Zebra"]),
        (" mang ", vec!["main/Mango"]),
        ("own", vec!["-/own-mod"]),
        ("nothing", vec![]),
    ] {
        let page = browse(&BrowseQuery {
            text: text.into(),
            ..BrowseQuery::default()
        });
        assert_eq!(names(&page), expected, "{text}");
        assert_eq!((page.page, page.pages), (1, 1), "{text}");
    }
}

#[test]
fn a_state_filters_the_mods_and_keeps_the_other_state_counts() {
    for (state, expected) in [
        (
            BrowseState::Installed,
            vec!["main/apple", "-/own-mod", "main/Zebra"],
        ),
        (BrowseState::NotInstalled, vec!["main/Mango", "extra/Zebra"]),
        (BrowseState::UpdateAvailable, vec!["main/Zebra"]),
    ] {
        let page = browse(&BrowseQuery {
            state: Some(state),
            ..BrowseQuery::default()
        });
        assert_eq!(names(&page), expected, "{state:?}");
        assert_eq!(page.states.all, 5, "{state:?}");
    }
}

#[test]
fn each_order_puts_mods_without_its_data_last_by_name() {
    assert_eq!(
        sorted_by(BrowseSort::Featured),
        [
            "main/Zebra",
            "main/apple",
            "main/Mango",
            "-/own-mod",
            "extra/Zebra"
        ]
    );
    assert_eq!(
        sorted_by(BrowseSort::Updated),
        [
            "main/apple",
            "main/Zebra",
            "main/Mango",
            "-/own-mod",
            "extra/Zebra"
        ]
    );
    assert_eq!(
        sorted_by(BrowseSort::New),
        [
            "main/Mango",
            "main/apple",
            "-/own-mod",
            "extra/Zebra",
            "main/Zebra"
        ]
    );
    assert_eq!(
        sorted_by(BrowseSort::Required),
        [
            "main/Mango",
            "main/apple",
            "-/own-mod",
            "extra/Zebra",
            "main/Zebra"
        ]
    );
}

#[test]
fn a_dependency_counts_only_in_its_own_bucket() {
    let page = browse(&BrowseQuery {
        text: "mango".into(),
        ..BrowseQuery::default()
    });

    assert_eq!(page.items[0].required_by, 1);
}

#[test]
fn equal_dependency_counts_are_in_name_order() {
    let needs = json!({"dependencies": ["one", "two", "two", "user"]});
    let tied = BucketSnapshot::new(
        vec![
            release("main", "two", &json!({})),
            release("main", "one", &json!({})),
            release("main", "user", &needs),
        ],
        Vec::new(),
    );

    let page = tied.browse(
        GAME,
        &[],
        &BrowseQuery {
            sort: BrowseSort::Required,
            ..BrowseQuery::default()
        },
    );

    let counts: Vec<_> = page
        .items
        .iter()
        .map(|item| (item.name.as_str(), item.required_by))
        .collect();
    assert_eq!(counts, [("one", 1), ("two", 1), ("user", 0)]);
}

#[test]
fn only_the_main_collection_marks_featured_mods() {
    let marked: Vec<_> = browse(&BrowseQuery::default())
        .items
        .into_iter()
        .filter(|item| item.featured)
        .filter_map(|item| item.release)
        .map(|release| format!("{}/{}", release.bucket, release.package.id))
        .collect();

    assert_eq!(marked, ["main/beta", "main/alpha"]);
}

#[test]
fn an_order_without_data_is_not_offered() {
    let plain = BucketSnapshot::new(vec![release("main", "alpha", &json!({}))], Vec::new());

    assert_eq!(
        plain.browse(GAME, &[], &BrowseQuery::default()).sorts,
        [BrowseSort::Name]
    );
    assert_eq!(
        browse(&BrowseQuery::default()).sorts,
        [
            BrowseSort::Name,
            BrowseSort::Featured,
            BrowseSort::Updated,
            BrowseSort::New,
            BrowseSort::Required
        ]
    );
}

#[test]
fn a_page_after_the_last_one_shows_the_last_page() {
    for (page, page_size, expected, shown) in [
        (1, 2, vec!["main/apple", "main/Mango"], (1, 3)),
        (3, 2, vec!["main/Zebra"], (3, 3)),
        (9, 2, vec!["main/Zebra"], (3, 3)),
        (0, 0, vec!["main/apple"], (1, 5)),
    ] {
        let result = browse(&BrowseQuery {
            page,
            page_size,
            ..BrowseQuery::default()
        });
        assert_eq!(names(&result), expected, "page {page}");
        assert_eq!((result.page, result.pages), shown, "page {page}");
        assert_eq!(result.total, 5, "page {page}");
    }
}

#[test]
fn a_pinned_package_is_not_in_the_updates() {
    let pinned = [installed("alpha", Some("main"), "1.0", true)];
    let updates = |packages: &[ManagedPackage]| {
        let page = catalog().browse(GAME, packages, &BrowseQuery::default());
        assert_eq!(page.states.update_available, 1);
        page.updates
            .into_iter()
            .map(|update| (update.package_id, update.name))
            .collect::<Vec<_>>()
    };

    assert_eq!(updates(&pinned), []);
    assert_eq!(
        updates(&packages()),
        [("package-alpha".to_owned(), "Zebra".to_owned())]
    );
}
