use super::fake::{Answer, RELEASE};
use super::{body, package, tool, version, World};
use crate::acquisition::{ArchiveCache, ArchiveDigest, FetchError, Origin};
use crate::error::{code_of, coded, ErrorCode};
use crate::providers::{
    ProviderDependency, ProviderPackage, ProviderPackageVersion, ProviderRelease, TREE_LIMIT,
};
use anyhow::Result;
use std::fs;

const DOWNLOAD: &str = "https://cdn.fake.example/p/team/tool/1.2.0.zip";

fn need(name: &str, version: &str) -> ProviderDependency {
    ProviderDependency::new(
        ProviderPackage::new(name).expect("package"),
        ProviderPackageVersion::new(version).expect("version"),
    )
}

type Listed<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

fn site(packages: &[Listed<'_>]) -> World {
    let world = World::new(&[]);
    for (name, version, needs) in packages {
        let url = format!("https://fake.example/api/valheim/{name}/{version}");
        let item = serde_json::json!({
            "package": name, "name": name, "version": version, "needs": needs,
        });
        world.network.set(&url, body(&item));
    }
    world
}

fn resolve(world: &World, name: &str) -> Result<Vec<String>> {
    resolve_with(world, name, &|_| Ok(false))
}

fn resolve_with(
    world: &World,
    name: &str,
    installed: &dyn Fn(&ProviderDependency) -> Result<bool>,
) -> Result<Vec<String>> {
    let releases = world
        .client()
        .tree("valheim", &need(name, "1.0.0"), installed)?;
    Ok(releases
        .iter()
        .map(|release| format!("{} {}", release.package, release.version))
        .collect())
}

#[test]
fn a_shared_dependency_installs_once_with_the_highest_version() {
    for needs in [["t/a", "t/b"], ["t/b", "t/a"]] {
        let world = site(&[
            ("t/top", "1.0.0", &needs.map(|name| (name, "1.0.0"))),
            ("t/a", "1.0.0", &[("t/lib", "1.9.0")]),
            ("t/b", "1.0.0", &[("t/lib", "1.10.0")]),
            ("t/lib", "1.9.0", &[("t/old", "1.0.0")]),
            ("t/lib", "1.10.0", &[]),
            ("t/old", "1.0.0", &[]),
        ]);
        let order = resolve(&world, "t/top").expect("tree");
        assert_eq!(order.last().map(String::as_str), Some("t/top 1.0.0"));
        let place = |name: &str| order.iter().position(|it| it == name);
        assert_eq!(order.len(), 4, "{order:?}");
        assert!(place("t/lib 1.10.0").is_some(), "{order:?}");
        assert!(place("t/lib 1.10.0") < place("t/a 1.0.0"), "{order:?}");
        assert!(place("t/lib 1.10.0") < place("t/b 1.0.0"), "{order:?}");
    }
}

#[test]
fn the_versions_do_not_depend_on_the_order_of_the_names() {
    for needs in [["t/a", "t/b"], ["t/b", "t/a"]] {
        let world = site(&[
            ("t/top", "1.0.0", &needs.map(|name| (name, "1.0.0"))),
            ("t/a", "1.0.0", &[("t/lib", "1.0.0")]),
            ("t/b", "1.0.0", &[("t/lib", "2.0.0")]),
            (
                "t/lib",
                "1.0.0",
                &[("t/x", "3.0.0"), ("t/gone", "1.0.0"), ("t/have", "9.0.0")],
            ),
            ("t/lib", "2.0.0", &[("t/x", "1.0.0"), ("t/have", "1.0.0")]),
            ("t/x", "1.0.0", &[]),
            ("t/x", "3.0.0", &[]),
        ]);
        let mut order = resolve_with(&world, "t/top", &|need| {
            if need.package.as_str() != "t/have" {
                return Ok(false);
            }
            if need.version.as_str() == "9.0.0" {
                return Err(coded(ErrorCode::DependencyMissing, "too old"));
            }
            Ok(true)
        })
        .expect("a release that a newer one replaces stops nothing");
        order.sort();
        assert_eq!(
            order,
            [
                "t/a 1.0.0",
                "t/b 1.0.0",
                "t/lib 2.0.0",
                "t/top 1.0.0",
                "t/x 3.0.0"
            ]
        );
    }
}

#[test]
fn packages_that_need_each_other_are_refused() {
    let world = site(&[
        ("t/top", "1.0.0", &[("t/a", "1.0.0")]),
        ("t/a", "1.0.0", &[("t/b", "1.0.0")]),
        ("t/b", "1.0.0", &[("t/a", "1.0.0")]),
        ("t/self", "1.0.0", &[("t/back", "1.0.0")]),
        ("t/back", "1.0.0", &[("t/self", "0.9.0")]),
    ]);
    for (root, path) in [
        ("t/top", "t/a needs t/b needs t/a"),
        ("t/self", "t/self needs t/back needs t/self"),
    ] {
        let error = resolve(&world, root).expect_err("a cycle");
        assert_eq!(code_of(&error), Some(ErrorCode::ProviderAnswerInvalid));
        assert!(error.to_string().contains(path), "{error:#}");
    }
}

#[test]
fn a_dependency_that_the_site_does_not_have_is_named() {
    let world = site(&[("t/top", "1.0.0", &[("t/gone", "3.0.1")])]);
    let error = resolve(&world, "t/top").expect_err("a missing package");
    assert_eq!(code_of(&error), Some(ErrorCode::DependencyMissing));
    assert!(
        error.to_string().contains("t/top needs t/gone 3.0.1"),
        "{error:#}"
    );

    world.network.set(
        "https://fake.example/api/valheim/t/gone/3.0.1",
        Answer::Fails(FetchError::Timeout),
    );
    let error = resolve(&world, "t/top").expect_err("an outage");
    assert_eq!(code_of(&error), Some(ErrorCode::ProviderUnavailable));
}

#[test]
fn an_installed_dependency_is_not_read_and_its_refusal_stops_the_install() {
    let world = site(&[("t/top", "1.0.0", &[("t/have", "2.0.0")])]);
    let order = resolve_with(&world, "t/top", &|need| {
        Ok(need.package.as_str() == "t/have" && need.version.as_str() == "2.0.0")
    });
    assert_eq!(order.expect("tree"), ["t/top 1.0.0"]);
    assert_eq!(world.network.calls().len(), 1);

    let error = resolve_with(&world, "t/top", &|_| {
        Err(coded(ErrorCode::DependencyMissing, "too old"))
    })
    .expect_err("refused");
    assert_eq!(error.to_string(), "too old");
    assert_eq!(world.network.calls().len(), 2);
}

#[test]
fn a_tree_has_at_most_the_limit_of_releases() {
    for (packages, accepted) in [(TREE_LIMIT, true), (TREE_LIMIT + 1, false)] {
        let world = World::new(&[]);
        for number in 0..packages {
            let needs = if number + 1 < packages {
                vec![(format!("t/p{}", number + 1), "1.0.0")]
            } else {
                Vec::new()
            };
            let name = format!("t/p{number}");
            let item = serde_json::json!({
                "package": name, "name": name, "version": "1.0.0", "needs": needs,
            });
            let url = format!("https://fake.example/api/valheim/{name}/1.0.0");
            world.network.set(&url, body(&item));
        }
        let resolved = resolve(&world, "t/p0");
        assert_eq!(resolved.is_ok(), accepted, "{packages}");
        assert_eq!(world.network.calls().len(), TREE_LIMIT);
        if let Err(error) = resolved {
            assert_eq!(code_of(&error), Some(ErrorCode::ProviderAnswerInvalid));
        }
    }
}

struct Download {
    world: World,
    archives: ArchiveCache,
    release: ProviderRelease,
}

impl Download {
    fn of(answer: Answer) -> Self {
        let world = World::new(&[(RELEASE, body(&tool())), (DOWNLOAD, answer)]);
        let release = world
            .client()
            .release("valheim", &package(), &version())
            .expect("release");
        Self {
            archives: ArchiveCache::new(world.cache.path().join("archives")),
            world,
            release,
        }
    }

    fn get(&self, pin: Option<&ArchiveDigest>) -> Result<crate::providers::ProviderArchive> {
        self.world
            .client()
            .download(&self.archives, &self.release, pin)
    }

    fn refused(&self, pin: Option<&ArchiveDigest>, code: ErrorCode) {
        let error = self.get(pin).expect_err("refused");
        assert_eq!(code_of(&error), Some(code), "{error:#}");
        let left = fs::read_dir(self.archives.root()).map_or(0, |entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|it| it == "zip"))
                .count()
        });
        assert_eq!(left, 0, "a refused download stays in the cache");
    }
}

fn digest(bytes: &[u8]) -> ArchiveDigest {
    ArchiveDigest::new(blake3::hash(bytes).to_hex().as_str()).expect("digest")
}

#[test]
fn an_archive_downloads_once_and_only_from_the_hosts_of_the_site() {
    let moved = "https://fake.example/moved.zip";
    let download = Download::of(Answer::Redirect(moved));
    download
        .world
        .network
        .set(moved, Answer::Body(b"one".to_vec()));
    let first = download.get(None).expect("download");
    assert_eq!(first.origin, Origin::Download);
    assert_eq!(first.blake3, digest(b"one").as_str());
    assert_eq!(fs::read(&first.path).expect("archive"), b"one");

    download
        .world
        .network
        .set(moved, Answer::Body(b"two".to_vec()));
    for pin in [None, Some(digest(b"one"))] {
        let again = download.get(pin.as_ref()).expect("cache");
        assert_eq!(
            (again.origin, again.path),
            (Origin::Cache, first.path.clone())
        );
    }
    assert_eq!(download.world.network.calls().len(), 3);

    let elsewhere = Download::of(Answer::Redirect("https://evil.example/tool.zip"));
    elsewhere.refused(None, ErrorCode::ProviderUnavailable);
}

#[test]
fn other_bytes_for_a_known_version_are_refused() {
    let download = Download::of(Answer::Body(b"changed".to_vec()));
    download.refused(Some(&digest(b"first")), ErrorCode::DigestMismatch);
    let archive = download.get(Some(&digest(b"changed"))).expect("same bytes");
    assert_eq!(archive.origin, Origin::Download);
}

#[test]
fn a_broken_or_cancelled_download_leaves_no_archive() {
    Download::of(Answer::Broken).refused(None, ErrorCode::DownloadFailed);
    let download = Download::of(Answer::Body(b"one".to_vec()));
    download.world.control.token().cancel();
    download.refused(None, ErrorCode::Cancelled);
}
