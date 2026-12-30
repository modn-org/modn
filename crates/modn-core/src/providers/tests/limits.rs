use super::fake::{Answer, Fake, FakeTransport, IMAGE, PACKAGE, RELEASE, SEARCH};
use super::{body, files, package, results, tool, version, World, HOUR, PNG};
use crate::acquisition::{FetchError, SourceBody, SourcePolicy};
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use crate::providers::{
    PackagePage, Provider, ProviderCategory, ProviderClient, ProviderPackage,
    ProviderPackageVersion, ProviderReads, ProviderRelease, ProviderResponse, ProviderTransport,
    SearchPage, SearchQuery, DEPENDENCY_LIMIT, VERSION_LIMIT,
};
use anyhow::Result;
use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{self, Read};
use std::rc::Rc;
use std::time::{Duration, Instant};

const TOTAL: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(9_900);

#[derive(Clone)]
struct Clock(Rc<Cell<Instant>>);

impl Clock {
    fn new() -> Self {
        Self(Rc::new(Cell::new(Instant::now())))
    }

    fn pass(&self, time: Duration) {
        self.0.set(self.0.get() + time);
    }
}

struct SlowTransport {
    clock: Clock,
    redirects: bool,
    policies: RefCell<Vec<SourcePolicy>>,
}

struct SlowBody(Clock);

impl Read for SlowBody {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.pass(STEP);
        buffer[0] = b' ';
        Ok(1)
    }
}

impl ProviderTransport for SlowTransport {
    fn get(&self, url: &str, policy: &SourcePolicy) -> Result<ProviderResponse, FetchError> {
        self.policies.borrow_mut().push(*policy);
        if self.redirects {
            self.clock
                .pass(policy.connect_timeout() + policy.idle_timeout());
            return Ok(ProviderResponse::Redirect(url.to_owned()));
        }
        Ok(ProviderResponse::Body(SourceBody::new(
            Box::new(SlowBody(self.clock.clone())),
            None,
        )))
    }
}

fn slow_request(redirects: bool) -> (Duration, Vec<SourcePolicy>) {
    let clock = Clock::new();
    let transport = SlowTransport {
        clock: clock.clone(),
        redirects,
        policies: RefCell::default(),
    };
    let cache = tempfile::tempdir().expect("cache");
    let control = OperationControl::default();
    let started = clock.0.get();
    let error = ProviderClient::new(&Fake, &transport, &control, cache.path())
        .with_clock(|| clock.0.get())
        .search(&SearchQuery::new("valheim"))
        .expect_err("the request must end");
    assert_eq!(code_of(&error), Some(ErrorCode::ProviderUnavailable));
    (clock.0.get() - started, transport.policies.take())
}

#[test]
fn a_request_ends_after_30_seconds_in_total() {
    for redirects in [false, true] {
        let (time, policies) = slow_request(redirects);
        assert!(time <= TOTAL, "redirects {redirects}: {time:?}");
        assert!(time >= TOTAL / 2, "redirects {redirects}: {time:?}");
        for policy in policies {
            assert!(policy.connect_timeout() <= Duration::from_secs(10));
            assert!(policy.idle_timeout() <= Duration::from_secs(10));
        }
    }
}

#[test]
fn a_page_that_modn_cannot_read_leaves_the_older_answer_in_use() {
    let world = World::new(&[(SEARCH, results(&[tool()]))]);
    world.search().expect("first");
    world.age("answers", Duration::from_secs(HOUR));

    world.network.set(SEARCH, Answer::Body(b"<html>".to_vec()));
    let old = world.search().expect("older answer");
    assert_eq!(old.value.entries.len(), 1);
    assert!(old.stale.expect("age") >= Duration::from_secs(HOUR));

    world
        .network
        .set(SEARCH, Answer::Fails(FetchError::Http(503)));
    assert!(world.search().expect("still there").stale.is_some());
    world.age("answers", Duration::from_secs(8 * 24 * HOUR));
    world.network.set(SEARCH, Answer::Body(b"<html>".to_vec()));
    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
}

#[test]
fn a_stored_answer_that_modn_cannot_read_is_removed() {
    let world = World::new(&[(SEARCH, results(&[tool()]))]);
    world.search().expect("first");
    let folder = world.cache.path().join("providers/fake/answers");
    let stored = fs::read_dir(&folder)
        .expect("folder")
        .next()
        .expect("answer")
        .expect("entry");
    fs::write(stored.path(), b"<html>").expect("damage");

    assert_eq!(world.code(), Some(ErrorCode::ProviderAnswerInvalid));
    assert_eq!(files(&folder), 0);
    world.search().expect("the next read");
}

#[test]
fn a_package_page_is_read_again_only_after_1_hour() {
    let world = World::new(&[(PACKAGE, body(&tool()))]);
    let read = || world.client().package("valheim", &package()).map(|_| ());
    read().expect("first");
    world.age("answers", Duration::from_secs(59 * 60));
    read().expect("stored");
    assert_eq!(world.network.calls().len(), 1);
    world.age("answers", Duration::from_secs(61 * 60));
    read().expect("again");
    assert_eq!(world.network.calls().len(), 2);
}

#[test]
fn an_image_that_cannot_be_replaced_stays_in_use() {
    let world = World::new(&[(IMAGE, Answer::Body(PNG.to_vec()))]);
    let image = world.client().image(IMAGE).expect("image");
    world.age("images", Duration::from_secs(8 * 24 * HOUR));

    let open = File::open(&image.path).expect("open image");
    assert_eq!(world.client().image(IMAGE).expect("image in use"), image);
    drop(open);
    assert_eq!(world.network.calls().len(), 2);
}

#[test]
fn an_image_has_the_size_limit_of_catalog_media() {
    let limit = usize::try_from(crate::buckets::MEDIA_FILE_LIMIT).expect("limit");
    let mut bytes = PNG.to_vec();
    bytes.resize(limit, 0);
    let world = World::new(&[(IMAGE, Answer::Body(bytes.clone()))]);
    world.client().image(IMAGE).expect("largest image");

    bytes.push(0);
    let world = World::new(&[(IMAGE, Answer::Body(bytes))]);
    let error = world.client().image(IMAGE).expect_err("too large");
    assert_eq!(code_of(&error), Some(ErrorCode::ProviderAnswerInvalid));
}

#[test]
fn a_name_without_a_visible_character_becomes_the_package_name() {
    for hidden in [
        "\u{202e} \u{202e}",
        "\u{200b}\u{feff}",
        "\u{3164}",
        "\u{2066}\u{e0041}",
    ] {
        let mut item = tool();
        item["name"] = hidden.into();
        let world = World::new(&[(SEARCH, results(&[item]))]);
        let page = world.search().expect("search").value;
        assert_eq!(page.entries[0].name, "team/tool", "{hidden:?}");
    }
}

#[test]
fn an_error_stays_short_and_hides_no_characters() {
    let mut item = tool();
    item["package"] = "\u{202e}x".repeat(500_000).into();
    let long_text = serde_json::Value::from("\u{202e}x".repeat(500_000));
    for answer in [results(&[item]), body(&long_text)] {
        let world = World::new(&[(SEARCH, answer)]);
        let error = format!("{:#}", world.search().expect_err("bad answer"));
        assert!(error.len() < 500, "{} bytes", error.len());
        assert!(!error.contains('\u{202e}'), "{error}");
    }
}

#[test]
fn a_query_with_control_characters_or_a_far_page_is_not_sent() {
    let world = World::new(&[]);
    let query = |text: &str, page, categories: usize| {
        let mut query = SearchQuery::new("valheim");
        query.text = text.to_owned();
        query.page = page;
        query.categories = vec!["mods".to_owned(); categories];
        query
    };
    let long = "a".repeat(201);
    for (refused, reason) in [
        (query("a\nb", 1, 0), "control character"),
        (query("a", 0, 0), "not from 1 to 10000"),
        (query("a", 10_001, 0), "not from 1 to 10000"),
        (query("a", 1, 17), "more than 16 categories"),
        (query(&long, 1, 0), "more than 200 characters"),
    ] {
        let error = world.client().search(&refused).expect_err("refused");
        assert_eq!(code_of(&error), Some(ErrorCode::InvalidArguments));
        assert!(error.to_string().contains(reason), "{error}");
    }
    for community in ["../valheim", ""] {
        let client = world.client();
        assert!(client.package(community, &package()).is_err());
        assert!(client.release(community, &package(), &version()).is_err());
    }
    assert!(world.network.calls().is_empty());
}

struct Careless;

impl Provider for Careless {
    fn id(&self) -> &'static str {
        "careless"
    }

    fn name(&self) -> &'static str {
        "Careless"
    }

    fn hosts(&self) -> &'static [&'static str] {
        Fake.hosts()
    }

    fn search(&self, reads: &ProviderReads<'_>, _: &SearchQuery) -> Result<SearchPage> {
        reads.get(SEARCH)?;
        ProviderPackage::new("not a package")?;
        Ok(SearchPage::default())
    }

    fn categories(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
    ) -> Result<Vec<ProviderCategory>> {
        Fake.categories(reads, community)
    }

    fn package(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        _: &ProviderPackage,
    ) -> Result<PackagePage> {
        let other = ProviderPackage::new("team/tool")?;
        let mut page = Fake.package(reads, community, &other)?;
        let version = page.versions[0].clone();
        page.versions = vec![version; VERSION_LIMIT + 1];
        page.description = Some(format!("\u{0007}{}", "x".repeat(20_000)));
        Ok(page)
    }

    fn release(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<ProviderRelease> {
        let mut release = Fake.release(reads, community, package, version)?;
        let needed = release.dependencies[0].clone();
        release.dependencies = vec![needed; DEPENDENCY_LIMIT + 1];
        Ok(release)
    }

    fn package_of_url(&self, url: &str) -> Option<ProviderPackage> {
        Fake.package_of_url(url)
    }
}

#[test]
fn a_careless_provider_stays_within_the_limits() {
    let mut item = tool();
    item["needs"] = serde_json::json!([["team/lib", "1.0.0"]]);
    let network = FakeTransport::new(&[
        (SEARCH, results(&[])),
        (PACKAGE, body(&item)),
        (RELEASE, body(&item)),
    ]);
    let cache = tempfile::tempdir().expect("cache");
    let control = OperationControl::default();
    let client = ProviderClient::new(&Careless, &network, &control, cache.path());
    let invalid = Some(ErrorCode::ProviderAnswerInvalid);

    let error = client
        .search(&SearchQuery::new("valheim"))
        .expect_err("no code");
    assert_eq!(code_of(&error), invalid, "{error:#}");
    assert_eq!(files(&cache.path().join("providers/careless/answers")), 0);

    let page = client.package("valheim", &package()).expect("page").value;
    assert_eq!(page.versions.len(), VERSION_LIMIT);
    assert_eq!(page.description.map(|text| text.len()), Some(16 * 1024));
    let other = ProviderPackage::new("team/other").expect("package");
    let error = client
        .package("valheim", &other)
        .expect_err("another package");
    assert_eq!(code_of(&error), invalid, "{error:#}");

    let error = client
        .release("valheim", &package(), &version())
        .expect_err("too many dependencies");
    assert_eq!(code_of(&error), invalid, "{error:#}");
}

#[test]
fn pruning_removes_the_oldest_files_of_the_provider() {
    let world = World::new(&[]);
    let folder = world.cache.path().join("providers/fake/answers");
    fs::create_dir_all(&folder).expect("folder");
    for (name, age) in [("a", 2), ("b", 1)] {
        let file = File::create(folder.join(name.repeat(64))).expect("file");
        file.set_len(40 * 1024 * 1024).expect("size");
        file.set_modified(std::time::SystemTime::now() - Duration::from_secs(age * HOUR))
            .expect("age");
    }
    world.client().prune().expect("prune");
    assert_eq!(files(&folder), 1);
    assert!(folder.join("b".repeat(64)).exists());
}
