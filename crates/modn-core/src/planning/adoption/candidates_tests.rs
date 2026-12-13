use super::*;
use crate::planning::{preview, PlanRequest};
use crate::transactions::AdoptionApproval;
use std::io::Write;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

const GAME: &str = "cyberpunk-2077";

struct Fixture {
    root: TempDir,
    store: Store,
    game: PathBuf,
    roots: ManagerRoots,
}

impl Fixture {
    fn new(roots: &ManagerRoots) -> Self {
        let root = tempfile::tempdir().expect("temp");
        let game = root.path().join("game");
        fs::create_dir_all(game.join("bin/x64")).expect("game");
        fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("marker");
        let store = Store::open(&root.path().join("state/state.sqlite")).expect("state");
        Self {
            root,
            store,
            game,
            roots: roots.clone(),
        }
    }

    fn archive(&self, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = self.root.path().join(name);
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("archive"));
        for (entry, bytes) in entries {
            zip.start_file(*entry, SimpleFileOptions::default())
                .expect("entry");
            zip.write_all(bytes).expect("bytes");
        }
        zip.finish().expect("finish");
        path
    }

    fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.game.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        fs::write(path, bytes).expect("write");
    }

    fn candidates(&self, sources: &[CandidateSource]) -> Vec<AdoptionCandidate> {
        adoption_candidates(&self.store, &self.roots, GAME, &self.game, sources, None)
            .expect("candidates")
    }
}

fn evidence(candidate: &AdoptionCandidate) -> Vec<(&str, FileEvidence)> {
    candidate
        .files
        .iter()
        .map(|file| (file.destination.as_str(), file.evidence))
        .collect()
}

const A: &str = "archive/pc/mod/a.archive";
const B: &str = "archive/pc/mod/b.archive";
const C: &str = "archive/pc/mod/c.archive";
const D: &str = "archive/pc/mod/d.archive";

#[test]
fn matching_reports_exact_partial_and_unplannable_candidates_in_order() {
    crate::test_support::seeded_roots(|roots| {
        let fixture = Fixture::new(roots);
        fixture.write(A, b"alpha");
        fixture.write(B, b"bravo");
        fixture.write(C, b"charlie");
        let exact = fixture.archive("exact.zip", &[(A, b"alpha"), (B, b"bravo")]);
        let partial = fixture.archive(
            "partial.zip",
            &[
                (A, b"alpha"),
                (B, b"BRAVO"),
                (C, b"other size"),
                (D, b"delta"),
            ],
        );
        let unplannable = fixture.archive("loose.zip", &[("notes/readme.md", b"hi")]);

        let candidates = fixture.candidates(&[
            CandidateSource::archive(unplannable.clone()),
            CandidateSource::archive(partial.clone()),
            CandidateSource::cached(exact.clone(), "example".into(), "1.0".into()),
        ]);
        let order: Vec<_> = candidates
            .iter()
            .map(|candidate| (candidate.archive.clone(), candidate.confidence))
            .collect();
        assert_eq!(
            order,
            [
                (exact, Confidence::Exact),
                (partial, Confidence::Partial),
                (unplannable, Confidence::None),
            ]
        );
        assert_eq!(candidates[0].mod_id.as_deref(), Some("example"));
        assert_eq!((candidates[0].matched, candidates[0].total), (2, 2));
        assert_eq!(
            evidence(&candidates[1]),
            [
                (A, FileEvidence::Crc32Match),
                (B, FileEvidence::Crc32Mismatch),
                (C, FileEvidence::SizeMismatch),
                (D, FileEvidence::Missing),
            ]
        );
        assert!(!candidates[2].blockers.is_empty());
        assert!(candidates[2].files.is_empty());
    });
}

#[test]
fn matching_never_writes_and_skips_managed_files() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        let installed = fixture.archive("installed.zip", &[(C, b"charlie")]);
        let plan = preview(&PlanRequest::new(
            &fixture.roots,
            GAME,
            &fixture.game,
            &installed,
        ))
        .expect("plan");
        fixture
            .store
            .install_operations_zip(&fixture.game, &installed, &plan)
            .expect("install");
        fixture.write(A, b"alpha");
        let before = fs::metadata(fixture.game.join(A))
            .and_then(|metadata| metadata.modified())
            .expect("mtime");
        let candidate = fixture.archive("both.zip", &[(A, b"alpha"), (C, b"charlie")]);

        let result = fixture.candidates(&[CandidateSource::archive(candidate)]);
        assert_eq!(
            evidence(&result[0]),
            [(A, FileEvidence::Crc32Match), (C, FileEvidence::Managed)]
        );
        assert_eq!(result[0].confidence, Confidence::Partial);
        assert_eq!(
            fs::metadata(fixture.game.join(A))
                .and_then(|metadata| metadata.modified())
                .expect("mtime"),
            before,
            "matching only reads"
        );
        assert_eq!(
            fixture
                .store
                .installed(&fixture.game)
                .expect("installed")
                .len(),
            1
        );
    });
}

#[test]
fn an_exact_candidate_adopts_only_with_approval_and_uninstalls() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        fixture.write(A, b"alpha");
        let archive = fixture.archive("manual.zip", &[(A, b"alpha")]);
        let candidate = &fixture.candidates(&[CandidateSource::archive(archive.clone())])[0];
        assert_eq!(candidate.confidence, Confidence::Exact);
        let digest = candidate.archive_blake3.clone();

        let adopt = |fixture: &mut Fixture, approval| {
            fixture.store.adopt_archive(
                &fixture.roots,
                GAME,
                &fixture.game,
                &archive,
                &digest,
                approval,
            )
        };
        assert!(adopt(&mut fixture, AdoptionApproval::Denied).is_err());
        assert!(fixture
            .store
            .installed(&fixture.game)
            .expect("installed")
            .is_empty());
        let package = adopt(&mut fixture, AdoptionApproval::Acknowledged).expect("adopt");
        assert_eq!(
            evidence(&fixture.candidates(&[CandidateSource::archive(archive.clone())])[0]),
            [(A, FileEvidence::Managed)],
            "adopted files are managed"
        );
        fixture
            .store
            .uninstall(&fixture.game, &package.id)
            .expect("uninstall");
        assert!(!fixture.game.join(A).exists());
    });
}
