//! Bound a fallible operation by a timeout and the user's cancellation.

use anyhow::Result;
use modn_core::error::{coded, ErrorCode};
use modn_core::progress::{CancellationToken, OperationControl};
use std::future::Future;
use std::time::Duration;

/// How often a running operation checks for a cancellation.
pub(crate) const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Run `operation` until it ends, it is cancelled or `timeout` passes.
pub(crate) async fn bounded<T>(
    control: &OperationControl,
    interrupt: Option<&CancellationToken>,
    timeout: Duration,
    timed_out: impl FnOnce() -> anyhow::Error,
    operation: impl Future<Output = Result<T>>,
) -> Result<T> {
    let mut operation = std::pin::pin!(operation);
    let mut deadline = std::pin::pin!(tokio::time::sleep(timeout));
    loop {
        if stopped(control, interrupt) {
            return Err(cancelled());
        }
        tokio::select! {
            result = &mut operation => return result,
            () = &mut deadline => return Err(timed_out()),
            () = tokio::time::sleep(CANCEL_POLL) => {}
        }
    }
}

fn cancelled() -> anyhow::Error {
    coded(ErrorCode::Cancelled, "the operation was cancelled")
}

fn stopped(control: &OperationControl, interrupt: Option<&CancellationToken>) -> bool {
    control.token().is_cancelled() || interrupt.is_some_and(CancellationToken::is_cancelled)
}
