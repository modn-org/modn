//! Git tag listing and selection.

use super::endpoints::{github_remote_url, test_endpoints_enabled};
use super::extract::VersionRule;
use super::glob::glob_matches;
use super::version::github_tag_version;
use crate::git::{self, GitEnvironment};
use anyhow::{bail, Context, Result};
use semver::Version;
use std::collections::BTreeMap;

/// The selected tag of a Git tag check.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SelectedGitTag {
    /// The tag name without `refs/tags/`.
    pub tag: String,
    /// The commit the tag points to, after peeling an annotated tag.
    pub commit: String,
    /// The version the tag names.
    pub version: String,
}

/// List the tags of one GitHub repository as `git ls-remote` prints them.
///
/// The call uses the same hardened Git transport as a pinned Git source. A
/// test binary may point the GitHub host at a local bare repository.
///
/// # Errors
///
/// Returns an error for a malformed repository or a Git failure.
pub fn git_tag_refs(repository: &str) -> Result<String> {
    let url = github_remote_url(repository)?;
    let directory = tempfile::Builder::new()
        .prefix("modn-checkver-git-")
        .tempdir()
        .context("cannot create a temporary Git directory")?;
    let hooks = git::empty_hooks()?;
    let environment = GitEnvironment {
        directory: directory.path(),
        hooks: hooks.path(),
        allow_file: test_endpoints_enabled(),
    };
    git::run(&environment, &["ls-remote", "--tags", "--", &url])
        .with_context(|| format!("cannot list the tags of {url}"))
}

/// Select the highest version among the tags that match `tag_pattern`.
///
/// The version is the tag with one leading `v` removed, or the capture of
/// `version_regex` applied to the tag name. A version must parse as a
/// semantic version, optionally after appending `.0` once or twice, so `1.4`
/// counts as `1.4.0`. A tag without such a version is ignored. A prerelease
/// counts only when `prerelease` is true. Equal versions choose the greater
/// tag name, so the check is deterministic.
///
/// # Errors
///
/// Returns an error for malformed `ls-remote` output, an invalid commit, or
/// when no tag matches with a usable version.
pub fn select_git_tag(
    refs: &str,
    tag_pattern: &str,
    version_regex: Option<&str>,
    prerelease: bool,
) -> Result<SelectedGitTag> {
    let mut commits: BTreeMap<&str, (&str, bool)> = BTreeMap::new();
    for line in refs.lines().filter(|line| !line.trim().is_empty()) {
        let (commit, name) = line
            .split_once('\t')
            .with_context(|| format!("unexpected Git ls-remote output: {line}"))?;
        let Some(name) = name.strip_prefix("refs/tags/") else {
            continue;
        };
        if !valid_commit(commit) {
            bail!("Git returned an invalid commit for tag {name}");
        }
        match name.strip_suffix("^{}") {
            Some(tag) => {
                commits.insert(tag, (commit, true));
            }
            None => {
                commits.entry(name).or_insert((commit, false));
            }
        }
    }
    let rule = VersionRule::new(None, version_regex);
    let mut best: Option<(Version, &str, &str, String)> = None;
    for (tag, (commit, _)) in &commits {
        if !glob_matches(tag_pattern, tag) {
            continue;
        }
        let version = if rule.is_empty() {
            github_tag_version(tag)
        } else {
            match rule.apply_regex((*tag).to_owned()) {
                Ok(version) => version,
                Err(_) => continue,
            }
        };
        let Some(parsed) = lenient_version(&version) else {
            continue;
        };
        if !parsed.pre.is_empty() && !prerelease {
            continue;
        }
        let better = best
            .as_ref()
            .is_none_or(|(current, current_tag, ..)| (&parsed, *tag) > (current, *current_tag));
        if better {
            best = Some((parsed, tag, commit, version));
        }
    }
    let (_, tag, commit, version) =
        best.with_context(|| format!("no Git tag matches {tag_pattern} with a semantic version"))?;
    Ok(SelectedGitTag {
        tag: tag.to_owned(),
        commit: commit.to_owned(),
        version,
    })
}

fn lenient_version(text: &str) -> Option<Version> {
    Version::parse(text)
        .or_else(|_| Version::parse(&format!("{text}.0")))
        .or_else(|_| Version::parse(&format!("{text}.0.0")))
        .ok()
}

fn valid_commit(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::select_git_tag;

    fn refs(lines: &[(&str, char)]) -> String {
        lines
            .iter()
            .map(|(name, digit)| format!("{}\trefs/tags/{name}\n", digit.to_string().repeat(40)))
            .collect()
    }

    #[test]
    fn checkver_git_tag_selects_the_highest_matching_version() {
        let output = refs(&[
            ("v1.10.0", 'a'),
            ("v1.9.0", 'b'),
            ("v2.0.0-rc.1", 'c'),
            ("v1.4", 'd'),
            ("nightly", 'e'),
            ("other-9.0.0", 'f'),
        ]);
        let selected = select_git_tag(&output, "v*", None, false).expect("tag");
        assert_eq!(selected.tag, "v1.10.0");
        assert_eq!(selected.version, "1.10.0");
        assert_eq!(selected.commit, "a".repeat(40));
        let pre = select_git_tag(&output, "v*", None, true).expect("prerelease");
        assert_eq!(pre.version, "2.0.0-rc.1");
        let error = format!(
            "{:#}",
            select_git_tag(&output, "x*", None, false).unwrap_err()
        );
        assert!(error.contains("no Git tag matches x*"), "{error}");
    }

    #[test]
    fn checkver_git_tag_peels_annotated_tags_and_applies_the_regex() {
        let mut output = refs(&[("release-3.1", 'a'), ("release-3.2", 'b')]);
        output.push_str(&format!("{}\trefs/tags/release-3.2^{{}}\n", "c".repeat(40)));
        let selected =
            select_git_tag(&output, "release-*", Some(r"release-(.+)"), false).expect("tag");
        assert_eq!(selected.tag, "release-3.2");
        assert_eq!(selected.version, "3.2");
        assert_eq!(selected.commit, "c".repeat(40));
        assert!(select_git_tag("zzz\trefs/tags/v1\n", "v*", None, false).is_err());
    }
}
