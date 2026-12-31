use super::folders;
use crate::error::{coded, ErrorCode};
use anyhow::Result;

pub(super) fn validate(folders: &[String]) -> Result<()> {
    folders::validate("settings", folders, |message| {
        coded(
            ErrorCode::ModuleSettingsInvalid,
            format!("MODULE_SETTINGS_INVALID: {message}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use crate::game_modules::loader::read_verified_module;
    use std::fs;

    fn settings(folders: &str) -> anyhow::Result<Vec<String>> {
        let temp = tempfile::tempdir().expect("temp");
        fs::write(
            temp.path().join("module.json"),
            format!(
                r#"{{"game_id":"settings-game","version":"0.1.0","api_version":3,"entrypoint":"main.lua"{folders}}}"#
            ),
        )
        .expect("manifest");
        fs::write(temp.path().join("main.lua"), "return {}").expect("script");
        let (module, _) = read_verified_module(temp.path())?;
        Ok(module.settings().to_vec())
    }

    #[test]
    fn a_module_names_its_settings_folders() {
        assert_eq!(settings("").expect("no folders"), Vec::<String>::new());
        assert_eq!(
            settings(r#","settings":["BepInEx/config"]"#).expect("one folder"),
            ["BepInEx/config"]
        );
    }

    #[test]
    fn a_settings_folder_outside_the_game_is_refused() {
        for folder in ["../saves", "C:/saves", "", ".", "config/"] {
            let error = settings(&format!(r#","settings":["{folder}"]"#))
                .expect_err(folder)
                .to_string();
            assert!(error.starts_with("MODULE_SETTINGS_INVALID:"), "{error}");
        }
    }
}
