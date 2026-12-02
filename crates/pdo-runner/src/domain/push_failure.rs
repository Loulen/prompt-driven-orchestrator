//! The cause of a delivery whose push failed on a provided Runner: the node's
//! work is committed there, but its remote refused (or could not be reached
//! for) the Run's branch (CORE-405). One wording, which the web UI reads to
//! title the failure as a push, not as an unreachable daemon.

/// What a delivery's cause says when its push failed, before git's own cause.
/// The web UI matches it verbatim (`frontend/src/run/model/nodeStatus.ts`,
/// `PUSH_FAILED_CAUSE`): change both together.
pub const PUSH_FAILED: &str = "push of the Run's branch to its remote failed";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wording_the_web_ui_matches_stays_put() {
        assert_eq!(PUSH_FAILED, "push of the Run's branch to its remote failed");
    }
}
