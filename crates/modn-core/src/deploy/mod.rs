//! Run a module-declared deploy tool and restore the pre-run output state.
//!
//! Deploy outputs are generated files: they are reported, never claimed. A
//! snapshot of every declared output is taken before the tool runs, so a
//! failure, a cancellation, a crash or `modn undo` can restore the exact
//! pre-run bytes.

mod manifest;
mod snapshot;

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod snapshot_tests;
