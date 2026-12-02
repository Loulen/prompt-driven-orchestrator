//! The cause of a node whose harness binary is absent from its Runner: one
//! wording whichever Runner it is (embedded or provided), so the same
//! absence reads the same (CORE-399).

/// The cause of a node that cannot launch because the binary `binary` of the
/// harness `harness` is not on the `path` of the Runner `runner`.
pub fn harness_missing_reason(harness: &str, binary: &str, runner: &str, path: &str) -> String {
    format!("harness `{harness}` not found on Runner {runner}: its binary `{binary}` is not on the PATH {path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_harness_its_binary_the_runner_and_the_path() {
        assert_eq!(
            harness_missing_reason("opencode", "opencode", "embedded", "/usr/bin:/bin"),
            "harness `opencode` not found on Runner embedded: its binary `opencode` is not on the PATH /usr/bin:/bin"
        );
    }
}
