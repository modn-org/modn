//! The game-relative `.exe` path rules shared by launch and deploy declarations.

use crate::error::{coded, ErrorCode};
use anyhow::Result;

pub(super) const MAX_EXECUTABLE_BYTES: usize = 1024;

/// Validate a game-relative `.exe` path, reporting `code` and naming `key`.
pub(super) fn validate_executable(executable: &str, key: &str, code: ErrorCode) -> Result<()> {
    if executable.len() > MAX_EXECUTABLE_BYTES {
        return Err(invalid(
            code,
            format!("{key} is longer than {MAX_EXECUTABLE_BYTES} bytes"),
        ));
    }
    let normalized = crate::archive::validated_name(executable)
        .map_err(|error| invalid(code, format!("{key} is unsafe: {error:#}")))?;
    if normalized != executable {
        return Err(invalid(
            code,
            format!("{key} must be a normalized game-relative path"),
        ));
    }
    if !executable.to_ascii_lowercase().ends_with(".exe") || executable.len() <= ".exe".len() {
        return Err(invalid(code, format!("{key} must name an .exe file")));
    }
    Ok(())
}

fn invalid(code: ErrorCode, message: impl std::fmt::Display) -> anyhow::Error {
    coded(code, format!("{}: {message}", code.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(executable: &str) -> Result<()> {
        validate_executable(
            executable,
            "test.executable",
            ErrorCode::DeployModuleInvalid,
        )
    }

    #[test]
    fn accepts_relative_executables_that_keep_their_spelling() {
        for executable in ["Game.exe", "bin/x64/Cyberpunk2077.EXE", "a.exe"] {
            check(executable).expect(executable);
        }
    }

    #[test]
    fn refuses_traversal_absolute_and_non_executable_paths() {
        for executable in [
            "C:/game/Game.exe",
            "/game/Game.exe",
            "..\\Game.exe",
            "bin/../Game.exe",
            "bin\\Game.exe",
            "Game.dll",
            "bin/Game",
            "Game.exe.txt",
            ".exe",
        ] {
            let error = check(executable).expect_err(executable);
            assert_eq!(
                crate::error::code_of(&error),
                Some(ErrorCode::DeployModuleInvalid)
            );
            assert!(
                format!("{error:#}").starts_with("DEPLOY_MODULE_INVALID: test.executable"),
                "{executable}: {error:#}"
            );
        }
    }
}
