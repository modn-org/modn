//! One interrupt path for every command.
//!
//! A terminal Ctrl-C used to reach Git directly, because Git shared Modn's
//! foreground process group. Git now leads its own group, so Modn cancels its
//! own work instead. The handler only cancels the process-wide token; the Git
//! runner turns that into the tree stop. A command that does not consume the
//! token would otherwise ignore the interrupt, so the handler ends the process
//! after a bounded wait.

use anyhow::{Context, Result};
use modn_core::progress::{in_critical_section, interrupt_token};
use std::time::Duration;

/// How long the handler waits for the command to end after a cancellation.
const BACKSTOP: Duration = Duration::from_secs(5);
const CRITICAL_POLL: Duration = Duration::from_millis(50);

/// Register the one handler for Ctrl-C, SIGTERM/SIGHUP and a console break event.
pub(super) fn install() -> Result<()> {
    ctrlc::set_handler(|| {
        on_interrupt();
        backstop();
    })
    .context("cannot register the interrupt handler")
}

/// The handler action: cancel the process-wide token.
fn on_interrupt() {
    interrupt_token().cancel();
}

/// End the process when no operation consumed the interrupt, waiting out any
/// active commit, rollback, or recovery critical section.
fn backstop() -> ! {
    wait_for_backstop(BACKSTOP, CRITICAL_POLL, in_critical_section);
    std::process::exit(exit_code())
}

fn wait_for_backstop(backstop: Duration, poll: Duration, is_critical: impl Fn() -> bool) {
    loop {
        std::thread::sleep(backstop);
        if !is_critical() {
            return;
        }
        while is_critical() {
            std::thread::sleep(poll);
        }
    }
}

/// The conventional interrupt status: 128 plus SIGINT on Unix, 1 on Windows.
fn exit_code() -> i32 {
    if cfg!(windows) {
        1
    } else {
        130
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The token is process-wide, so it stays cancelled for the rest of the
    /// CLI unit-test process. No CLI unit test starts a Git runner that reads
    /// it.
    #[test]
    fn the_interrupt_handler_cancels_the_process_token() {
        assert!(!interrupt_token().is_cancelled());
        on_interrupt();
        assert!(interrupt_token().is_cancelled());
    }

    #[test]
    fn backstop_returns_promptly_when_no_critical_section_is_active() {
        let started = std::time::Instant::now();
        wait_for_backstop(Duration::from_millis(10), Duration::from_millis(5), || {
            false
        });
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn backstop_defers_while_critical_section_is_active() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let active = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&active);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&done);

        let handle = std::thread::spawn(move || {
            wait_for_backstop(Duration::from_millis(20), Duration::from_millis(10), || {
                flag.load(Ordering::SeqCst)
            });
            done_flag.store(true, Ordering::SeqCst);
        });

        std::thread::sleep(Duration::from_millis(80));
        assert!(
            !done.load(Ordering::SeqCst),
            "backstop must defer exit while critical section is active"
        );
        active.store(false, Ordering::SeqCst);
        handle.join().expect("backstop thread");
        assert!(done.load(Ordering::SeqCst));
    }

    #[test]
    fn backstop_defers_while_core_critical_section_guard_is_held() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;

        let guard = modn_core::progress::enter_critical_section();
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&done);
        let handle = std::thread::spawn(move || {
            wait_for_backstop(
                Duration::from_millis(20),
                Duration::from_millis(10),
                in_critical_section,
            );
            done_flag.store(true, Ordering::SeqCst);
        });

        std::thread::sleep(Duration::from_millis(80));
        assert!(
            !done.load(Ordering::SeqCst),
            "backstop must defer while CriticalSectionGuard is held"
        );
        drop(guard);
        handle.join().expect("backstop thread");
        assert!(done.load(Ordering::SeqCst));
    }
}
