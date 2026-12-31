//! Stable, machine-readable error codes for user-visible errors.
//!
//! Every error that a front end shows carries one [`ErrorCode`]. A specific
//! code names a condition a caller can act on. When no specific code applies,
//! the front end reports the default code of the command that failed, such as
//! [`ErrorCode::InstallFailed`]. Codes are stable: a released code keeps its
//! spelling and meaning.

use crate::approval::ApprovalRefusal;
use crate::catalog_pipeline::StalePlan;
use crate::progress::Cancelled;
use crate::provider_pipeline::UnreadyNeed;
use crate::transactions::NativeInjectorNotAllowed;
use std::fmt;

mod code;

pub use code::ErrorCode;

/// An error with a stable code. Its message is the human-readable text.
#[derive(Debug)]
pub struct CodedError {
    code: ErrorCode,
    message: String,
}

impl CodedError {
    /// Creates an error with `code` and `message`.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl fmt::Display) -> Self {
        Self {
            code,
            message: message.to_string(),
        }
    }

    /// The stable code of this error.
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        self.code
    }
}

impl fmt::Display for CodedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CodedError {}

/// Creates an [`anyhow::Error`] with `code` and `message`.
#[must_use]
pub fn coded(code: ErrorCode, message: impl fmt::Display) -> anyhow::Error {
    anyhow::Error::new(CodedError::new(code, message))
}

/// Gives `error` the code `code` unless it already has a specific code.
///
/// The message stays the same, including its context chain.
#[must_use]
pub fn with_code(error: anyhow::Error, code: ErrorCode) -> anyhow::Error {
    if code_of(&error).is_some() {
        return error;
    }
    coded(code, format!("{error:#}"))
}

/// Adds a stable code to the error of a fallible result.
pub trait ResultExt<T> {
    /// Gives the error the code `code` unless it already has a specific code.
    ///
    /// # Errors
    ///
    /// Returns the original error, with `code` when it had no specific code.
    fn code(self, code: ErrorCode) -> anyhow::Result<T>;
}

impl<T> ResultExt<T> for anyhow::Result<T> {
    fn code(self, code: ErrorCode) -> anyhow::Result<T> {
        self.map_err(|error| with_code(error, code))
    }
}

/// The specific code of `error`, or `None` when the error has none.
///
/// A cancellation, also one that a [`crate::progress::DownloadReader`] wraps
/// in an I/O error, wins over every other code. Otherwise the first match in
/// this order wins: a native-injector refusal in the chain, the outermost
/// [`CodedError`], a legacy `CODE: message` prefix whose code is in
/// [`ErrorCode::ALL`], then the code of a known library error type such as a
/// SQLite or ZIP error.
#[must_use]
pub fn code_of(error: &anyhow::Error) -> Option<ErrorCode> {
    let cancelled_read = error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::get_ref)
        .is_some_and(|inner| inner.is::<Cancelled>());
    if cancelled_read || error.downcast_ref::<Cancelled>().is_some() {
        return Some(ErrorCode::Cancelled);
    }
    if error.downcast_ref::<NativeInjectorNotAllowed>().is_some() {
        return Some(ErrorCode::NativeInjectorNotAllowed);
    }
    if let Some(refusal) = error.downcast_ref::<ApprovalRefusal>() {
        return Some(refusal.code());
    }
    if let Some(need) = error.downcast_ref::<UnreadyNeed>() {
        return Some(need.code());
    }
    if error.downcast_ref::<StalePlan>().is_some() {
        return Some(ErrorCode::PlanStale);
    }
    if error
        .downcast_ref::<crate::acquisition::SourcesError>()
        .is_some()
    {
        return Some(ErrorCode::DownloadFailed);
    }
    if let Some(coded) = error.downcast_ref::<CodedError>() {
        return Some(coded.code);
    }
    if let Some(code) = error
        .chain()
        .filter_map(|cause| cause.to_string().split(':').next().map(str::to_owned))
        .find_map(|prefix| {
            ErrorCode::ALL
                .iter()
                .copied()
                .find(|code| code.as_str() == prefix)
        })
    {
        return Some(code);
    }
    if error.downcast_ref::<rusqlite::Error>().is_some() {
        return Some(ErrorCode::StateError);
    }
    if error.downcast_ref::<zip::result::ZipError>().is_some() {
        return Some(ErrorCode::ArchiveInvalid);
    }
    if error.downcast_ref::<std::io::Error>().is_some() {
        return Some(ErrorCode::IoError);
    }
    None
}

#[cfg(test)]
mod tests;
