use modn_core::buckets::{CatalogWarning, CatalogWarningKind, SignedSequence};

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogReport {
    pub(crate) sequence: Option<u64>,
    pub(crate) warnings: Vec<CatalogWarning>,
    pub(crate) lines: Vec<String>,
}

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
