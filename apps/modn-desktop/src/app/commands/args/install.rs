use super::{selected, with_executables, with_native_injector, with_path};
use crate::app::error::CommandError;
use crate::backend::Game;
use std::ffi::OsString;
use std::path::Path;

#[derive(Clone, Copy)]
enum InstallMode<'a> {
    DryRun { download: bool },
    Commit { review_identity: Option<&'a str> },
}

fn install_command(
    game: &Game,
    target: OsString,
    fomod: Option<&Path>,
    mode: InstallMode<'_>,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(target);
    if let InstallMode::DryRun { download: true } = mode {
        args.push("--dry-run".into());
        args.push("--download".into());
    }
    if let Some(file) = fomod {
        let mut flag = OsString::from("--fomod=");
        flag.push(file.as_os_str());
        args.push(flag);
    }
    match mode {
        InstallMode::DryRun { download: false } => args.push("--dry-run".into()),
        InstallMode::DryRun { download: true } => {}
        InstallMode::Commit { review_identity } => {
            args.push("--yes".into());
            if let Some(identity) = review_identity {
                args.push("--review".into());
                args.push(identity.into());
            }
        }
    }
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(crate) fn install_archive_dry_run(
    game: &Game,
    archive: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        archive.as_os_str().to_os_string(),
        None,
        InstallMode::DryRun { download: false },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn install_archive_commit(
    game: &Game,
    archive: &Path,
    allow_native_injector: bool,
    executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        archive.as_os_str().to_os_string(),
        None,
        InstallMode::Commit {
            review_identity: Some(review_identity),
        },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn install_mod_commit(
    game: &Game,
    mod_id: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        mod_id.into(),
        None,
        InstallMode::Commit {
            review_identity: None,
        },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn nxm_direct_dry_run(
    game: &Game,
    link: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        link.into(),
        None,
        InstallMode::DryRun { download: true },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn nxm_direct_commit(
    game: &Game,
    link: &str,
    allow_native_injector: bool,
    executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        link.into(),
        None,
        InstallMode::Commit {
            review_identity: Some(review_identity),
        },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn fomod_show(archive: &Path) -> Vec<OsString> {
    vec![
        "fomod".into(),
        "show".into(),
        archive.as_os_str().to_os_string(),
        "--if-present".into(),
    ]
}

pub(crate) fn fomod_archive_dry_run(
    game: &Game,
    archive: &Path,
    selections: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        archive.as_os_str().to_os_string(),
        Some(selections),
        InstallMode::DryRun { download: false },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn fomod_archive_commit(
    game: &Game,
    archive: &Path,
    selections: &Path,
    allow_native_injector: bool,
    executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        archive.as_os_str().to_os_string(),
        Some(selections),
        InstallMode::Commit {
            review_identity: Some(review_identity),
        },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn fomod_nxm_direct_dry_run(
    game: &Game,
    link: &str,
    selections: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        link.into(),
        Some(selections),
        InstallMode::DryRun { download: true },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn fomod_nxm_direct_commit(
    game: &Game,
    link: &str,
    selections: &Path,
    allow_native_injector: bool,
    executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    install_command(
        game,
        link.into(),
        Some(selections),
        InstallMode::Commit {
            review_identity: Some(review_identity),
        },
        allow_native_injector,
        executables,
    )
}

pub(crate) fn cache_show(mod_id: u64) -> Vec<OsString> {
    vec!["cache".into(), "show".into(), mod_id.to_string().into()]
}

pub(crate) fn plan_install(game: &Game, mod_id: &str) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(mod_id.into());
    args.push("--dry-run".into());
    with_path(args, &game.path)
}
