//! What a Runner tells of a session that died under a Tentative
//! (`SessionEnded`): how its process ended and the last lines of its
//! terminal, so that whoever reads the node's cause can diagnose it without
//! reaching the Runner.

use pdo_session::application::ports::PaneExit;

/// How many lines of the terminal the cause keeps, at most.
pub const LAST_LINES: usize = 20;

/// The cause of the death of `session` on the Runner `runner`: how its
/// process ended (`None`: the session was gone before its pane could be
/// read) and the last [`LAST_LINES`] lines of `pane`, its text as captured.
pub fn session_end_reason(
    session: &str,
    runner: &str,
    exit: Option<PaneExit>,
    pane: Option<&str>,
) -> String {
    let how = match exit {
        Some(PaneExit::Code(code)) => format!("ended with exit code {code}"),
        Some(PaneExit::Signal(signal)) => format!("was killed by signal {signal}"),
        Some(PaneExit::Unknown) => "ended, its exit status unknown".to_string(),
        None => "closed before its exit status could be read".to_string(),
    };
    let mut reason = format!("the session {session} {how} on Runner {runner}");
    let lines = pane.map(last_lines).unwrap_or_default();
    if !lines.is_empty() {
        reason.push_str("; its last lines:\n");
        reason.push_str(&lines);
    }
    reason
}

/// A cause a Runner wrote naming itself `own` (« … on Runner `own` »), as
/// people read that Runner: `shown`, the name its provider gives it
/// (CORE-405). The rest of the cause, its last lines included, is untouched.
pub fn naming_the_runner(cause: &str, own: &str, shown: &str) -> String {
    if own == shown {
        return cause.to_string();
    }
    let (head, tail) = cause
        .split_once('\n')
        .map_or((cause, None), |(h, t)| (h, Some(t)));
    let head = head.replace(&format!("on Runner {own}"), &format!("on Runner {shown}"));
    match tail {
        Some(tail) => format!("{head}\n{tail}"),
        None => head,
    }
}

/// The last [`LAST_LINES`] lines of a captured pane, without its escapes, its
/// trailing blank lines nor tmux's own « Pane is dead » line.
fn last_lines(pane: &str) -> String {
    let text = strip_escapes(pane);
    let mut lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.starts_with("Pane is dead"))
        .collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    let start = lines.len().saturating_sub(LAST_LINES);
    lines[start..].join("\n")
}

/// `text` without its terminal escapes (CSI and OSC sequences, lone ESCs)
/// nor its other control characters but the line breaks and tabs.
fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    // Parameters and intermediates, up to the final byte.
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // Up to BEL or ST (ESC \).
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    // Its intermediates (a charset's `(`), then its final.
                    while chars.next_if(|c| (' '..='/').contains(c)).is_some() {}
                    chars.next();
                }
                None => {}
            },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cause_names_the_exit_code_the_runner_and_the_last_lines() {
        let pane = "\u{1b}[31mstarting\u{1b}[0m\nError: boom\n\n\
                    Pane is dead (status 3, Tue Dec  1 17:07:28 2026)\n\n\n";
        let reason =
            session_end_reason("pdo-r-n-iter-1", "r1", Some(PaneExit::Code(3)), Some(pane));
        assert_eq!(
            reason,
            "the session pdo-r-n-iter-1 ended with exit code 3 on Runner r1; its last lines:\n\
             starting\nError: boom"
        );
    }

    #[test]
    fn a_cause_names_the_runner_as_its_provider_does_and_keeps_its_last_lines() {
        let cause = session_end_reason(
            "s",
            "8f1c",
            Some(PaneExit::Signal(9)),
            Some("on Runner 8f1c\n"),
        );
        assert_eq!(
            naming_the_runner(&cause, "8f1c", "docker-1"),
            "the session s was killed by signal 9 on Runner docker-1; its last lines:\non Runner 8f1c"
        );
        assert_eq!(
            naming_the_runner(
                "harness `x` not found on Runner 8f1c: its binary",
                "8f1c",
                "docker-1"
            ),
            "harness `x` not found on Runner docker-1: its binary"
        );
        assert_eq!(naming_the_runner("anything", "r", "r"), "anything");
    }

    #[test]
    fn only_the_last_twenty_lines_are_kept() {
        let pane: String = (1..=30).map(|i| format!("line {i}\n")).collect();
        let reason = session_end_reason("s", "r", Some(PaneExit::Code(1)), Some(&pane));
        let kept: Vec<&str> = reason.lines().skip(1).collect();
        assert_eq!(kept.len(), LAST_LINES);
        assert_eq!(kept.first(), Some(&"line 11"));
        assert_eq!(kept.last(), Some(&"line 30"));
    }

    #[test]
    fn a_signal_an_unknown_status_and_a_session_gone_are_each_told() {
        assert!(
            session_end_reason("s", "r", Some(PaneExit::Signal(9)), None)
                .ends_with("was killed by signal 9 on Runner r")
        );
        assert!(
            session_end_reason("s", "r", Some(PaneExit::Unknown), Some("\n\n"))
                .ends_with("ended, its exit status unknown on Runner r")
        );
        assert_eq!(
            session_end_reason("s", "r", None, None),
            "the session s closed before its exit status could be read on Runner r"
        );
    }

    #[test]
    fn escapes_and_controls_are_stripped_line_breaks_kept() {
        assert_eq!(
            strip_escapes("\u{1b}]0;title\u{7}a\u{1b}[1;32mb\u{1b}(B\rc\n\td"),
            "abc\n\td"
        );
    }
}
