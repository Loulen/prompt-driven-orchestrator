//! The command line of `pdo runner` as an extension reads it
//! ([`RunnerModeArgs`]), and what the core declares there.

/// The argument through which the core declares the inherited sessions it
/// stopped ([`RunnerModeArgs::inherited_sessions_stopped`]).
const INHERITED_SESSIONS_STOPPED: &str = "inherited-sessions-stopped";

/// The command line of `pdo runner`, after `runner`: what the extension reads
/// to open its outbound link (an address, a token, a file descriptor…). The
/// core reads `--root <dir>` (where the Runner clones its workspaces) and
/// `--name <name>` (how it names itself) from it too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunnerModeArgs {
    pub args: Vec<String>,
}

impl RunnerModeArgs {
    pub fn new(args: Vec<String>) -> Self {
        Self { args }
    }

    /// How many sessions a previous `pdo runner` process left on this one's
    /// root, which this one stopped before it opened its link (ADR-0133):
    /// what an extension declares at its link's opening, so its provider can
    /// prove the loss of the previous process. Set by the core, zero
    /// included; `None` when one could not be stopped, or from a core that
    /// stops none (no proof).
    pub fn inherited_sessions_stopped(&self) -> Option<u32> {
        self.value(INHERITED_SESSIONS_STOPPED)?.parse().ok()
    }

    /// These arguments, declaring `stopped` sessions inherited and stopped
    /// ([`Self::inherited_sessions_stopped`]) in place of any declaration
    /// already there; `None` declares nothing (one could not be stopped).
    pub fn declaring_inherited_sessions(mut self, stopped: Option<u32>) -> Self {
        let flag = format!("--{INHERITED_SESSIONS_STOPPED}");
        let prefix = format!("{flag}=");
        let mut kept = Vec::with_capacity(self.args.len() + 1);
        let mut it = self.args.into_iter();
        while let Some(arg) = it.next() {
            if arg == flag {
                it.next();
            } else if !arg.starts_with(&prefix) {
                kept.push(arg);
            }
        }
        if let Some(stopped) = stopped {
            kept.push(format!("{prefix}{stopped}"));
        }
        self.args = kept;
        self
    }

    /// The value after `--<name>` (or in `--<name>=<value>`), if any.
    pub fn value(&self, name: &str) -> Option<&str> {
        let flag = format!("--{name}");
        let prefix = format!("--{name}=");
        let mut it = self.args.iter();
        while let Some(arg) = it.next() {
            if arg == &flag {
                return it.next().map(String::as_str);
            }
            if let Some(v) = arg.strip_prefix(&prefix) {
                return Some(v);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_args_read_both_spellings() {
        let args = RunnerModeArgs::new(vec![
            "--root".into(),
            "/r".into(),
            "--name=r1".into(),
            "--stdio".into(),
        ]);
        assert_eq!(args.value("root"), Some("/r"));
        assert_eq!(args.value("name"), Some("r1"));
        assert_eq!(args.value("absent"), None);
    }

    #[test]
    fn the_core_declares_the_inherited_sessions_it_stopped_once() {
        let args = RunnerModeArgs::new(vec!["--root".into(), "/r".into()]);
        assert_eq!(args.inherited_sessions_stopped(), None);
        let args = args.declaring_inherited_sessions(Some(0));
        assert_eq!(args.inherited_sessions_stopped(), Some(0));
        // Whoever started `pdo runner` cannot forge it: the core's own wins.
        let forged = RunnerModeArgs::new(vec![
            "--inherited-sessions-stopped".into(),
            "9".into(),
            "--inherited-sessions-stopped=8".into(),
            "--root".into(),
            "/r".into(),
        ])
        .declaring_inherited_sessions(Some(2));
        assert_eq!(forged.inherited_sessions_stopped(), Some(2));
        assert_eq!(forged.value("root"), Some("/r"));
        assert_eq!(forged.args.len(), 3);
        // Nothing stopped for sure: a forged declaration is not kept either.
        let none = forged.declaring_inherited_sessions(None);
        assert_eq!(none.inherited_sessions_stopped(), None);
        assert_eq!(none.args.len(), 2);
    }
}
