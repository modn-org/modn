use super::{directory_files, read_bounded, valid_store_id, StoreInstallation, Storefront};
use std::path::{Component, Path, PathBuf};

pub(super) fn installations(root: &Path) -> Vec<StoreInstallation> {
    let mut installations = Vec::new();
    for library in libraries(root) {
        for manifest in directory_files(&library.join("steamapps")) {
            let Some((app_id, folder)) = installed_app(&manifest) else {
                continue;
            };
            installations.push(StoreInstallation {
                store: Storefront::Steam,
                store_id: app_id,
                path: library.join("steamapps").join("common").join(folder),
            });
        }
    }
    installations
}

pub(super) fn app_ids(steamapps: &Path, folder: &str) -> Vec<String> {
    directory_files(steamapps)
        .iter()
        .filter_map(|manifest| installed_app(manifest))
        .filter(|(_, installed)| installed == folder)
        .map(|(app_id, _)| app_id)
        .collect()
}

fn installed_app(manifest: &Path) -> Option<(String, String)> {
    let app_id = manifest_app_id(manifest)?;
    let text = read_bounded(manifest)?;
    let folder = value(&text, "installdir")?;
    (value(&text, "appid")? == app_id && single_folder(&folder)).then_some((app_id, folder))
}

fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![root.to_path_buf()];
    if let Some(text) = read_bounded(&root.join("steamapps").join("libraryfolders.vdf")) {
        for (key, path) in pairs(&text) {
            let path = PathBuf::from(path);
            if key.eq_ignore_ascii_case("path") && path.is_absolute() && !libraries.contains(&path)
            {
                libraries.push(path);
            }
        }
    }
    libraries
}

fn manifest_app_id(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let app_id = name.strip_prefix("appmanifest_")?.strip_suffix(".acf")?;
    valid_store_id(Storefront::Steam, app_id).then(|| app_id.to_owned())
}

fn single_folder(name: &str) -> bool {
    let mut components = Path::new(name).components();
    name.len() <= 255
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
}

fn value(text: &str, key: &str) -> Option<String> {
    pairs(text)
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}

fn pairs(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
    text.lines()
        .filter_map(|line| match quoted(line).as_slice() {
            [key, value] => Some((key.clone(), value.clone())),
            _ => None,
        })
}

fn quoted(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut characters = line.chars();
    while let Some(character) = characters.next() {
        if character != '"' {
            continue;
        }
        let mut token = String::new();
        let mut closed = false;
        while let Some(character) = characters.next() {
            match character {
                '"' => {
                    closed = true;
                    break;
                }
                '\\' => token.extend(characters.next()),
                other => token.push(other),
            }
        }
        if !closed {
            return Vec::new();
        }
        tokens.push(token);
    }
    tokens
}
