//! Staging and hashing archive members (ZIP and 7z) for install, adoption,
//! restore, undo verification, and profile switches.

use super::controlled_io::copy;
use super::journal::{digest, JournalFile};
use crate::archive::{ArchiveFormat, Inspection};
use crate::planning::InstallPlan;
use crate::progress::{Cancelled, OperationControl};
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// One archive member requested for staging or hashing.
#[derive(Clone, Copy)]
pub(super) struct MemberRequest<'a> {
    pub(super) ordinal: usize,
    pub(super) source: &'a str,
    pub(super) bytes: u64,
}

/// One staged member on disk with its verified byte count and BLAKE3 digest.
pub(super) struct StagedMember {
    pub(super) ordinal: usize,
    pub(super) path: PathBuf,
    pub(super) blake3: String,
    pub(super) bytes: u64,
}

fn decoder_order(mut archive: sevenz_rust2::Archive) -> Result<sevenz_rust2::Archive> {
    let mut groups = vec![Vec::new(); archive.blocks.len()];
    let mut streamless = Vec::new();
    let original_map = std::mem::take(&mut archive.stream_map.file_block_index);
    if archive.files.len() != original_map.len() {
        return Err(anyhow!("invalid 7z stream map length"));
    }
    for (entry, block) in std::mem::take(&mut archive.files)
        .into_iter()
        .zip(original_map)
    {
        if entry.has_stream {
            let group = block
                .and_then(|id| groups.get_mut(id))
                .context("7z data stream has no valid compression block")?;
            group.push(entry);
        } else {
            streamless.push(entry);
        }
    }
    let mut map = Vec::new();
    let mut first = Vec::with_capacity(groups.len());
    for (block, group) in groups.into_iter().enumerate() {
        first.push(archive.files.len());
        for entry in group {
            archive.files.push(entry);
            map.push(Some(block));
        }
    }
    for entry in streamless {
        archive.files.push(entry);
        map.push(None);
    }
    archive.stream_map.file_block_index = map;
    archive.stream_map.block_first_file_index = first;
    Ok(archive)
}

/// Stage the requested archive members (ZIP or 7z) into `staging` as
/// `<ordinal>.bin`, returning them in the same order as `requests`.
pub(super) fn stage_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[MemberRequest<'_>],
    staging: &Path,
    control: &OperationControl,
) -> Result<Vec<StagedMember>> {
    match inspection.format {
        ArchiveFormat::Zip => stage_zip_members(archive, inspection, requests, staging, control),
        ArchiveFormat::SevenZ => stage_7z_members(archive, inspection, requests, staging, control),
        _ => bail!("archive format cannot be installed"),
    }
}

/// Hash one ZIP member in memory without extracting it to disk.
pub(super) fn hash_zip_member(
    archive: &Path,
    inspection: &Inspection,
    source: &str,
    expected_bytes: u64,
    control: &OperationControl,
) -> Result<String> {
    let mut digests = hash_zip_members(archive, inspection, &[(source, expected_bytes)], control)?;
    Ok(digests.pop().expect("one request produces one digest"))
}

/// Hash requested ZIP members in memory from a single archive open.
pub(super) fn hash_zip_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[(&str, u64)],
    control: &OperationControl,
) -> Result<Vec<String>> {
    let original: HashMap<&str, &str> = inspection
        .files
        .iter()
        .map(|file| {
            (
                file.entry.as_str(),
                file.original_entry.as_deref().unwrap_or(&file.entry),
            )
        })
        .collect();
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    let mut digests = Vec::with_capacity(requests.len());
    for &(source, expected_bytes) in requests {
        control.checkpoint()?;
        let archive_name = original
            .get(source)
            .copied()
            .with_context(|| format!("source is not present in inspected archive: {source}"))?;
        let mut input = zip.by_name(archive_name)?;
        if input.is_dir() {
            bail!("archive metadata changed for {source}");
        }
        digests.push(hash_reader(&mut input, expected_bytes, control, source)?);
    }
    Ok(digests)
}

fn hash_reader(
    input: &mut impl Read,
    expected_bytes: u64,
    control: &OperationControl,
    source: &str,
) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut remaining = expected_bytes.saturating_add(1);
    let mut copied = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    while remaining > 0 {
        control.checkpoint()?;
        let limit = remaining.min(buffer.len() as u64) as usize;
        let read = input.read(&mut buffer[..limit])?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        copied += read as u64;
        remaining -= read as u64;
    }
    if copied != expected_bytes {
        bail!("archive extraction size mismatch for {source}");
    }
    Ok(hasher.finalize().to_hex().to_string())
}

fn stage_zip_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[MemberRequest<'_>],
    staging: &Path,
    control: &OperationControl,
) -> Result<Vec<StagedMember>> {
    let original: HashMap<&str, &str> = inspection
        .files
        .iter()
        .map(|file| {
            (
                file.entry.as_str(),
                file.original_entry.as_deref().unwrap_or(&file.entry),
            )
        })
        .collect();
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    let mut staged = Vec::with_capacity(requests.len());
    for request in requests {
        control.checkpoint()?;
        let archive_name = original
            .get(request.source)
            .copied()
            .context("source is not present in inspected ZIP")?;
        let mut input = zip.by_name(archive_name)?;
        if input.is_dir() || input.size() != request.bytes {
            bail!("archive metadata changed for {}", request.source);
        }
        let path = staging.join(format!("{}.bin", request.ordinal));
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        let copied = copy(&mut input, &mut output, request.bytes + 1, control)?;
        output.flush()?;
        output.sync_all()?;
        drop(output);
        if copied != request.bytes {
            bail!("archive extraction size mismatch for {}", request.source);
        }
        staged.push(StagedMember {
            ordinal: request.ordinal,
            blake3: digest(&path)?,
            path,
            bytes: copied,
        });
    }
    Ok(staged)
}

fn stage_7z_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[MemberRequest<'_>],
    staging: &Path,
    control: &OperationControl,
) -> Result<Vec<StagedMember>> {
    let original: HashMap<&str, &str> = inspection
        .files
        .iter()
        .map(|entry| {
            (
                entry.entry.as_str(),
                entry.original_entry.as_deref().unwrap_or(&entry.entry),
            )
        })
        .collect();
    let mut selected: HashMap<&str, usize> = HashMap::with_capacity(requests.len());
    for (index, request) in requests.iter().enumerate() {
        let name = original
            .get(request.source)
            .copied()
            .context("source is not present in inspected 7z")?;
        selected.insert(name, index);
    }
    let mut staged: Vec<Option<StagedMember>> = std::iter::repeat_with(|| None)
        .take(requests.len())
        .collect();
    let metadata = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty())?
        .archive()
        .clone();
    let mut reader = sevenz_rust2::ArchiveReader::from_archive(
        decoder_order(metadata)?,
        File::open(archive)?,
        sevenz_rust2::Password::empty(),
    );
    let mut cancelled = false;
    reader.for_each_entries(|entry, input| {
        if control.checkpoint().is_err() {
            cancelled = true;
            return Ok(false);
        }
        if entry.is_directory {
            return Ok(true);
        }
        let Some(&index) = selected.get(entry.name.as_str()) else {
            // Solid 7z blocks are sequential: even ignored files must be drained
            // before the decoder can reach the next selected member.
            let copied = match copy(input, &mut io::sink(), entry.size + 1, control) {
                Ok(copied) => copied,
                Err(error) => return stop(error, &mut cancelled),
            };
            if copied != entry.size {
                return Err(sevenz_rust2::Error::Other(
                    format!("truncated unselected 7z entry: {}", entry.name).into(),
                ));
            }
            return Ok(true);
        };
        let request = &requests[index];
        if staged[index].is_some() || entry.size != request.bytes {
            return Err(sevenz_rust2::Error::Other(
                format!("duplicate or changed archive entry: {}", entry.name).into(),
            ));
        }
        let staged_file = (|| -> Result<StagedMember> {
            let path = staging.join(format!("{}.bin", request.ordinal));
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)?;
            let copied = copy(input, &mut output, request.bytes + 1, control)?;
            output.flush()?;
            output.sync_all()?;
            drop(output);
            if copied != request.bytes {
                bail!("7z extraction size mismatch: {}", request.source);
            }
            Ok(StagedMember {
                ordinal: request.ordinal,
                blake3: digest(&path)?,
                path,
                bytes: copied,
            })
        })();
        match staged_file {
            Ok(file) => staged[index] = Some(file),
            Err(error) => return stop(error, &mut cancelled),
        }
        Ok(true)
    })?;
    if cancelled {
        return Err(Cancelled.into());
    }
    staged
        .into_iter()
        .enumerate()
        .map(|(index, file)| {
            file.ok_or_else(|| anyhow!("missing selected 7z member: {}", requests[index].source))
        })
        .collect()
}

/// Stage every operation of `plan` (ZIP or 7z) into `staging`, returning the
/// corresponding [`JournalFile`] records.
pub(super) fn stage_plan(
    archive: &Path,
    inspection: &Inspection,
    plan: &InstallPlan,
    staging: &Path,
    control: &OperationControl,
) -> Result<Vec<JournalFile>> {
    let requests: Vec<MemberRequest<'_>> = plan
        .operations
        .iter()
        .enumerate()
        .map(|(ordinal, op)| MemberRequest {
            ordinal,
            source: op.source.as_str(),
            bytes: op.bytes,
        })
        .collect();
    let staged = stage_members(archive, inspection, &requests, staging, control)?;
    staged
        .into_iter()
        .zip(&plan.operations)
        .map(|(member, op)| {
            Ok(JournalFile {
                ordinal: member.ordinal,
                root: crate::state::RootKind::from_label(&op.root)
                    .context("plan operation has an unknown root")?,
                destination: op.destination.clone(),
                archive_entry: op.source.clone(),
                blake3: member.blake3,
                bytes: member.bytes,
            })
        })
        .collect()
}

/// End a 7z entry callback with `error`, remembering a cancellation.
///
/// The decoder callback can only return a `sevenz_rust2::Error`, so a
/// cancellation stops the walk and `stage_7z_members` reports it after the walk.
fn stop(error: anyhow::Error, cancelled: &mut bool) -> Result<bool, sevenz_rust2::Error> {
    if error.downcast_ref::<Cancelled>().is_some() {
        *cancelled = true;
        return Ok(false);
    }
    Err(sevenz_rust2::Error::Other(format!("{error:#}").into()))
}

#[cfg(test)]
mod tests {
    use super::decoder_order;
    use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, Password, SourceReader};
    use std::collections::HashMap;
    use std::fs::File;
    use std::io::Cursor;
    use tempfile::tempdir;

    #[test]
    fn interleaved_streamless_directory_keeps_both_solid_members_decodable() {
        let temp = tempdir().expect("fixture");
        let path = temp.path().join("solid.7z");
        let a = "r6/scripts/Example/A.reds";
        let b = "r6/scripts/Example/B.reds";
        let directory = "r6/scripts/Example/empty/";
        let mut writer = ArchiveWriter::create(&path).expect("writer");
        writer
            .push_archive_entries(
                vec![ArchiveEntry::new_file(a), ArchiveEntry::new_file(b)],
                vec![
                    SourceReader::new(Cursor::new(b"alpha".as_slice())),
                    SourceReader::new(Cursor::new(b"bravo".as_slice())),
                ],
            )
            .expect("solid block");
        writer.finish().expect("complete archive");
        let mut parsed = ArchiveReader::open(&path, Password::empty())
            .expect("valid 7z header")
            .archive()
            .clone();
        assert!(parsed.is_solid, "fixture must use solid compression");
        parsed
            .files
            .insert(1, ArchiveEntry::new_directory(directory));
        parsed.stream_map.file_block_index.insert(1, Some(0));
        let fixed = decoder_order(parsed).expect("reorder stream map");
        assert_eq!(
            fixed
                .files
                .iter()
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>(),
            vec![a, b, directory]
        );
        assert_eq!(
            fixed.stream_map.file_block_index,
            vec![Some(0), Some(0), None]
        );
        let mut decoder = ArchiveReader::from_archive(
            fixed,
            File::open(&path).expect("archive"),
            Password::empty(),
        );
        let mut actual = HashMap::new();
        decoder
            .for_each_entries(|entry, input| {
                let mut bytes = Vec::new();
                input.read_to_end(&mut bytes)?;
                actual.insert(entry.name.clone(), bytes);
                Ok(true)
            })
            .expect("decode both solid streams");
        assert_eq!(actual[a], b"alpha");
        assert_eq!(actual[b], b"bravo");
        assert_eq!(actual[directory], b"");
    }
}
