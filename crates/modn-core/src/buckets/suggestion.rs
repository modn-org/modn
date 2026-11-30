//! Remembered answers to collection suggestions.
//!
//! The desktop offers a game's suggested collection once. The answer lives in
//! `collection-answers.json` in the manager profile, one entry per game.

use super::store::bounded_json;
use crate::manager_roots::ManagerRoots;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// The file name of the answer store in the manager profile.
pub const SUGGESTION_ANSWERS_FILE: &str = "collection-answers.json";
const SCHEMA_VERSION: u32 = 1;

/// How the user answered a collection suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SuggestionAnswer {
    /// The user installed the collection.
    Installed,
    /// The user declined the collection.
    Declined,
}

/// One remembered answer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct AnsweredSuggestion {
    /// The bucket of the suggested collection.
    pub bucket: String,
    /// The suggested collection ID.
    pub collection: String,
    /// The answer.
    pub answer: SuggestionAnswer,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AnswerFile {
    schema_version: u32,
    games: BTreeMap<String, AnsweredSuggestion>,
}

/// The answer store of one manager profile.
#[derive(Clone, Debug)]
pub struct SuggestionAnswers {
    path: PathBuf,
}

impl SuggestionAnswers {
    /// The answer store of `roots`.
    #[must_use]
    pub fn new(roots: &ManagerRoots) -> Self {
        Self {
            path: roots.profile().join(SUGGESTION_ANSWERS_FILE),
        }
    }

    fn read(&self) -> Result<AnswerFile> {
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(AnswerFile {
                    schema_version: SCHEMA_VERSION,
                    games: BTreeMap::new(),
                })
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let file: AnswerFile = bounded_json(&self.path).context("collection answers")?;
        if file.schema_version != SCHEMA_VERSION {
            bail!(
                "collection answers use schema_version {}; Modn reads version {SCHEMA_VERSION}",
                file.schema_version
            );
        }
        Ok(file)
    }

    /// The remembered answer for `game`, if any.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read or is malformed.
    pub fn answer(&self, game: &str) -> Result<Option<AnsweredSuggestion>> {
        Ok(self.read()?.games.remove(game))
    }

    /// Remember the answer for `game`, replacing an earlier one.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read or written.
    pub fn record(
        &self,
        game: &str,
        bucket: &str,
        collection: &str,
        answer: SuggestionAnswer,
    ) -> Result<()> {
        let mut file = self.read()?;
        file.games.insert(
            game.to_owned(),
            AnsweredSuggestion {
                bucket: bucket.to_owned(),
                collection: collection.to_owned(),
                answer,
            },
        );
        let directory = self
            .path
            .parent()
            .context("collection answers need a profile folder")?;
        fs::create_dir_all(directory)?;
        let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
        temporary.write_all(&serde_json::to_vec_pretty(&file)?)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.path)
            .map_err(|error| error.error)
            .context("write collection answers")?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "suggestion_tests.rs"]
mod tests;
