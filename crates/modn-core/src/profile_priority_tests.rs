use super::*;
use crate::state::Store;
use tempfile::tempdir;

const GAME: &str = "/game";

struct Fixture {
    _temp: tempfile::TempDir,
    store: Store,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempdir().expect("fixture");
        let store = Store::open(&temp.path().join("state.sqlite")).expect("state");
        Self { _temp: temp, store }
    }

    fn run(&self, sql: &str, values: impl rusqlite::Params) {
        self.store.connection.execute(sql, values).expect(sql);
    }

    fn package(&self, id: &str) {
        self.run(
            "INSERT INTO managed_packages(id,game_path,archive_blake3) VALUES (?1,?2,'hash')",
            params![id, GAME],
        );
    }

    fn profile(&self, id: &str, active: bool) {
        self.run(
            "INSERT INTO profiles(id,game_path,name,active) VALUES (?1,?2,?1,?3)",
            params![id, GAME, active as i64],
        );
    }

    fn member(&self, profile: &str, package: &str, priority: i64, enabled: bool) {
        self.run(
            "INSERT INTO profile_packages(profile_id,package_id,priority,enabled)
             VALUES (?1,?2,?3,?4)",
            params![profile, package, priority, enabled as i64],
        );
    }

    fn claim(&self, package: &str, root: &str, path: &str) {
        self.run(
            "INSERT INTO file_claims
             (package_id,game_path,root,path_key,relative_path,archive_entry,blake3,bytes)
             VALUES (?1,?2,?3,?4,?4,?4,?1,7)",
            params![package, GAME, root, path],
        );
    }

    fn paths(&self, profile: &str) -> Vec<(String, String, Vec<String>)> {
        profile_paths(&self.store.connection, GAME, profile)
            .expect("profile paths")
            .into_iter()
            .map(|path| {
                (
                    path.root,
                    path.path_key,
                    path.claims
                        .into_iter()
                        .map(|claim| claim.package_id)
                        .collect(),
                )
            })
            .collect()
    }
}

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

#[test]
fn the_highest_priority_wins_and_paths_are_sorted() {
    let fixture = Fixture::new();
    fixture.profile("p", true);
    for (package, priority) in [("low", 1), ("high", 9), ("mid", 5)] {
        fixture.package(package);
        fixture.member("p", package, priority, true);
    }
    fixture.claim("low", "game", "b.txt");
    fixture.claim("high", "game", "b.txt");
    fixture.claim("mid", "game", "b.txt");
    fixture.claim("low", "game", "a.txt");
    fixture.claim("mid", "data", "z.txt");

    assert_eq!(
        fixture.paths("p"),
        vec![
            ("data".to_owned(), "z.txt".to_owned(), names(&["mid"])),
            ("game".to_owned(), "a.txt".to_owned(), names(&["low"])),
            (
                "game".to_owned(),
                "b.txt".to_owned(),
                names(&["high", "mid", "low"])
            ),
        ]
    );
}

#[test]
fn priority_beats_package_id_order() {
    let fixture = Fixture::new();
    fixture.profile("p", true);
    for (package, priority) in [("zeta", 4), ("alpha", 3)] {
        fixture.package(package);
        fixture.member("p", package, priority, true);
        fixture.claim(package, "game", "same.txt");
    }

    let paths = profile_paths(&fixture.store.connection, GAME, "p").expect("paths");
    assert_eq!(paths.len(), 1);
    assert_eq!(paths[0].winner().package_id, "zeta");
    assert_eq!(paths[0].winner().priority, 4);
}

#[test]
fn a_profile_cannot_hold_two_members_at_one_priority() {
    let fixture = Fixture::new();
    fixture.profile("p", true);
    fixture.package("a");
    fixture.package("b");
    fixture.member("p", "a", 3, true);
    let duplicate = fixture.store.connection.execute(
        "INSERT INTO profile_packages(profile_id,package_id,priority,enabled)
         VALUES ('p','b',3,1)",
        [],
    );
    assert!(
        duplicate.is_err(),
        "priority is unique per profile, so the package_id tie-break never decides a winner"
    );
}

#[test]
fn disabled_members_and_other_profiles_do_not_claim() {
    let fixture = Fixture::new();
    fixture.profile("p", true);
    fixture.profile("q", false);
    for package in ["on", "off", "other"] {
        fixture.package(package);
        fixture.claim(package, "game", "x.txt");
    }
    fixture.member("p", "on", 1, true);
    fixture.member("p", "off", 9, false);
    fixture.member("q", "other", 9, true);

    assert_eq!(
        fixture.paths("p"),
        vec![("game".to_owned(), "x.txt".to_owned(), names(&["on"]))]
    );
}

#[test]
fn active_path_claims_read_one_path_of_the_active_profile() {
    let fixture = Fixture::new();
    fixture.profile("inactive", false);
    fixture.profile("active", true);
    for (package, priority) in [("a", 1), ("b", 2)] {
        fixture.package(package);
        fixture.member("active", package, priority, true);
        fixture.claim(package, "game", "x.txt");
        fixture.claim(package, "game", "y.txt");
    }
    fixture.package("c");
    fixture.member("inactive", "c", 99, true);
    fixture.claim("c", "game", "x.txt");

    let claims = active_path_claims(&fixture.store.connection, GAME, "game", "x.txt")
        .expect("active path claims");
    let ids: Vec<&str> = claims
        .iter()
        .map(|claim| claim.package_id.as_str())
        .collect();
    assert_eq!(ids, ["b", "a"]);
    assert!(claims.iter().all(|claim| claim.path_key == "x.txt"));
}

#[test]
fn no_active_profile_means_no_active_claims() {
    let fixture = Fixture::new();
    fixture.profile("p", false);
    fixture.package("a");
    fixture.member("p", "a", 1, true);
    fixture.claim("a", "game", "x.txt");

    let claims =
        active_path_claims(&fixture.store.connection, GAME, "game", "x.txt").expect("claims");
    assert!(claims.is_empty());
}
