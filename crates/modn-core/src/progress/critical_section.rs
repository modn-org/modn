use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
pub(super) struct CriticalSectionCounter(AtomicUsize);

impl CriticalSectionCounter {
    pub(super) const fn new() -> Self {
        Self(AtomicUsize::new(0))
    }

    pub(super) fn is_active(&self) -> bool {
        self.0.load(Ordering::SeqCst) > 0
    }

    pub(super) fn enter(&self) -> CounterGuard<'_> {
        self.0.fetch_add(1, Ordering::SeqCst);
        CounterGuard(self)
    }
}

#[derive(Debug)]
pub(super) struct CounterGuard<'counter>(&'counter CriticalSectionCounter);

impl Drop for CounterGuard<'_> {
    fn drop(&mut self) {
        let previous = (self.0).0.fetch_sub(1, Ordering::SeqCst);
        debug_assert!(previous > 0, "critical section underflow");
    }
}

static CRITICAL_SECTIONS: CriticalSectionCounter = CriticalSectionCounter::new();

/// RAII guard keeping an irreversible commit, rollback, or recovery critical section active.
#[derive(Debug)]
#[must_use = "the critical section ends immediately if the guard is dropped"]
pub struct CriticalSectionGuard {
    _guard: CounterGuard<'static>,
}

/// Marks a commit, rollback, or recovery critical section active until the returned guard drops.
pub fn enter_critical_section() -> CriticalSectionGuard {
    CriticalSectionGuard {
        _guard: CRITICAL_SECTIONS.enter(),
    }
}

/// Whether any thread currently holds a [`CriticalSectionGuard`].
#[must_use]
pub fn in_critical_section() -> bool {
    CRITICAL_SECTIONS.is_active()
}
