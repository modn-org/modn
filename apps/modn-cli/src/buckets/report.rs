//! Sequence and expiry lines that catalog sync and refresh print.
//!
//! Both the accepted number and any expiry warning come straight from the
//! verified core sync or update result rather than re-reading files on disk.

use modn_core::buckets::{CatalogWarning, CatalogWarningKind, SignedSequence};

/// What one accepted catalog reported about its signed number and expiry.
#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogReport {
    /// Accepted signed number, when the catalog is numbered.
    pub(crate) sequence: Option<u64>,
    /// Warning records for additive JSON output.
    pub(crate) warnings: Vec<CatalogWarning>,
    /// Text lines for command output.
    pub(crate) lines: Vec<String>,
}

/// Format the accepted sequence number and expiry warnings of one catalog.
pub(crate) fn from_sequence(
    name: &str,
    sequence: Option<&SignedSequence>,
    warnings: &[CatalogWarning],
) -> CatalogReport {
    let number = sequence.map(SignedSequence::sequence);
    let mut lines = Vec::new();
    if let Some(number) = number {
        lines.push(format!("sequence {number} accepted"));
    }
    for warning in warnings {
        lines.push(warning_line(name, sequence, warning));
    }
    CatalogReport {
        sequence: number,
        warnings: warnings.to_vec(),
        lines,
    }
}

fn warning_line(name: &str, sequence: Option<&SignedSequence>, warning: &CatalogWarning) -> String {
    if warning.kind == CatalogWarningKind::Expired {
        let expires = sequence
            .and_then(SignedSequence::expires)
            .unwrap_or("its signed expiry");
        return format!(
            "warning: catalog {name} expired on {expires}; its publisher asks users not to rely on it. The sync completed."
        );
    }
    format!("warning: {}", warning.message)
}
