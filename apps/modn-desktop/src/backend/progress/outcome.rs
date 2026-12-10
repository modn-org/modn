#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommittedOutcome {
    Refused,
    OutputLost,
    StreamLost,
    Readable,
}

pub(crate) fn committed_outcome(
    exit_ok: bool,
    stdout_lost: bool,
    stderr_lost: bool,
) -> CommittedOutcome {
    if !exit_ok {
        CommittedOutcome::Refused
    } else if stdout_lost {
        CommittedOutcome::OutputLost
    } else if stderr_lost {
        CommittedOutcome::StreamLost
    } else {
        CommittedOutcome::Readable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_exit_after_commit_wins_over_lost_output() {
        assert_eq!(
            committed_outcome(false, true, true),
            CommittedOutcome::Refused,
            "a commit event alone does not prove the write completed"
        );
    }

    #[test]
    fn a_stderr_failure_after_commit_is_not_plain_success() {
        assert_eq!(
            committed_outcome(true, false, true),
            CommittedOutcome::StreamLost,
            "a committed result with an unreadable progress stream needs a refresh outcome"
        );
        assert_eq!(
            committed_outcome(true, false, false),
            CommittedOutcome::Readable
        );
    }
}
