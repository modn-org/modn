use crate::cancellation::{cancelled, stopped, CANCEL_POLL};
use anyhow::{Error, Result};
use modn_core::progress::{CancellationToken, OperationControl};
use std::collections::VecDeque;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(super) const PARALLEL_DOWNLOADS: usize = 4;
pub(super) const BATCH_TIME: Duration = Duration::from_secs(30);

pub(super) struct Batch<'a> {
    pub(super) limit: Duration,
    pub(super) control: &'a OperationControl,
    pub(super) interrupt: Option<&'a CancellationToken>,
}

impl Batch<'_> {
    pub(super) fn run<I, O>(
        &self,
        wanted: Vec<Option<I>>,
        work: impl Fn(&I) -> Result<O> + Send + Sync + 'static,
        unfinished: impl Fn(&I) -> Error,
    ) -> Result<Vec<Option<Result<O>>>>
    where
        I: Send + 'static,
        O: Send + 'static,
    {
        let mut results: Vec<Option<Result<O>>> = wanted
            .iter()
            .map(|item| item.as_ref().map(|item| Err(unfinished(item))))
            .collect();
        let queue: VecDeque<(usize, I)> = wanted
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| Some((index, item?)))
            .collect();
        let mut left = queue.len();
        let workers = left.min(PARALLEL_DOWNLOADS);
        let queue = Arc::new(Mutex::new(queue));
        let work = Arc::new(work);
        let (sender, receiver) = mpsc::channel();
        for _ in 0..workers {
            let (queue, work, sender) = (Arc::clone(&queue), Arc::clone(&work), sender.clone());
            std::thread::spawn(move || {
                while let Some((index, item)) = next(&queue) {
                    if sender.send((index, work(&item))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        let deadline = Instant::now() + self.limit;
        while left > 0 {
            if stopped(self.control, self.interrupt) {
                return Err(cancelled());
            }
            let wait = deadline.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                break;
            }
            match receiver.recv_timeout(wait.min(CANCEL_POLL)) {
                Ok((index, result)) => {
                    results[index] = Some(result);
                    left -= 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(results)
    }
}

fn next<I>(queue: &Mutex<VecDeque<(usize, I)>>) -> Option<(usize, I)> {
    queue.lock().ok()?.pop_front()
}
