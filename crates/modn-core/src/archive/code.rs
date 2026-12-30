use super::{inspect, ArchiveFormat};
use crate::planning::InstallPlan;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const HEAD_LIMIT: u64 = 4096;
const CLR_DIRECTORY: usize = 14;

/// The destinations of a plan that hold program code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CodeFiles {
    /// .NET libraries, which a mod loader runs inside the game.
    pub plugins: Vec<String>,
    /// Native libraries, which the game process can load by itself.
    pub native: Vec<String>,
}

/// Find the libraries that `plan` places from the ZIP file `archive`.
///
/// A `.dll` with a .NET header is a plug-in. Any other `.dll`, `.so` or
/// `.dylib` counts as native, also one that Modn cannot read as a library.
/// This reads headers and runs nothing.
///
/// # Errors
///
/// Returns an error when `archive` is not a readable ZIP file or has no entry
/// that the plan names.
pub fn code_files(archive: &Path, plan: &InstallPlan) -> Result<CodeFiles> {
    let mut found = CodeFiles::default();
    let inspection = inspect(archive)?;
    if inspection.format != ArchiveFormat::Zip {
        bail!("the archive is not a ZIP file");
    }
    let names: HashMap<&str, &str> = inspection
        .files
        .iter()
        .map(|file| {
            let original = file.original_entry.as_deref().unwrap_or(&file.entry);
            (file.entry.as_str(), original)
        })
        .collect();
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    for operation in &plan.operations {
        let lower = operation.destination.to_ascii_lowercase();
        let extension = lower.rsplit('.').next().unwrap_or_default();
        let plugin = match extension {
            "dll" => {
                let name = names
                    .get(operation.source.as_str())
                    .with_context(|| format!("the archive has no entry {}", operation.source))?;
                let mut head = Vec::new();
                zip.by_name(name)?.take(HEAD_LIMIT).read_to_end(&mut head)?;
                has_dotnet_header(&head)
            }
            "so" | "dylib" => false,
            _ => continue,
        };
        let list = if plugin {
            &mut found.plugins
        } else {
            &mut found.native
        };
        list.push(operation.destination.clone());
    }
    Ok(found)
}

fn has_dotnet_header(head: &[u8]) -> bool {
    dotnet_directory(head).is_some_and(|address| address != 0)
}

fn dotnet_directory(head: &[u8]) -> Option<u32> {
    let word = |at: usize| Some(u16::from_le_bytes(head.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
    let signature = usize::try_from(long(0x3c)?).ok()?;
    if head.get(..2)? != b"MZ" || head.get(signature..signature.checked_add(4)?)? != b"PE\0\0" {
        return None;
    }
    let optional = signature + 24;
    let directories = optional
        + match word(optional)? {
            0x10b => 96,
            0x20b => 112,
            _ => return None,
        };
    if usize::try_from(long(directories - 4)?).ok()? <= CLR_DIRECTORY {
        return None;
    }
    long(directories + CLR_DIRECTORY * 8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planning::{PlanStatus, PlannedFile};
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn library(magic: u16, directories: usize, dotnet: u32) -> Vec<u8> {
        let mut bytes = vec![0; 0x80];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c] = 0x80;
        bytes.extend(b"PE\0\0");
        bytes.extend([0; 20]);
        let mut optional = vec![0; if magic == 0x10b { 96 } else { 112 }];
        optional[..2].copy_from_slice(&magic.to_le_bytes());
        let count = optional.len() - 4;
        let declared = u32::try_from(directories).expect("count");
        optional[count..].copy_from_slice(&declared.to_le_bytes());
        bytes.extend(optional);
        for directory in 0..16 {
            let address = if directory == CLR_DIRECTORY {
                dotnet
            } else {
                7
            };
            bytes.extend(address.to_le_bytes());
            bytes.extend([0; 4]);
        }
        bytes
    }

    #[test]
    fn only_a_dotnet_header_makes_a_library_a_plugin() {
        for magic in [0x10b, 0x20b] {
            assert!(has_dotnet_header(&library(magic, 16, 8)));
            assert!(!has_dotnet_header(&library(magic, 16, 0)));
            assert!(!has_dotnet_header(&library(magic, 14, 8)));
        }
        assert!(!has_dotnet_header(&library(0x107, 16, 8)));
        let whole = library(0x20b, 16, 8);
        for length in 0..whole.len() - 12 {
            assert!(!has_dotnet_header(&whole[..length]), "{length}");
        }
        let mut far = whole;
        far[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!has_dotnet_header(&far));
    }

    #[test]
    fn a_plan_lists_its_libraries_by_kind() {
        let temp = tempfile::tempdir().expect("folder");
        let archive = temp.path().join("mod.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).expect("archive"));
        let dotnet = library(0x10b, 16, 8);
        let files: [(&str, &[u8]); 5] = [
            ("plugins/Mod.DLL", &dotnet),
            ("winhttp.dll", &library(0x20b, 16, 0)),
            ("broken.dll", b"text"),
            ("lib/loader.so", b"\x7fELF"),
            ("readme.txt", b"MZ"),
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
            content_base: None,
            content_root: None,
            overrides: Vec::new(),
        };
        let found = code_files(&archive, &plan).expect("code");
        assert_eq!(found.plugins, ["game/plugins/Mod.DLL"]);
        assert_eq!(
            found.native,
            ["game/winhttp.dll", "game/broken.dll", "game/lib/loader.so"]
        );

        plan.operations[0].source = "missing.dll".into();
        assert!(code_files(&archive, &plan).is_err());
    }
}
