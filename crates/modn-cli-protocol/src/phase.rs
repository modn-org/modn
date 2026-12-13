//! The commit-point state machine for one supervised CLI execution.

use std::process::ExitStatus;
use std::time::Instant;

/// Why a host hard-killed a backend process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillReason {
    UserCancel,
    Timeout,
    FixedDeadline,
    Stream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Running,
    UserCancelling {
        kill_deadline: Option<Instant>,
    },
    TimeoutCancelling {
        kill_deadline: Instant,
        user_cancelled: bool,
    },
    Killed(KillReason),
    Committed {
        cancel_sent: bool,
    },
}

/// The lifecycle of one backend execution.
///
/// This is the single source of truth for cancellation and commit. Once an
/// execution is committed it can never return to a state that may kill or
/// report a timeout, because the files are installed and the result is
/// recoverable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExecPhase {
    state: State,
    exit_status: Option<ExitStatus>,
}

impl ExecPhase {
    /// A fresh execution that has neither committed nor exited.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: State::Running,
            exit_status: None,
        }
    }

    /// Whether the host may still kill the process: not committed, not
    /// killed, and not already exited.
    #[must_use]
    pub const fn may_kill(self) -> bool {
        self.exit_status.is_none()
            && !matches!(self.state, State::Committed { .. } | State::Killed(_))
    }

    /// Whether the execution passed its commit point.
    #[must_use]
    pub const fn is_committed(self) -> bool {
        matches!(self.state, State::Committed { .. })
    }

    /// Records the commit point. Idempotent and irreversible.
    pub fn mark_committed(&mut self) {
        let cancel_sent = match self.state {
            State::Committed { cancel_sent } => cancel_sent,
            State::UserCancelling { .. } | State::TimeoutCancelling { .. } | State::Killed(_) => {
                true
            }
            State::Running => false,
        };
        self.state = State::Committed { cancel_sent };
    }

    /// Records a user cancel request. Returns true when the cancel line must
    /// be written to the child's stdin. After the commit the line is still
    /// forwarded once, because the CLI may use it to finish cleanup, but the
    /// phase never leaves the committed state.
    pub fn request_user_cancel(&mut self) -> bool {
        match self.state {
            State::Running => {
                self.state = State::UserCancelling {
                    kill_deadline: None,
                };
                true
            }
            State::TimeoutCancelling { kill_deadline, .. } => {
                self.state = State::TimeoutCancelling {
                    kill_deadline,
                    user_cancelled: true,
                };
                false
            }
            State::Committed { cancel_sent: false } => {
                self.state = State::Committed { cancel_sent: true };
                true
            }
            State::UserCancelling { .. }
            | State::Committed { cancel_sent: true }
            | State::Killed(_) => false,
        }
    }

    /// Arms a timeout kill deadline after an inactivity cancel. Returns true
    /// when the cancel line must be written to the child's stdin.
    pub fn arm_timeout(&mut self, kill_deadline: Instant) -> bool {
        match self.state {
            State::Running => {
                self.state = State::TimeoutCancelling {
                    kill_deadline,
                    user_cancelled: false,
                };
                true
            }
            State::UserCancelling {
                kill_deadline: None,
            } => {
                self.state = State::UserCancelling {
                    kill_deadline: Some(kill_deadline),
                };
                false
            }
            State::UserCancelling {
                kill_deadline: Some(_),
            }
            | State::TimeoutCancelling { .. }
            | State::Killed(_)
            | State::Committed { .. } => false,
        }
    }

    /// Whether a timeout may still be armed.
    #[must_use]
    pub const fn can_arm_timeout(self) -> bool {
        matches!(
            self.state,
            State::Running
                | State::UserCancelling {
                    kill_deadline: None,
                }
        )
    }

    /// Whether an armed kill deadline has passed.
    #[must_use]
    pub fn deadline_due(self, now: Instant) -> bool {
        if self.exit_status.is_some() {
            return false;
        }
        match self.state {
            State::UserCancelling {
                kill_deadline: Some(deadline),
            }
            | State::TimeoutCancelling {
                kill_deadline: deadline,
                ..
            } => now >= deadline,
            State::Running
            | State::UserCancelling {
                kill_deadline: None,
            }
            | State::Killed(_)
            | State::Committed { .. } => false,
        }
    }

    /// Records a hard kill. A stream kill stays a stream kill so the caller
    /// reports an output failure. Every other kill preserves an earlier user
    /// cancellation, which is the stronger signal.
    pub fn mark_killed(&mut self, reason: KillReason) {
        if !self.may_kill() {
            return;
        }
        let user_cancelled = self.user_cancelled();
        self.state = State::Killed(if user_cancelled && reason != KillReason::Stream {
            KillReason::UserCancel
        } else {
            reason
        });
    }

    /// Whether the user cancelled this execution before its commit point.
    #[must_use]
    pub const fn user_cancelled(self) -> bool {
        match self.state {
            State::UserCancelling { .. } | State::Killed(KillReason::UserCancel) => true,
            State::TimeoutCancelling { user_cancelled, .. } => user_cancelled,
            State::Running | State::Killed(_) | State::Committed { .. } => false,
        }
    }

    /// Whether an inactivity timeout cancel is in flight.
    #[must_use]
    pub const fn is_timeout_cancelling(self) -> bool {
        matches!(self.state, State::TimeoutCancelling { .. })
    }

    /// Whether an observed exit must be reported as a timeout even though the
    /// process was never killed. A successful un-killed exit wins.
    #[must_use]
    pub const fn reports_timeout_without_kill(self, exit_ok: bool) -> bool {
        self.is_timeout_cancelling() && !exit_ok
    }

    /// The reason recorded by a hard kill, when one was issued.
    #[must_use]
    pub const fn kill_reason(self) -> Option<KillReason> {
        match self.state {
            State::Killed(reason) => Some(reason),
            State::Running
            | State::UserCancelling { .. }
            | State::TimeoutCancelling { .. }
            | State::Committed { .. } => None,
        }
    }

    /// Records the observed exit. A later commit event still counts, and the
    /// exit status stays readable afterwards.
    pub fn mark_exited(&mut self, status: ExitStatus) {
        self.exit_status = Some(status);
    }

    /// The observed exit status, when the process has exited.
    #[must_use]
    pub const fn exit_status(self) -> Option<ExitStatus> {
        self.exit_status
    }
}

impl Default for ExecPhase {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn deadline() -> Instant {
        Instant::now() + Duration::from_secs(1)
    }

    fn exit_status() -> ExitStatus {
        std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" })
            .args(if cfg!(windows) {
                ["/C", "exit 0"].as_slice()
            } else {
                &[]
            })
            .status()
            .expect("exit status")
    }

    #[test]
    fn commit_wins_over_every_cancel_and_kill() {
        let mut phase = ExecPhase::new();
        phase.mark_committed();

        assert!(!phase.may_kill());
        assert!(
            phase.request_user_cancel(),
            "a committed call still forwards the cancel line to the CLI"
        );
        assert!(
            !phase.request_user_cancel(),
            "the cancel line is forwarded only once"
        );
        assert!(!phase.arm_timeout(deadline()));
        phase.mark_killed(KillReason::Timeout);

        assert!(phase.is_committed());
        assert!(!phase.is_timeout_cancelling());
        assert!(!phase.user_cancelled());
        assert_eq!(phase.kill_reason(), None);
    }

    #[test]
    fn timeout_cancelling_can_still_commit() {
        let mut phase = ExecPhase::new();
        assert!(phase.arm_timeout(deadline()));
        assert!(phase.is_timeout_cancelling());

        phase.mark_committed();

        assert!(phase.is_committed());
        assert!(!phase.may_kill());
        assert!(!phase.is_timeout_cancelling());
    }

    #[test]
    fn an_unkilled_exit_zero_is_not_a_timeout() {
        let mut phase = ExecPhase::new();
        phase.arm_timeout(deadline());

        assert!(!phase.reports_timeout_without_kill(true));
        assert!(phase.reports_timeout_without_kill(false));
    }

    #[test]
    fn a_user_cancel_during_timeout_keeps_the_user_reason() {
        let mut phase = ExecPhase::new();
        phase.arm_timeout(deadline());
        assert!(!phase.request_user_cancel());

        phase.mark_killed(KillReason::Timeout);

        assert_eq!(phase.kill_reason(), Some(KillReason::UserCancel));
        assert!(phase.user_cancelled());
    }

    #[test]
    fn a_stream_kill_stays_an_output_failure() {
        let mut phase = ExecPhase::new();
        assert!(phase.request_user_cancel());

        phase.mark_killed(KillReason::Stream);

        assert_eq!(phase.kill_reason(), Some(KillReason::Stream));
        assert!(!phase.user_cancelled());
    }

    #[test]
    fn a_user_cancel_arms_the_inactivity_deadline_once() {
        let mut phase = ExecPhase::new();
        assert!(phase.request_user_cancel());
        assert!(!phase.request_user_cancel());
        assert!(phase.can_arm_timeout());

        let timeout = deadline();
        assert!(!phase.arm_timeout(timeout));
        assert!(!phase.can_arm_timeout());
        assert!(!phase.deadline_due(Instant::now()));
        assert!(phase.deadline_due(timeout + Duration::from_millis(1)));
    }

    #[test]
    fn a_running_phase_arms_a_timeout_and_sends_cancel() {
        let mut phase = ExecPhase::new();
        assert!(phase.arm_timeout(deadline()));

        assert!(phase.is_timeout_cancelling());
        assert!(!phase.request_user_cancel());
        assert!(phase.is_timeout_cancelling());
    }

    #[test]
    fn commit_after_cancel_does_not_resend_cancel() {
        let mut user_phase = ExecPhase::new();
        assert!(user_phase.request_user_cancel());
        user_phase.mark_committed();
        assert!(!user_phase.request_user_cancel());

        let mut timeout_phase = ExecPhase::new();
        assert!(timeout_phase.arm_timeout(deadline()));
        timeout_phase.mark_committed();
        assert!(!timeout_phase.request_user_cancel());
    }

    #[test]
    fn an_exit_disarms_kill_and_keeps_its_status() {
        let status = exit_status();
        let mut phase = ExecPhase::new();
        assert!(phase.may_kill());
        assert!(!phase.is_committed());

        assert!(phase.request_user_cancel());
        assert!(phase.may_kill());
        assert!(!phase.is_committed());

        phase.mark_committed();
        assert!(!phase.may_kill());
        assert!(phase.is_committed());

        phase.mark_exited(status);
        assert!(!phase.may_kill());
        assert!(phase.is_committed());
        assert_eq!(phase.exit_status(), Some(status));
    }

    #[test]
    fn a_late_commit_after_exit_still_counts() {
        let status = exit_status();
        let mut phase = ExecPhase::new();
        phase.mark_exited(status);

        assert!(!phase.may_kill(), "an exited process is never killed");
        assert!(!phase.is_committed());
        assert!(!phase.deadline_due(Instant::now() + Duration::from_secs(60)));

        phase.mark_committed();
        assert!(phase.is_committed());
        assert_eq!(phase.exit_status(), Some(status));
    }
}
