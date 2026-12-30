use crate::backend::CancelToken;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stopped {
    Cancelled,
    Stalled,
    Failed,
}

/// Runs `job` until it ends, the user cancels it, or `received` does not grow for `stall`.
pub(crate) async fn watched<T: Send + 'static>(
    job: impl Future<Output = T> + Send + 'static,
    cancel: CancelToken,
    received: Arc<AtomicU64>,
    stall: Duration,
) -> Result<T, Stopped> {
    let task = tauri::async_runtime::spawn(job);
    let running = task.inner().abort_handle();
    let watch = tauri::async_runtime::spawn_blocking(move || {
        let mut seen = received.load(Ordering::SeqCst);
        let mut moved = Instant::now();
        while !running.is_finished() {
            if cancel.is_cancelled() {
                running.abort();
                return Some(Stopped::Cancelled);
            }
            let now = received.load(Ordering::SeqCst);
            if now != seen {
                seen = now;
                moved = Instant::now();
            } else if moved.elapsed() >= stall {
                running.abort();
                return Some(Stopped::Stalled);
            }
            thread::sleep(POLL);
        }
        None
    });
    let output = task.await;
    let stopped = watch.await.ok().flatten();
    output.map_err(|_| stopped.unwrap_or(Stopped::Failed))
}

#[cfg(test)]
mod tests {
    use super::{Stopped, watched};
    use crate::backend::CancelToken;
    use std::future::pending;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    const LONG: Duration = Duration::from_secs(60);

    fn run<T: Send + 'static>(
        job: impl Future<Output = T> + Send + 'static,
        cancel: CancelToken,
        received: Arc<AtomicU64>,
        stall: Duration,
    ) -> Result<T, Stopped> {
        tauri::async_runtime::block_on(watched(job, cancel, received, stall))
    }

    #[test]
    fn a_finished_job_gives_its_output() {
        let output = run(async { 7 }, CancelToken::new(), Arc::default(), LONG);
        assert_eq!(output, Ok(7));
    }

    #[test]
    fn a_cancel_stops_a_job_that_waits() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let output = run(pending::<()>(), cancel, Arc::default(), LONG);
        assert_eq!(output, Err(Stopped::Cancelled));
    }

    #[test]
    fn a_job_that_receives_nothing_stalls() {
        let stall = Duration::from_millis(50);
        let output = run(pending::<()>(), CancelToken::new(), Arc::default(), stall);
        assert_eq!(output, Err(Stopped::Stalled));
    }

    #[test]
    fn a_slow_job_that_receives_data_does_not_stall() {
        let received = Arc::new(AtomicU64::new(0));
        let counter = Arc::clone(&received);
        let job = async move {
            tauri::async_runtime::spawn_blocking(move || {
                for _ in 0..30 {
                    std::thread::sleep(Duration::from_millis(100));
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            })
            .await
            .is_ok()
        };
        let output = run(job, CancelToken::new(), received, Duration::from_secs(1));
        assert_eq!(output, Ok(true));
    }
}
