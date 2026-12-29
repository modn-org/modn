use super::extract::VersionRule;
use super::glob::glob_matches;
use super::version::github_tag_version;
use crate::buckets::valid_date;
use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// The selected upstream release and asset of a GitHub release check.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SelectedGithubRelease {
    /// The exact release tag, such as `v1.2.0`.
    pub tag: String,
    /// The release tag with one leading `v` removed, or the version that the
    /// rule extracts from the release object.
    pub version: String,
    /// The one asset whose name matches the pattern.
    pub asset: String,
    /// The UTC day GitHub published the release, as `YYYY-MM-DD`.
    pub released_on: Option<String>,
}

/// Select the newest eligible release and its single matching asset.
///
/// GitHub returns releases newest first. A draft never counts. A prerelease
/// counts only when `prerelease` is true. Exactly one asset must match
/// `asset_pattern`, where `*` and `?` are wildcards. A non-empty `rule`
/// extracts the version from the release object, with `tag_name` as the
/// default path.
///
/// # Errors
///
/// Returns an error for malformed JSON, no eligible release, zero or several
/// matching assets, or a rule that extracts no version.
pub fn select_github_release(
    bytes: &[u8],
    prerelease: bool,
    asset_pattern: &str,
    rule: VersionRule<'_>,
) -> Result<SelectedGithubRelease> {
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(bytes).context("invalid GitHub release list")?;
    let releases = values
        .iter()
        .map(|value| Release::deserialize(value).map(|release| (release, value)))
        .collect::<Result<Vec<_>, _>>()
        .context("invalid GitHub release list")?;
    let (release, value) = releases
        .iter()
        .find(|(release, _)| !release.draft && (prerelease || !release.prerelease))
        .context("GitHub repository has no non-draft release")?;
    let mut matches = release
        .assets
        .iter()
        .filter(|asset| glob_matches(asset_pattern, &asset.name));
    let asset = matches.next().context(format!(
        "no asset of GitHub release {} matches {asset_pattern}",
        release.tag_name
    ))?;
    if matches.next().is_some() {
        bail!(
            "several assets of GitHub release {} match {asset_pattern}; make the pattern exact",
            release.tag_name
        );
    }
    Ok(SelectedGithubRelease {
        tag: release.tag_name.clone(),
        version: if rule.is_empty() {
            github_tag_version(&release.tag_name)
        } else {
            rule.extract(value, "tag_name")
                .with_context(|| format!("GitHub release {}", release.tag_name))?
        },
        asset: asset.name.clone(),
        released_on: release
            .published_at
            .as_deref()
            .and_then(|time| time.get(..10))
            .filter(|date| valid_date(date))
            .map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::select_github_release;
    use crate::checkver::VersionRule;

    fn releases(value: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&value).expect("fixture JSON")
    }

    #[test]
    fn checkver_github_release_selects_the_newest_eligible_release() {
        let bytes = releases(serde_json::json!([
            {"tag_name": "v2.0.0", "draft": true,
             "assets": [{"name": "Mod-2.0.0.zip"}]},
            {"tag_name": "v1.2.0", "prerelease": true,
             "assets": [{"name": "Mod-1.2.0.zip"}]},
            {"tag_name": "v1.1.0", "published_at": "2026-12-01T23:59:00Z",
             "assets": [{"name": "Mod-1.1.0.zip"}]}
        ]));
        let selected = select_github_release(&bytes, false, "Mod-*.zip", VersionRule::default())
            .expect("release");
        assert_eq!(selected.released_on.as_deref(), Some("2026-12-01"));
        assert_eq!(selected.tag, "v1.1.0");
        assert_eq!(selected.version, "1.1.0");
        assert_eq!(selected.asset, "Mod-1.1.0.zip");
    }

    #[test]
    fn checkver_github_release_ignores_a_date_that_is_no_calendar_day() {
        for published_at in [
            serde_json::Value::Null,
            "".into(),
            "2026-02-30T00:00:00Z".into(),
            "yesterday at noon".into(),
            "2026-12-0\u{e9}T00:00:00Z".into(),
        ] {
            let bytes = releases(serde_json::json!([
                {"tag_name": "v1.0.0", "published_at": published_at,
                 "assets": [{"name": "Mod.zip"}]}
            ]));
            let selected = select_github_release(&bytes, false, "Mod.zip", VersionRule::default())
                .expect("release");
            assert_eq!(selected.released_on, None, "{published_at}");
        }
    }

    #[test]
    fn checkver_github_release_honours_the_prerelease_flag() {
        let bytes = releases(serde_json::json!([
            {"tag_name": "v2.0.0-beta.1", "prerelease": true,
             "assets": [{"name": "Mod-beta.zip"}]},
            {"tag_name": "v1.0.0", "assets": [{"name": "Mod-1.0.0.zip"}]}
        ]));
        assert_eq!(
            select_github_release(&bytes, false, "Mod-*.zip", VersionRule::default())
                .expect("stable")
                .version,
            "1.0.0"
        );
        assert_eq!(
            select_github_release(&bytes, true, "Mod-*.zip", VersionRule::default())
                .expect("prerelease")
                .version,
            "2.0.0-beta.1"
        );
    }

    #[test]
    fn checkver_github_release_requires_exactly_one_asset() {
        let none = releases(serde_json::json!([
            {"tag_name": "v1", "assets": [{"name": "other.zip"}]}
        ]));
        let error = format!(
            "{:#}",
            select_github_release(&none, false, "Mod-*.zip", VersionRule::default()).unwrap_err()
        );
        assert!(error.contains("no asset"), "{error}");

        let several = releases(serde_json::json!([
            {"tag_name": "v1",
             "assets": [{"name": "Mod-a.zip"}, {"name": "Mod-b.zip"}]}
        ]));
        let error = format!(
            "{:#}",
            select_github_release(&several, false, "Mod-*.zip", VersionRule::default())
                .unwrap_err()
        );
        assert!(error.contains("several assets"), "{error}");

        let exact = releases(serde_json::json!([
            {"tag_name": "v1", "assets": [{"name": "Mod-a.zip"}]}
        ]));
        assert!(select_github_release(&exact, false, "Mod-a.zip", VersionRule::default()).is_ok());
    }

    #[test]
    fn checkver_github_release_refuses_a_list_without_a_release() {
        let bytes = releases(serde_json::json!([
            {"tag_name": "v1", "draft": true, "assets": [{"name": "Mod.zip"}]}
        ]));
        let error = format!(
            "{:#}",
            select_github_release(&bytes, false, "Mod.zip", VersionRule::default()).unwrap_err()
        );
        assert!(error.contains("no non-draft release"), "{error}");
    }

    #[test]
    fn checkver_github_release_extracts_the_version_with_a_rule() {
        let bytes = releases(serde_json::json!([
            {"tag_name": "build-77", "name": "Mod 3.1.4",
             "assets": [{"name": "Mod.zip"}]}
        ]));
        let rule = VersionRule::new(Some("$.name"), Some(r"(\d+\.\d+\.\d+)"));
        let selected = select_github_release(&bytes, false, "Mod.zip", rule).expect("release");
        assert_eq!(
            (selected.tag.as_str(), selected.version.as_str()),
            ("build-77", "3.1.4")
        );
        let missing = VersionRule::new(None, Some(r"v(\d+)"));
        let error = format!(
            "{:#}",
            select_github_release(&bytes, false, "Mod.zip", missing).unwrap_err()
        );
        assert!(error.contains("GitHub release build-77"), "{error}");
    }
}
