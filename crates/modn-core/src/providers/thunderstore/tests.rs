use super::Thunderstore;
use crate::acquisition::FetchError;
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use crate::providers::contract::Contract;
use crate::providers::tests::fake::{Answer, FakeTransport};
use crate::providers::{
    Provider, ProviderClient, ProviderPackage, ProviderPackageVersion, SearchQuery, SortOrder,
};
use serde_json::{json, Value};

const LISTING: &str = "https://thunderstore.io/api/cyberstorm/listing/valheim/?page=1&ordering=last-updated&deprecated=false&nsfw=false";
const DETAIL: &str = "https://thunderstore.io/api/cyberstorm/listing/valheim/Team_A/Better_Boats/";
const VERSIONS: &str =
    "https://thunderstore.io/api/cyberstorm/package/Team_A/Better_Boats/versions/";
const RELEASE: &str = "https://thunderstore.io/api/experimental/package/Team_A/Better_Boats/1.2.0/";
const FILTERS: &str = "https://thunderstore.io/api/cyberstorm/community/valheim/filters/";

fn item() -> Value {
    json!({
        "categories": [{"id": "17", "name": "Mods", "slug": "mods"}],
        "community_identifier": "valheim",
        "description": "Boats that turn.",
        "download_count": 4200,
        "icon_url": "https://ccdn.thunderstore.io/live/repository/icons/Team_A-Better_Boats-1.2.0.png",
        "is_deprecated": false,
        "is_nsfw": false,
        "is_pinned": false,
        "last_updated": "2026-10-28T15:59:56.112484Z",
        "name": "Better_Boats",
        "namespace": "Team_A",
        "rating_count": 7,
        "size": 1024,
        "datetime_created": "2025-02-14T18:07:34Z",
    })
}

fn detail() -> Value {
    let mut detail = item();
    let fields = detail.as_object_mut().expect("object");
    fields.remove("last_updated");
    fields.insert("version_created".into(), "2026-10-28T15:59:55.57Z".into());
    fields.insert("latest_version_number".into(), "1.2.0".into());
    detail
}

fn version(number: &str, created: &str) -> Value {
    json!({"version_number": number, "datetime_created": created, "download_count": 3})
}

fn release() -> Value {
    json!({
        "namespace": "Team_A",
        "name": "Better_Boats",
        "version_number": "1.2.0",
        "download_url": "https://thunderstore.io/package/download/Team_A/Better_Boats/1.2.0/",
        "dependencies": ["denikson-BepInExPack_Valheim-5.4.2202", "Two-Part-Lib-0.1.0"],
        "is_active": true,
    })
}

fn listing(items: &[Value], next: bool) -> Value {
    let next = next.then_some("https://thunderstore.io/next");
    json!({"count": 21, "next": next, "previous": null, "results": items})
}

fn body(value: &Value) -> Answer {
    Answer::Body(value.to_string().into_bytes())
}

fn network() -> FakeTransport {
    FakeTransport::new(&[
        (LISTING, body(&listing(&[item()], true))),
        (
            FILTERS,
            body(
                &json!({"package_categories": [{"id": "17", "name": "Mods", "slug": "mods"}], "sections": []}),
            ),
        ),
        (DETAIL, body(&detail())),
        (
            VERSIONS,
            body(&json!([
                version("1.1.0", "2025-02-14T18:07:34Z"),
                version("1.2.0", "2026-10-28T15:59:55.57Z"),
                version("1.10.0", "2025-03-01T00:00:00Z"),
            ])),
        ),
        (RELEASE, body(&release())),
    ])
}

fn package() -> ProviderPackage {
    ProviderPackage::new("Team_A/Better_Boats").expect("package")
}

fn wanted() -> ProviderPackageVersion {
    ProviderPackageVersion::new("1.2.0").expect("version")
}

fn with<T>(network: &FakeTransport, run: impl FnOnce(&ProviderClient<'_>) -> T) -> T {
    let cache = tempfile::tempdir().expect("cache");
    let control = OperationControl::default();
    let client = ProviderClient::new(&Thunderstore, network, &control, cache.path());
    run(&client)
}

#[test]
fn thunderstore_keeps_the_contract() {
    Contract {
        provider: &Thunderstore,
        network: &network,
        query: SearchQuery::new("valheim"),
        package: package(),
        version: wanted(),
    }
    .check();
}

#[test]
fn a_listing_shows_the_facts_of_each_package_and_its_pages() {
    let page = with(&network(), |client| {
        client.search(&SearchQuery::new("valheim"))
    });
    let page = page.expect("search").value;
    assert!(page.has_more);
    assert_eq!(page.total, Some(21));
    let entry = &page.entries[0];
    assert_eq!(entry.package, package());
    assert_eq!(entry.name, "Better Boats");
    assert_eq!(entry.author, "Team_A");
    assert_eq!(entry.summary, "Boats that turn.");
    assert_eq!(entry.version, None);
    assert_eq!(
        entry.page_url,
        "https://thunderstore.io/c/valheim/p/Team_A/Better_Boats/"
    );
    assert!(entry
        .image_url
        .as_deref()
        .is_some_and(|url| url.ends_with("1.2.0.png")));
    assert_eq!(entry.categories, ["Mods"]);
    assert_eq!((entry.downloads, entry.rating), (Some(4200), Some(7)));
    assert_eq!(entry.updated_on.as_deref(), Some("2026-10-28"));

    let last = FakeTransport::always(body(&listing(&[item()], false)));
    let page = with(&last, |client| client.search(&SearchQuery::new("valheim")));
    assert!(!page.expect("search").value.has_more);

    let mut query = SearchQuery::new("valheim");
    query.page = 10_000;
    let endless = FakeTransport::always(body(&listing(&[item()], true)));
    let page = with(&endless, |client| client.search(&query));
    assert!(
        !page.expect("search").value.has_more,
        "Modn refuses the next page"
    );
}

#[test]
fn a_search_sends_its_text_sort_categories_and_page() {
    let network = FakeTransport::always(body(&listing(&[], false)));
    for (sort, name) in [
        (SortOrder::Updated, "last-updated"),
        (SortOrder::Newest, "newest"),
        (SortOrder::Downloads, "most-downloaded"),
        (SortOrder::Rating, "top-rated"),
    ] {
        let mut query = SearchQuery::new("valheim");
        query.text = "käse & map#1".into();
        query.categories = vec!["17".into(), "24".into()];
        query.sort = sort;
        query.page = 3;
        query.adult = true;
        with(&network, |client| client.search(&query)).expect("search");
        assert_eq!(
            network.calls().last().map(String::as_str),
            Some(
                format!(
                    "https://thunderstore.io/api/cyberstorm/listing/valheim/?page=3&ordering={name}&deprecated=false&nsfw=true&q=k%C3%A4se%20%26%20map%231&included_categories=17&included_categories=24"
                )
                .as_str()
            )
        );
    }
}

#[test]
fn a_category_is_a_number() {
    let network = FakeTransport::always(body(&listing(&[], false)));
    let mut query = SearchQuery::new("valheim");
    query.categories = vec!["mods".into()];
    let error = with(&network, |client| client.search(&query)).expect_err("a slug");
    assert_eq!(code_of(&error), Some(ErrorCode::InvalidArguments));
    assert!(network.calls().is_empty());
}

#[test]
fn an_unknown_count_is_hidden() {
    let mut item = item();
    item["download_count"] = json!(-1);
    item["rating_count"] = json!(-1);
    let mut bare = item.clone();
    let fields = bare.as_object_mut().expect("object");
    for name in ["download_count", "rating_count", "icon_url", "last_updated"] {
        fields.remove(name);
    }
    let network = FakeTransport::always(body(&listing(&[item, bare], false)));
    let page = with(&network, |client| {
        client.search(&SearchQuery::new("valheim"))
    });
    for entry in page.expect("search").value.entries {
        assert_eq!((entry.downloads, entry.rating), (None, None));
    }
}

#[test]
fn a_deprecated_or_adult_package_is_hidden_and_marked() {
    let mut old = item();
    old["is_deprecated"] = json!(true);
    let mut adult = item();
    adult["is_nsfw"] = json!(true);
    let network = FakeTransport::always(body(&listing(&[old, adult], false)));
    let mut query = SearchQuery::new("valheim");
    let hidden = with(&network, |client| client.search(&query)).expect("search");
    assert!(hidden.value.entries.is_empty());

    query.deprecated = true;
    query.adult = true;
    let shown = with(&network, |client| client.search(&query)).expect("search");
    let marks: Vec<_> = shown
        .value
        .entries
        .iter()
        .map(|entry| (entry.deprecated, entry.adult))
        .collect();
    assert_eq!(marks, [(true, false), (false, true)]);
}

#[test]
fn the_details_name_the_newest_version_and_list_versions_by_date() {
    let page = with(&network(), |client| client.package("valheim", &package()));
    let page = page.expect("package").value;
    assert_eq!(page.entry.version, Some(wanted()));
    assert_eq!(page.entry.updated_on.as_deref(), Some("2026-10-28"));
    let versions: Vec<_> = page
        .versions
        .iter()
        .map(|it| (it.version.as_str(), it.released_on.as_deref()))
        .collect();
    assert_eq!(
        versions,
        [
            ("1.2.0", Some("2026-10-28")),
            ("1.10.0", Some("2025-03-01")),
            ("1.1.0", Some("2025-02-14")),
        ]
    );
}

#[test]
fn a_release_lists_the_exact_versions_that_it_needs() {
    let read = |network: &FakeTransport| {
        with(network, |client| {
            client.release("valheim", &package(), &wanted())
        })
    };
    let needs: Vec<_> = read(&network())
        .expect("release")
        .dependencies
        .iter()
        .map(|needed| format!("{} {}", needed.package, needed.version))
        .collect();
    assert_eq!(
        needs,
        [
            "denikson/BepInExPack_Valheim 5.4.2202",
            "Two-Part/Lib 0.1.0"
        ]
    );

    let mut withdrawn = release();
    withdrawn["is_active"] = json!(false);
    let mut malformed = release();
    malformed["dependencies"] = json!(["BepInEx"]);
    let mut other = release();
    other["version_number"] = json!("9.9.9");
    for (answer, code) in [
        (withdrawn, ErrorCode::ModNotFound),
        (malformed, ErrorCode::ProviderAnswerInvalid),
        (other, ErrorCode::ProviderAnswerInvalid),
    ] {
        let error = read(&FakeTransport::always(body(&answer))).expect_err("refused");
        assert_eq!(code_of(&error), Some(code), "{error:#}");
    }
}

#[test]
fn an_outage_and_a_bad_name_have_their_own_codes() {
    for error in [FetchError::Timeout, FetchError::Http(403)] {
        let network = FakeTransport::always(Answer::Fails(error));
        let error = with(&network, |client| {
            client.search(&SearchQuery::new("valheim"))
        });
        let error = error.expect_err("outage");
        assert_eq!(code_of(&error), Some(ErrorCode::ProviderUnavailable));
    }
    let network = network();
    for name in ["Better_Boats", "a/b/c"] {
        let package = ProviderPackage::new(name).expect("package");
        let error = with(&network, |client| client.package("valheim", &package));
        let error = error.expect_err("no team");
        assert_eq!(code_of(&error), Some(ErrorCode::ModNotFound), "{name}");
    }
    assert!(network.calls().is_empty());
}

#[test]
fn a_package_is_known_by_its_pages_and_downloads_only() {
    for url in [
        "https://thunderstore.io/c/valheim/p/Team_A/Better_Boats/",
        "https://thunderstore.io/c/valheim/p/Team_A/Better_Boats/versions?x=1",
        "https://thunderstore.io/package/Team_A/Better_Boats",
        "https://thunderstore.io/package/Team_A/Better_Boats/1.2.0/",
        "https://valheim.thunderstore.io/package/Team_A/Better_Boats/",
        "https://thunderstore.io/package/download/Team_A/Better_Boats/1.2.0/",
        "https://ccdn.thunderstore.io/live/repository/packages/Team_A-Better_Boats-1.2.0.zip",
    ] {
        assert_eq!(Thunderstore.package_of_url(url), Some(package()), "{url}");
    }
    for url in [
        "https://thunderstore.io/",
        "https://thunderstore.io/c/valheim/",
        "https://thunderstore.io/package/Team_A/",
        "https://thunderstore.io.example/package/Team_A/Better_Boats/",
        "https://notthunderstore.io/package/Team_A/Better_Boats/",
        "https://.thunderstore.io/package/Team_A/Better_Boats/",
        "https://evil.example@valheim.thunderstore.io/package/Team_A/Better_Boats/",
        "https://ccdn.thunderstore.io/live/repository/packages/Better_Boats-1.2.0.zip",
        "http://thunderstore.io/package/Team_A/Better_Boats/",
        "https://thunderstore.io/package/../Better_Boats/",
    ] {
        assert_eq!(Thunderstore.package_of_url(url), None, "{url}");
    }
}
