use anyhow::Result;

const MAX_FOLDERS: usize = 16;
const MAX_FOLDER_BYTES: usize = 256;

/// Check the game folders that a module lists in `field`.
pub(super) fn validate(
    field: &str,
    folders: &[String],
    invalid: impl Fn(String) -> anyhow::Error,
) -> Result<()> {
    if folders.len() > MAX_FOLDERS {
        return Err(invalid(format!(
            "{field} has {} entries; at most {MAX_FOLDERS} are allowed",
            folders.len()
        )));
    }
    let mut keys: Vec<String> = Vec::with_capacity(folders.len());
    for (index, folder) in folders.iter().enumerate() {
        if folder.is_empty() {
            return Err(invalid(format!("{field}[{index}] must not be empty")));
        }
        if folder == "." {
            return Err(invalid(format!(
                "{field}[{index}] must name a directory below the game root"
            )));
        }
        if folder.len() > MAX_FOLDER_BYTES {
            return Err(invalid(format!(
                "{field}[{index}] is longer than {MAX_FOLDER_BYTES} bytes"
            )));
        }
        let normalized = crate::archive::validated_name(folder)
            .map_err(|error| invalid(format!("{field}[{index}] is unsafe: {error:#}")))?;
        if normalized != *folder {
            return Err(invalid(format!(
                "{field}[{index}] must be a normalized game-relative path"
            )));
        }
        let key = crate::transactions::ownership_key(folder);
        for (previous_index, previous) in keys.iter().enumerate() {
            if key == *previous {
                return Err(invalid(format!(
                    "{field}[{index}] duplicates {field}[{previous_index}]"
                )));
            }
            if key.starts_with(&format!("{previous}/")) || previous.starts_with(&format!("{key}/"))
            {
                return Err(invalid(format!(
                    "{field}[{index}] and {field}[{previous_index}] must not be nested"
                )));
            }
        }
        keys.push(key);
    }
    Ok(())
}
