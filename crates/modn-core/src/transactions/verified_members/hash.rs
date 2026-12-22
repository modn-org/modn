use super::super::controlled_io::copy;
use super::super::staging::{decoder_order, hash_reader, hash_zip_members, stop};
use crate::archive::{ArchiveFormat, Inspection};
use crate::progress::OperationControl;
use anyhow::{anyhow, bail, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::Path;

pub(super) fn hash_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[(&str, u64)],
    control: &OperationControl,
) -> Result<Vec<String>> {
    match inspection.format {
        ArchiveFormat::Zip => hash_zip_members(archive, inspection, requests, control),
        ArchiveFormat::SevenZ => hash_sevenz_members(archive, inspection, requests, control),
        _ => bail!("archive format cannot be installed"),
    }
}

fn hash_sevenz_members(
    archive: &Path,
    inspection: &Inspection,
    requests: &[(&str, u64)],
    control: &OperationControl,
) -> Result<Vec<String>> {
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
    for (index, &(source, _)) in requests.iter().enumerate() {
        let name = original
            .get(source)
            .copied()
            .ok_or_else(|| anyhow!("source is not present in inspected 7z: {source}"))?;
        selected.insert(name, index);
    }
    let mut hashes: Vec<Option<String>> = std::iter::repeat_with(|| None)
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
    reader.for_each_entries(|entry, mut input| {
        if control.checkpoint().is_err() {
            cancelled = true;
            return Ok(false);
        }
        if entry.is_directory {
            return Ok(true);
        }
        let Some(&index) = selected.get(entry.name.as_str()) else {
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
        let request = requests[index];
        if hashes[index].is_some() || entry.size != request.1 {
            return Err(sevenz_rust2::Error::Other(
                format!("duplicate or changed archive entry: {}", entry.name).into(),
            ));
        }
        match hash_reader(&mut input, request.1, control, request.0) {
            Ok(digest) => hashes[index] = Some(digest),
            Err(error) => return stop(error, &mut cancelled),
        }
        Ok(true)
    })?;
    if cancelled {
        return Err(crate::progress::Cancelled.into());
    }
    hashes
        .into_iter()
        .enumerate()
        .map(|(index, digest)| {
            digest.ok_or_else(|| anyhow!("missing selected 7z member: {}", requests[index].0))
        })
        .collect()
}
