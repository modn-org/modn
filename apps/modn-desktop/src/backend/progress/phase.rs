use std::time::Instant;

/// Why a hard kill was issued for a backend process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KillReason {
    UserCancel,
    Timeout,
    FixedDeadline,
    Stream,
}

/// The lifecycle of one backend execution.
///
/// The phase is the single source of truth for cancellation and commit. Once
/// an execution is committed it can never return to a phase that may kill or
/// report a timeout, because the files are installed and the result is
/// recoverable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExecPhase {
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

impl ExecPhase {
    pub(super) const fn new() -> Self {
        Self::Running
    }

    #[must_use]
    pub(super) const fn may_kill(self) -> bool {
        !matches!(self, Self::Committed { .. } | Self::Killed(_))
    }

    #[must_use]
    pub(super) const fn is_committed(self) -> bool {
        matches!(self, Self::Committed { .. })
    }

    pub(super) fn mark_committed(&mut self) {
        let cancel_sent = match *self {
            Self::Committed { cancel_sent } => cancel_sent,
            Self::UserCancelling { .. } | Self::TimeoutCancelling { .. } | Self::Killed(_) => true,
            Self::Running => false,
        };
        *self = Self::Committed { cancel_sent };
    }

    /// Record a user cancel request. Returns true when the cancel line must be
    /// written to the child's stdin. After the commit the line is still
    /// forwarded once, because the CLI may use it to finish cleanup, but the
    /// phase never leaves `Committed`.
    pub(super) fn request_user_cancel(&mut self) -> bool {
        match *self {
            Self::Running => {
                *self = Self::UserCancelling {
                    kill_deadline: None,
                };
                true
            }
            Self::TimeoutCancelling { kill_deadline, .. } => {
                *self = Self::TimeoutCancelling {
                    kill_deadline,
                    user_cancelled: true,
                };
                false
            }
            Self::Committed { cancel_sent: false } => {
                *self = Self::Committed { cancel_sent: true };
                true
            }
            Self::UserCancelling { .. }
            | Self::Committed { cancel_sent: true }
            | Self::Killed(_) => false,
        }
    }

    /// Arm a timeout kill deadline after an inactivity cancel. Returns true
    /// when the cancel line must be written to the child's stdin.
    pub(super) fn arm_timeout(&mut self, kill_deadline: Instant) -> bool {
        match *self {
            Self::Running => {
                *self = Self::TimeoutCancelling {
                    kill_deadline,
                    user_cancelled: false,
                };
                true
            }
            Self::UserCancelling {
                kill_deadline: None,
            } => {
                *self = Self::UserCancelling {
                    kill_deadline: Some(kill_deadline),
                };
                false
            }
            Self::UserCancelling {
                kill_deadline: Some(_),
            }
            | Self::TimeoutCancelling { .. }
            | Self::Killed(_)
            | Self::Committed { .. } => false,
        }
    }

    #[must_use]
    pub(super) const fn can_arm_timeout(self) -> bool {
        matches!(
            self,
            Self::Running
                | Self::UserCancelling {
                    kill_deadline: None,
                }
        )
    }

    #[must_use]
    pub(super) fn deadline_due(self, now: Instant) -> bool {
        match self {
            Self::UserCancelling {
                kill_deadline: Some(deadline),
            }
            | Self::TimeoutCancelling {
                kill_deadline: deadline,
                ..
            } => now >= deadline,
            Self::Running
            | Self::UserCancelling {
                kill_deadline: None,
            }
            | Self::Killed(_)
            | Self::Committed { .. } => false,
        }
    }

    /// Record a hard kill. A stream kill stays a stream kill so the caller
    /// reports an output failure. Every other kill preserves an earlier user
    /// cancellation, which is the stronger signal.
    pub(super) fn mark_killed(&mut self, reason: KillReason) {
        if !self.may_kill() {
            return;
        }
        let user_cancelled = self.user_cancelled();
        *self = Self::Killed(if user_cancelled && reason != KillReason::Stream {
            KillReason::UserCancel
        } else {
            reason
        });
    }

    #[must_use]
    pub(super) const fn user_cancelled(self) -> bool {
        match self {
            Self::UserCancelling { .. } | Self::Killed(KillReason::UserCancel) => true,
            Self::TimeoutCancelling { user_cancelled, .. } => user_cancelled,
            Self::Running | Self::Killed(_) | Self::Committed { .. } => false,
        }
    }

    #[must_use]
    pub(super) const fn is_timeout_cancelling(self) -> bool {
        matches!(self, Self::TimeoutCancelling { .. })
    }

    /// Whether an observed exit must be reported as a timeout even though the
    /// process was never killed. A successful un-killed exit wins.
    #[must_use]
    pub(super) const fn reports_timeout_without_kill(self, exit_ok: bool) -> bool {
        self.is_timeout_cancelling() && !exit_ok
    }

    #[must_use]
    pub(super) const fn kill_reason(self) -> Option<KillReason> {
        match self {
            Self::Killed(reason) => Some(reason),
            Self::Running
            | Self::UserCancelling { .. }
            | Self::TimeoutCancelling { .. }
            | Self::Committed { .. } => None,
        }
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
}
