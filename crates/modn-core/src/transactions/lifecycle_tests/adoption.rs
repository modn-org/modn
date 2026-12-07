use super::Fixture;
use crate::error::{code_of, ErrorCode};
use crate::progress::{CancellationToken, OperationControl};
use crate::transactions::AdoptionApproval;
use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
use std::fs;
use std::io::Cursor;

#[test]
fn manual_redmod_adoption_claims_files_without_unknown_descendants() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        let entries: &[(&str, &[u8])] = &[
            (
                "mods/Manual/info.json",
                br#"{"name":"Manual","version":"1"}"#,
            ),
            ("mods/Manual/archives/a.archive", b"manual"),
        ];
        let archive = fixture.archive("manual-redmod.zip", entries);
        for (relative, bytes) in entries {
            fixture.write(relative, bytes);
        }
        fixture.write("mods/Manual/unknown.txt", b"preserve");
        let package = fixture
            .adopt(&archive, AdoptionApproval::Acknowledged)
            .unwrap();
        assert_eq!(package.files.len(), 2);
        assert!(package.directories.is_empty());
        assert_eq!(
            package.archive_blake3,
            crate::archive::inspect(&archive).unwrap().blake3
        );
        for file in &package.files {
            let bytes = fs::read(fixture.game.join(&file.destination)).unwrap();
            assert_eq!(
                file.blake3,
                blake3::hash(&bytes).to_hex().to_string(),
                "adoption must record the BLAKE3 digest of each owned file"
            );
        }
        fixture.store.uninstall(&fixture.game, &package.id).unwrap();
        assert_eq!(
            fs::read(fixture.game.join("mods/Manual/unknown.txt")).unwrap(),
            b"preserve"
        );
    });
}

#[test]
fn adoption_refuses_size_mismatch_and_files_owned_by_another_package() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        let path = "archive/pc/mod/a.archive";
        let archive = fixture.archive("owned.zip", &[(path, b"one")]);
        let package = fixture.install(&archive);
        let incoming = fixture.archive(
            "incoming.zip",
            &[(path, b"one"), ("archive/pc/mod/b.archive", b"two")],
        );
        fixture.write("archive/pc/mod/b.archive", b"two");
        assert!(fixture
            .adopt(&incoming, AdoptionApproval::Acknowledged)
            .is_err());
        assert_eq!(fixture.store.installed(&fixture.game).unwrap().len(), 1);
        fixture.store.uninstall(&fixture.game, &package.id).unwrap();
        fixture.write(path, b"too long");
        assert!(fixture
            .adopt(&incoming, AdoptionApproval::Acknowledged)
            .is_err());
        assert!(fixture.store.installed(&fixture.game).unwrap().is_empty());
        assert_eq!(fs::read(fixture.game.join(path)).unwrap(), b"too long");
        assert_eq!(
            fs::read(fixture.game.join("archive/pc/mod/b.archive")).unwrap(),
            b"two"
        );
    });
}

#[test]
fn cancelled_control_stops_zip_and_7z_adoption() {
    crate::test_support::seeded_roots(|roots| {
        let mut fixture = Fixture::new(roots);
        let zip_rel = "archive/pc/mod/zipped.archive";
        let sevenz_rel = "archive/pc/mod/sevenz.archive";
        let zip_archive = fixture.archive("cancelled.zip", &[(zip_rel, b"zip bytes")]);
        fixture.write(zip_rel, b"zip bytes");

        let sevenz_archive = fixture.root.path().join("cancelled.7z");
        let mut writer = ArchiveWriter::create(&sevenz_archive).unwrap();
        writer
            .push_archive_entries(
                vec![ArchiveEntry::new_file(sevenz_rel)],
                vec![sevenz_rust2::SourceReader::new(Cursor::new(
                    b"7z bytes".as_slice(),
                ))],
            )
            .unwrap();
        writer.finish().unwrap();
        fixture.write(sevenz_rel, b"7z bytes");

        let token = CancellationToken::new();
        token.cancel();
        fixture
            .store
            .set_control(OperationControl::new(token, |_| {}));

        let zip_error = fixture
            .adopt(&zip_archive, AdoptionApproval::Acknowledged)
            .expect_err("cancelled zip adoption");
        assert_eq!(code_of(&zip_error), Some(ErrorCode::Cancelled));

        let sevenz_error = fixture
            .adopt(&sevenz_archive, AdoptionApproval::Acknowledged)
            .expect_err("cancelled 7z adoption");
        assert_eq!(code_of(&sevenz_error), Some(ErrorCode::Cancelled));

        assert!(fixture.store.installed(&fixture.game).unwrap().is_empty());
    });
}
