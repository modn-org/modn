use super::error::CommandError;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Gate {
    holders: usize,
    closed: bool,
}

/// Counts the commands that run now, and refuses new ones while an app update installs.
#[derive(Default)]
pub(crate) struct WorkGate {
    gate: Mutex<Gate>,
}

impl WorkGate {
    pub(crate) fn enter(self: &Arc<Self>) -> Result<WorkGuard, CommandError> {
        let mut gate = self
            .gate
            .lock()
            .map_err(|_| CommandError::backend_failed())?;
        if gate.closed {
            return Err(CommandError::new("APP_UPDATING"));
        }
        gate.holders += 1;
        drop(gate);
        Ok(WorkGuard(Arc::clone(self)))
    }

    /// Closes the gate when the caller holds its only guard.
    pub(crate) fn close(self: &Arc<Self>) -> Option<ClosedGate> {
        let mut gate = self.gate.lock().ok()?;
        if gate.closed || gate.holders > 1 {
            return None;
        }
        gate.closed = true;
        drop(gate);
        Some(ClosedGate(Arc::clone(self)))
    }
}

pub(crate) struct WorkGuard(Arc<WorkGate>);

impl Drop for WorkGuard {
    fn drop(&mut self) {
        if let Ok(mut gate) = self.0.gate.lock() {
            gate.holders -= 1;
        }
    }
}

/// Opens the gate again on drop.
pub(crate) struct ClosedGate(Arc<WorkGate>);

impl Drop for ClosedGate {
    fn drop(&mut self) {
        if let Ok(mut gate) = self.0.gate.lock() {
            gate.closed = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorkGate;
    use std::sync::Arc;

    #[test]
    fn the_gate_closes_only_for_its_single_holder() {
        let gate = Arc::new(WorkGate::default());
        let _update = gate.enter().expect("update");
        let install = gate.enter().expect("install");
        assert!(gate.close().is_none());
        drop(install);
        assert!(gate.close().is_some());
    }

    #[test]
    fn a_closed_gate_refuses_work_until_it_opens_again() {
        let gate = Arc::new(WorkGate::default());
        let _update = gate.enter().expect("update");
        let closed = gate.close().expect("closed");
        let error = gate.enter().err().expect("refused");
        assert_eq!(error.code(), "APP_UPDATING");
        assert!(gate.close().is_none());
        drop(closed);
        assert!(gate.enter().is_ok());
    }
}
