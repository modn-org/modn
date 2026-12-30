pub(crate) mod fake;
mod install;
mod limits;

use super::contract::Contract;
use super::transport::{allowed, redirected};
use super::{
    cataloged_packages, text, ProviderClient, ProviderPackage, ProviderPackageVersion, SearchQuery,
    ENTRY_LIMIT,
};
use crate::acquisition::FetchError;
use crate::buckets::BucketPackage;
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use fake::{Answer, Fake, FakeTransport, CATEGORIES, IMAGE, PACKAGE, RELEASE, SEARCH};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";
const HOUR: u64 = 60 * 60;

fn tool() -> serde_json::Value {
    serde_json::json!({"package": "team/tool", "name": "Tool", "version": "1.2.0", "icon": IMAGE})
}

fn body(value: &serde_json::Value) -> Answer {
    Answer::Body(value.to_string().into_bytes())
}

fn results(items: &[serde_json::Value]) -> Answer {
    body(&serde_json::json!({ "items": items }))
}

fn categories(named: &[(&str, &str)]) -> Answer {
    let named: BTreeMap<_, _> = named.iter().copied().collect();
    body(&serde_json::json!({ "categories": named }))
}

fn package() -> ProviderPackage {
    ProviderPackage::new("team/tool").expect("package")
}

fn version() -> ProviderPackageVersion {
    ProviderPackageVersion::new("1.2.0").expect("version")
}

struct World {
    cache: TempDir,
    network: FakeTransport,
    control: OperationControl,
}

impl World {
    fn new(answers: &[(&str, Answer)]) -> Self {
        Self {
            cache: tempfile::tempdir().expect("cache"),
            network: FakeTransport::new(answers),
            control: OperationControl::default(),
        }
    }

    fn client(&self) -> ProviderClient<'_> {
        ProviderClient::new(&Fake, &self.network, &self.control, self.cache.path())
    }

    fn search(&self) -> anyhow::Result<super::Listing<super::SearchPage>> {
        self.client().search(&SearchQuery::new("valheim"))
    }

    fn code(&self) -> Option<ErrorCode> {
        code_of(&self.search().expect_err("the search must fail"))
    }

    fn age(&self, folder: &str, age: Duration) {
        let folder = self.cache.path().join("providers/fake").join(folder);
        let mut aged = 0;
        for entry in fs::read_dir(folder).expect("folder") {
            let file = File::options()
                .write(true)
                .open(entry.expect("entry").path())
                .expect("file");
            file.set_modified(SystemTime::now() - age).expect("age");
            aged += 1;
        }
        assert!(aged > 0, "no stored answer");
    }
}

fn files(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, Iterator::count)
}

#[test]
fn the_fake_provider_keeps_the_contract() {
    Contract {
        provider: &Fake,
        network: &|| {
            FakeTransport::new(&[
                (SEARCH, results(&[tool()])),
                (CATEGORIES, categories(&[("mods", "Mods")])),
                (PACKAGE, body(&tool())),
                (RELEASE, body(&tool())),
            ])
        },
        query: SearchQuery::new("valheim"),
        package: package(),
        version: version(),
    }
    .check();
}

#[test]
fn a_search_hides_deprecated_and_adult_entries_until_it_asks_for_them() {
    let entry = |name: &str, deprecated: bool, adult: bool| {
        let mut item = tool();
        item["name"] = name.into();
        item["deprecated"] = deprecated.into();
        item["adult"] = adult.into();
        item
    };
    let world = World::new(&[(
        SEARCH,
        results(&[
            entry("plain", false, false),
            entry("old", true, false),
            entry("adult", false, true),
        ]),
    )]);
    for (deprecated, adult, shown) in [
        (false, false, &["plain"][..]),
        (true, false, &["plain", "old"]),
        (false, true, &["plain", "adult"]),
        (true, true, &["plain", "old", "adult"]),
    ] {
        let mut query = SearchQuery::new("valheim");
        (query.deprecated, query.adult) = (deprecated, adult);
        let page = world.client().search(&query).expect("search").value;
        let names: Vec<&str> = page.entries.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, shown);
    }
}

#[test]
fn the_categories_of_a_community_are_cleaned_and_have_a_limit() {
    let world = World::new(&[(
        CATEGORIES,
        categories(&[
            ("a", "Mods\u{202e}\n"),
            ("b", "\u{200b}"),
            ("../c", "Bad id"),
        ]),
    )]);
    let read = || world.client().categories("valheim").expect("read").value;
    assert_eq!(
        read(),
        [super::ProviderCategory::new("a".into(), "Mods".into())]
    );
    read();
    assert_eq!(world.network.calls().len(), 1);
    assert!(world.client().categories("../valheim").is_err());

    let many: Vec<_> = (0..201).map(|n| format!("id{n:03}")).collect();
    let named: Vec<_> = many.iter().map(|id| (id.as_str(), "Name")).collect();
    let world = World::new(&[(CATEGORIES, categories(&named))]);
    let kept = world.client().categories("valheim").expect("read").value;
    assert_eq!(kept.len(), 200);
}

#[test]
fn a_search_reads_the_provider_again_only_after_15_minutes() {
    let world = World::new(&[(SEARCH, results(&[tool()]))]);
    world.search().expect("first");
    world.age("answers", Duration::from_secs(14 * 60));
    world.search().expect("stored");
    assert_eq!(world.network.calls().len(), 1);

    world.age("answers", Duration::from_secs(16 * 60));
    world.search().expect("again");
    assert_eq!(world.network.calls().len(), 2);
}

#[test]
fn an_expired_answer_stands_in_for_at_most_7_days() {
    let world = World::new(&[(SEARCH, results(&[tool()]))]);
    world.search().expect("first");
    world
        .network
        .set(SEARCH, Answer::Fails(FetchError::Http(503)));

    world.age("answers", Duration::from_secs(5 * HOUR));
    let old = world.search().expect("stored answer");
    assert_eq!(old.value.entries.len(), 1);
    assert!(old.stale.expect("age") >= Duration::from_secs(5 * HOUR));

    world.age("answers", Duration::from_secs(8 * 24 * HOUR));
    assert_eq!(world.code(), Some(ErrorCode::ProviderUnavailable));
}

#[test]
fn a_list_that_is_gone_is_a_provider_problem_and_a_page_after_the_last_is_empty() {
    let gone = || Answer::Fails(FetchError::Http(404));
    let world = World::new(&[(SEARCH, gone())]);
    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));

    world.network.set(SEARCH, results(&[tool()]));
    world.search().expect("a list");
    world.age("answers", Duration::from_secs(5 * HOUR));
    world.network.set(SEARCH, gone());
    let old = world.search().expect("the stored list");
    assert!(old.stale.expect("age") >= Duration::from_secs(5 * HOUR));

    let mut query = SearchQuery::new("valheim");
    query.page = 2;
    let page = world.client().search(&query).expect("page").value;
    assert!(page.entries.is_empty() && !page.has_more);
}

#[test]
fn an_install_never_uses_a_stored_answer() {
    let world = World::new(&[(RELEASE, body(&tool()))]);
    let release = || world.client().release("valheim", &package(), &version());
    release().expect("release");
    release().expect("release");
    assert_eq!(world.network.calls().len(), 2);

    world
        .network
        .set(RELEASE, Answer::Fails(FetchError::Timeout));
    let error = release().expect_err("no stored release");
    assert_eq!(code_of(&error), Some(ErrorCode::ProviderUnavailable));
}

#[test]
fn an_answer_that_modn_cannot_read_is_not_kept() {
    let world = World::new(&[(SEARCH, Answer::Body(b"<html>".to_vec()))]);
    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
    world.network.set(SEARCH, results(&[tool()]));
    world.search().expect("the next read");
}

#[test]
fn a_missing_package_is_not_an_outage() {
    let world = World::new(&[]);
    let error = world
        .client()
        .package("valheim", &package())
        .expect_err("no package");
    assert_eq!(code_of(&error), Some(ErrorCode::ModNotFound));
}

#[test]
fn a_body_has_a_size_limit_and_a_broken_body_is_an_outage() {
    let world = World::new(&[(SEARCH, Answer::Endless)]);
    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
    world.network.set(SEARCH, Answer::Broken);
    assert_eq!(world.code(), Some(ErrorCode::ProviderUnavailable));
}

#[test]
fn an_answer_may_have_8_mib_and_not_one_byte_more() {
    let mut answer = br#"{"items":[]}"#.to_vec();
    answer.resize(8 * 1024 * 1024, b' ');
    let world = World::new(&[(SEARCH, Answer::Body(answer.clone()))]);
    assert!(world.search().is_ok());
    answer.push(b' ');
    let world = World::new(&[(SEARCH, Answer::Body(answer))]);
    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
}

#[test]
fn a_cancel_stops_before_the_next_read() {
    let world = World::new(&[(SEARCH, results(&[tool()]))]);
    world.control.token().cancel();
    assert_eq!(world.code(), Some(ErrorCode::Cancelled));
    assert!(world.network.calls().is_empty());
}

#[test]
fn redirects_stay_on_the_hosts_of_the_provider() {
    let world = World::new(&[
        (SEARCH, Answer::Redirect("/moved")),
        (
            "https://fake.example/moved",
            Answer::Redirect("https://cdn.fake.example/list"),
        ),
        ("https://cdn.fake.example/list", results(&[tool()])),
    ]);
    world.search().expect("allowed redirects");
    assert_eq!(world.network.calls().len(), 3);

    for location in [
        "https://evil.example/list",
        "http://fake.example/list",
        "//evil.example/list",
        "https://fake.example@evil.example/list",
        "https://fake.example:8443/list",
        "file:///C:/secret",
    ] {
        let world = World::new(&[(SEARCH, Answer::Redirect(location))]);
        assert_eq!(
            world.code(),
            Some(ErrorCode::ProviderUnavailable),
            "{location}"
        );
        assert_eq!(world.network.calls(), [SEARCH], "{location}");
    }
}

#[test]
fn a_redirect_loop_ends() {
    let world = World::new(&[(SEARCH, Answer::Redirect(SEARCH))]);
    assert_eq!(world.code(), Some(ErrorCode::ProviderUnavailable));
    assert_eq!(world.network.calls().len(), 6);
}

#[test]
fn only_plain_https_urls_on_an_exact_host_are_allowed() {
    let hosts = ["fake.example"];
    for url in ["https://fake.example", "https://fake.example/a?b=c#d"] {
        assert!(allowed(url, &hosts), "{url}");
    }
    for url in [
        "http://fake.example/",
        "https://sub.fake.example/",
        "https://fake.example.evil.example/",
        "https://fake.example\\@evil.example/",
        "https://user@fake.example/",
        "https://FAKE.example/",
        "https://fake.example/a b",
        "https://",
        "",
    ] {
        assert!(!allowed(url, &hosts), "{url}");
    }
    assert_eq!(redirected("https://fake.example/a", "b"), None);
}

#[test]
fn text_from_the_provider_is_cleaned() {
    let mut item = tool();
    item["name"] = "  Tool\r\n\u{202e}exe.\u{0007} ".into();
    item["summary"] = "x".repeat(5000).into();
    item["icon"] = "https://tracker.example/pixel.png".into();
    item["updated"] = "yesterday".into();
    let world = World::new(&[(SEARCH, results(&[item]))]);
    let entry = world.search().expect("search").value.entries.remove(0);
    assert_eq!(entry.name, "Tool exe.");
    assert_eq!(entry.summary.len(), 300);
    assert_eq!(entry.image_url, None);
    assert_eq!(entry.updated_on, None);
    assert_eq!(text::block(" a\n\tb\r\u{200f} ", 10), "a\n\tb");
}

#[test]
fn answers_outside_the_contract_are_refused() {
    let mut elsewhere = tool();
    elsewhere["page"] = "https://evil.example/p/team/tool".into();
    for items in [vec![elsewhere], vec![tool(); ENTRY_LIMIT + 1]] {
        let world = World::new(&[(SEARCH, results(&items))]);
        assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
    }
    for (field, value) in [
        ("package", "team/other"),
        ("version", "1.3.0"),
        ("download", "https://evil.example/p/team/tool/1.2.0.zip"),
    ] {
        let mut item = tool();
        item[field] = value.into();
        let world = World::new(&[(RELEASE, body(&item))]);
        let error = world
            .client()
            .release("valheim", &package(), &version())
            .expect_err(field);
        assert_eq!(
            code_of(&error),
            Some(ErrorCode::ProviderAnswerInvalid),
            "{field}"
        );
    }
}

#[test]
fn a_query_outside_the_limits_is_not_sent() {
    let world = World::new(&[]);
    let mut queries = vec![SearchQuery::new("../valheim"); 4];
    for query in &mut queries[1..] {
        query.community = "valheim".into();
    }
    queries[1].text = "x".repeat(201);
    queries[2].page = 0;
    queries[3].categories = vec!["a&b=c".into()];
    for query in queries {
        assert!(world.client().search(&query).is_err(), "{query:?}");
    }
    assert!(world.network.calls().is_empty());
}

#[test]
fn package_names_cannot_leave_their_url_path() {
    for name in ["", "a//b", "../a", "a/..", "a?b", "a b", "a%2fb", "a\\b"] {
        assert!(ProviderPackage::new(name).is_err(), "{name}");
    }
    for version in ["", "..", "1/2", "1 0"] {
        assert!(ProviderPackageVersion::new(version).is_err(), "{version}");
    }
    assert!(ProviderPackageVersion::new("1.0.0-rc.1+build").is_ok());
}

#[test]
fn an_image_is_stored_for_7_days_and_survives_an_outage() {
    let world = World::new(&[(IMAGE, Answer::Body(PNG.to_vec()))]);
    let first = world.client().image(IMAGE).expect("image");
    assert_eq!(fs::read(&first.path).expect("file"), PNG);
    assert_eq!(world.client().image(IMAGE).expect("stored"), first);
    assert_eq!(world.network.calls().len(), 1);

    world.age("images", Duration::from_secs(8 * 24 * HOUR));
    world.network.set(IMAGE, Answer::Fails(FetchError::Timeout));
    assert_eq!(world.client().image(IMAGE).expect("older image"), first);
    assert_eq!(world.network.calls().len(), 2);
}

#[test]
fn a_file_that_is_not_an_image_is_not_stored() {
    let world = World::new(&[(IMAGE, Answer::Body(b"<svg/>".to_vec()))]);
    let error = world.client().image(IMAGE).expect_err("not an image");
    assert_eq!(code_of(&error), Some(ErrorCode::MediaInvalid));
    assert_eq!(files(&world.cache.path().join("providers/fake/images")), 0);
    let error = world
        .client()
        .image("https://tracker.example/pixel.png")
        .expect_err("another host");
    assert_eq!(code_of(&error), Some(ErrorCode::ProviderUnavailable));
}

#[test]
fn a_bucket_release_carries_only_the_package_that_its_urls_name() {
    let release = |id: &str, homepage: &str, source: &str| -> BucketPackage {
        let package = serde_json::from_value(serde_json::json!({
            "schema_version": 2, "id": id, "game": "valheim",
            "name": "Tool", "version": "1.0.0", "homepage": homepage,
            "sources": [{"kind": "https", "url": source}],
        }))
        .expect("release");
        BucketPackage {
            bucket: "main".into(),
            package,
        }
    };
    let elsewhere = "https://example.com/a.zip";
    let releases = [
        release("tool", "https://example.com/tool", elsewhere),
        release(
            "by-source",
            "https://example.com/",
            "https://cdn.fake.example/p/team/lib/1.0.0.zip",
        ),
        release("by-homepage", "https://fake.example/p/team/tool", elsewhere),
        release("second", "https://fake.example/p/team/tool", elsewhere),
    ];
    let carried: Vec<_> = cataloged_packages(&Fake, &releases)
        .into_iter()
        .map(|(package, releases)| {
            let ids: Vec<_> = releases.iter().map(|it| it.package.id.clone()).collect();
            (package.to_string(), ids)
        })
        .collect();
    assert_eq!(
        carried,
        [
            ("team/lib".to_owned(), vec!["by-source".to_owned()]),
            (
                "team/tool".to_owned(),
                vec!["by-homepage".to_owned(), "second".to_owned()]
            )
        ]
    );
}
