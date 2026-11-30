//! Version extraction rules: a JSON path and a regular expression.
//!
//! A rule turns one upstream record, such as a GitHub release object, into a
//! package version. The path picks a text field; the regular expression picks
//! the version out of that text.

use anyhow::{bail, Context, Result};
use regex::{Regex, RegexBuilder};
use serde_json::Value;

const MAX_RULE_CHARS: usize = 200;
const MAX_PATH_SEGMENTS: usize = 16;
const REGEX_SIZE_LIMIT: usize = 1 << 20;

/// An optional JSON path and regular expression that extract a version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct VersionRule<'a> {
    /// A path such as `$.name` or `name`; `None` uses the default field.
    pub path: Option<&'a str>,
    /// A regular expression with at most one capture group.
    pub regex: Option<&'a str>,
}

impl<'a> VersionRule<'a> {
    /// Build a rule from optional manifest fields.
    #[must_use]
    pub fn new(path: Option<&'a str>, regex: Option<&'a str>) -> Self {
        Self { path, regex }
    }

    /// Whether the rule names neither a path nor a regular expression.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.path.is_none() && self.regex.is_none()
    }

    /// Extract a version from `record`.
    ///
    /// The text is the value at `path`, or at `default_path` when the rule
    /// has no path. The regular expression then selects its single capture
    /// group, or the whole match when it has no group.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is missing or not a string or number,
    /// the expression does not match, or the version is empty.
    pub fn extract(&self, record: &Value, default_path: &str) -> Result<String> {
        let path = self.path.unwrap_or(default_path);
        self.apply_regex(json_path_text(record, path)?)
    }

    /// Apply the regular expression to `text`, or return `text` unchanged
    /// when the rule has none.
    ///
    /// # Errors
    ///
    /// Returns an error when the expression does not match or the version is
    /// empty.
    pub fn apply_regex(&self, text: String) -> Result<String> {
        let version = match self.regex {
            Some(pattern) => regex_version(&compile(pattern)?, &text)
                .with_context(|| format!("version_regex {pattern} does not match {text:?}"))?,
            None => text,
        };
        if version.trim().is_empty() {
            bail!("the extracted version is empty");
        }
        Ok(version)
    }
}

/// Check a `version_path` value.
///
/// # Errors
///
/// Returns an error for an empty, overlong or malformed path.
pub fn validate_version_path(path: &str) -> Result<()> {
    if path.chars().count() > MAX_RULE_CHARS {
        bail!("must be at most 200 characters");
    }
    segments(path).map(|_| ())
}

/// Check a `version_regex` value.
///
/// # Errors
///
/// Returns an error for an empty or overlong expression, an expression that
/// does not compile, or one with more than one capture group.
pub fn validate_version_regex(pattern: &str) -> Result<()> {
    compile(pattern).map(|_| ())
}

fn compile(pattern: &str) -> Result<Regex> {
    let length = pattern.chars().count();
    if !(1..=MAX_RULE_CHARS).contains(&length) {
        bail!("must be 1 to 200 characters");
    }
    let regex = RegexBuilder::new(pattern)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
        .context("is not a valid regular expression")?;
    if regex.captures_len() > 2 {
        bail!("must have at most one capture group");
    }
    Ok(regex)
}

fn regex_version(regex: &Regex, text: &str) -> Option<String> {
    let captures = regex.captures(text)?;
    let found = captures.get(1).or_else(|| captures.get(0))?;
    Some(found.as_str().to_owned())
}

enum Segment<'a> {
    Key(&'a str),
    Index(usize),
}

/// Parse `$.a.b[0]`, `a.b[0]` or `$`; keys hold ASCII letters, digits, `_`
/// and `-`.
fn segments(path: &str) -> Result<Vec<Segment<'_>>> {
    let malformed = || {
        anyhow::anyhow!(
            "must be a JSON path such as $.name or assets[0].name: keys of ASCII letters, digits, `_` or `-`, and array indexes in brackets"
        )
    };
    let rest = path
        .strip_prefix('$')
        .map_or(path, |rest| rest.strip_prefix('.').unwrap_or(rest));
    if path.is_empty() || (rest.is_empty() && path != "$") {
        return Err(malformed());
    }
    let mut parsed = Vec::new();
    for part in rest.split('.').filter(|_| !rest.is_empty()) {
        let (key, mut indexes) = part.split_at(part.find('[').unwrap_or(part.len()));
        let key_ok = key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
        if key.is_empty() || !key_ok {
            return Err(malformed());
        }
        parsed.push(Segment::Key(key));
        while !indexes.is_empty() {
            let (index, tail) = indexes
                .strip_prefix('[')
                .and_then(|inner| inner.split_once(']'))
                .ok_or_else(malformed)?;
            if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(malformed());
            }
            parsed.push(Segment::Index(index.parse().map_err(|_| malformed())?));
            indexes = tail;
        }
    }
    if parsed.len() > MAX_PATH_SEGMENTS {
        bail!("must have at most 16 segments");
    }
    Ok(parsed)
}

fn json_path_text(record: &Value, path: &str) -> Result<String> {
    let mut value = record;
    for segment in segments(path).with_context(|| format!("version_path {path}"))? {
        let next = match segment {
            Segment::Key(key) => value.get(key),
            Segment::Index(index) => value.get(index),
        };
        value = next.with_context(|| format!("version_path {path} is missing"))?;
    }
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        _ => bail!("version_path {path} is not a string or number"),
    }
}

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
