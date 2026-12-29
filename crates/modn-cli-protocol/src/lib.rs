//! Shared wire types, line decoding, and the commit-point state machine for
//! hosts that supervise the `modn` CLI as a subprocess.
//!
//! The CLI writes `--progress json` events and JSON error envelopes to stderr
//! and reads one `cancel` line from stdin. This crate owns that wire format so
//! each host keeps only its own transport and event adaptation. It also owns the
//! diagnostics log file that the CLI and its hosts append to.

/// The rotated diagnostics log file of failed operations.
pub mod diagnostics_log;
pub mod envelope;
pub mod event;
pub mod line;
pub mod outcome;
pub mod phase;

pub use envelope::{ErrorEnvelope, UncoveredApproval};
pub use event::{parse_progress_line, Outcome, Phase, ProgressEvent};
pub use line::{decode_line, DecodedLine, LineSplitter, SplitLine};
pub use outcome::{committed_outcome, CommittedOutcome};
pub use phase::{ExecPhase, KillReason};

/// The line a host writes to the child's stdin to request cancellation.
pub const CANCEL_LINE: &[u8] = b"cancel\n";
