//! Whether an enumeration of the Runs counts the Runs de session: every read
//! of several Runs says it, none by omission.

/// The Runs de session, in an enumeration of the Runs.
///
/// What people read as « the Runs » leaves them out ([`Hidden`](Self::Hidden));
/// what holds the Runs themselves (their places, their queue, their folders,
/// their liveness, who reads them) counts them ([`Shown`](Self::Shown)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sessions {
    /// Without them.
    #[default]
    Hidden,
    /// With them, among the others.
    Shown,
    /// Them alone.
    Only,
}

impl Sessions {
    /// The scope a query string or a command names.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "hidden" => Some(Self::Hidden),
            "shown" => Some(Self::Shown),
            "only" => Some(Self::Only),
            _ => None,
        }
    }

    /// Whether it counts a Run, which executes a session or not.
    pub fn keeps(self, executes_a_session: bool) -> bool {
        match self {
            Self::Hidden => !executes_a_session,
            Self::Shown => true,
            Self::Only => executes_a_session,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_keeps_the_runs_the_sessions_or_both() {
        let kept = |scope: Sessions| (scope.keeps(false), scope.keeps(true));
        assert_eq!(kept(Sessions::Hidden), (true, false));
        assert_eq!(kept(Sessions::Shown), (true, true));
        assert_eq!(kept(Sessions::Only), (false, true));
        assert_eq!(Sessions::default(), Sessions::Hidden);
    }

    #[test]
    fn a_scope_is_named_in_a_word() {
        assert_eq!(Sessions::parse("hidden"), Some(Sessions::Hidden));
        assert_eq!(Sessions::parse("shown"), Some(Sessions::Shown));
        assert_eq!(Sessions::parse("only"), Some(Sessions::Only));
        assert_eq!(Sessions::parse("all"), None);
    }
}
