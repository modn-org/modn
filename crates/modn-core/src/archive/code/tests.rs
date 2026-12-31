use super::*;
use crate::planning::{PlanStatus, PlannedFile};
use std::io::Write;
use zip::write::SimpleFileOptions;

const OPTIONAL: usize = 0x98;
const RAW: usize = 0x200;
const HEADER: usize = RAW + 0x10;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn directories(wide: bool) -> usize {
    OPTIONAL + if wide { 112 } else { 96 }
}

fn section(wide: bool) -> usize {
    directories(wide) + 16 * 8
}

fn library(wide: bool) -> Vec<u8> {
    let mut bytes = vec![0; RAW + 0x200];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x86] = 1;
    bytes[0x94] = u8::try_from(section(wide) - OPTIONAL).expect("size");
    put(&mut bytes, OPTIONAL, if wide { 0x20b } else { 0x10b });
    put(&mut bytes, OPTIONAL + 32, 0x2000);
    put(&mut bytes, directories(wide) - 4, 16);
    put(&mut bytes, directories(wide) + 14 * 8, 0x2010);
    put(&mut bytes, directories(wide) + 14 * 8 + 4, 72);
    put(&mut bytes, section(wide) + 12, 0x2000);
    put(&mut bytes, section(wide) + 16, 0x200);
    put(&mut bytes, section(wide) + 20, 0x200);
    put(&mut bytes, HEADER, 72);
    put(&mut bytes, HEADER + 8, 0x2080);
    put(&mut bytes, HEADER + 16, 1);
    bytes[RAW + 0x80..RAW + 0x84].copy_from_slice(b"BSJB");
    bytes[RAW + 0x100..RAW + 0x102].copy_from_slice(b"\xff\x25");
    bytes
}

fn is_plugin(bytes: &[u8]) -> bool {
    Image::parse(bytes).is_some_and(|image| image.is_only_dotnet())
}

#[test]
fn only_a_whole_dotnet_library_is_a_plugin() {
    for wide in [false, true] {
        let whole = library(wide);
        assert!(is_plugin(&whole));
        let accepted = [(OPTIONAL + 16, 0x2100), (HEADER + 16, 0x9)];
        let refused = [
            (0, 0),
            (0x3c, 0x84),
            (0x3c, u32::MAX),
            (0x84, 0),
            (OPTIONAL, 0x107),
            (OPTIONAL + 16, 0x2080),
            (OPTIONAL + 16, 0x9000),
            (OPTIONAL + 32, 0x200),
            (directories(wide) - 4, 14),
            (directories(wide), 0x2000),
            (directories(wide) + 9 * 8, 0x2000),
            (directories(wide) + 14 * 8, 0),
            (directories(wide) + 14 * 8, 0x21f0),
            (directories(wide) + 14 * 8 + 4, 8),
            (section(wide) + 16, 0x40),
            (section(wide) + 20, 0x201),
            (HEADER, 8),
            (HEADER + 8, 0x2084),
            (HEADER + 16, 0),
            (HEADER + 16, 0x11),
            (HEADER + 64, 0x2000),
        ];
        for (changes, expected) in [(&accepted[..], true), (&refused[..], false)] {
            for (at, value) in changes {
                let mut bytes = whole.clone();
                put(&mut bytes, *at, *value);
                assert_eq!(is_plugin(&bytes), expected, "{wide} {at:#x} {value:#x}");
            }
        }
        for length in 0..RAW + 0x84 {
            assert!(!is_plugin(&whole[..length]), "{length}");
        }
    }
}

#[test]
fn a_plan_lists_its_libraries_by_kind() {
    let temp = tempfile::tempdir().expect("folder");
    let archive = temp.path().join("mod.zip");
    let mut zip = zip::ZipWriter::new(File::create(&archive).expect("archive"));
    let dotnet = library(false);
    let mut native = library(true);
    put(&mut native, HEADER + 16, 0);
    let files: [(&str, &[u8]); 12] = [
        ("plugins/Mod.DLL", &dotnet),
        ("plugins/Off.dll.old", &dotnet),
        ("winhttp.dll", &native),
        ("broken.dll", b"text"),
        ("proxy.asi", &dotnet),
        ("lib/loader.so", b"\x7fELF"),
        ("lib/loader.so.1.2", b"text"),
        ("lib/hidden.dat", b"\x7fELF"),
        ("hidden.bin", &native),
        ("tool.exe", &native),
        ("readme.txt", b"MZ"),
        ("notes.so.txt", b""),
    ];
    let mut operations = Vec::new();
    for (name, bytes) in files {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(bytes).expect("bytes");
        operations.push(PlannedFile {
            root: "game".into(),
            source: name.into(),
            destination: format!("game/{name}"),
            bytes: bytes.len() as u64,
            kind: "file-copy".into(),
            owned_directory: None,
        });
    }
    zip.finish().expect("archive");
    let mut plan = InstallPlan {
        archive_blake3: String::new(),
        game_installation: temp.path().to_path_buf(),
        status: PlanStatus::Reviewable,
        metadata_only: true,
        operations,
        blockers: Vec::new(),
        skipped_generated_files: Vec::new(),
        kept_settings: Vec::new(),
        settings_folders: Vec::new(),
        content_base: None,
        content_root: None,
        overrides: Vec::new(),
    };
    let found = code_files(&archive, &plan).expect("code");
    assert_eq!(
        found.plugins,
        ["game/plugins/Mod.DLL", "game/plugins/Off.dll.old"]
    );
    assert_eq!(
        found.native,
        [
            "game/winhttp.dll",
            "game/broken.dll",
            "game/proxy.asi",
            "game/lib/loader.so",
            "game/lib/loader.so.1.2",
            "game/lib/hidden.dat",
            "game/hidden.bin",
        ]
    );

    plan.operations[0].source = "missing.dll".into();
    assert!(code_files(&archive, &plan).is_err());
}
