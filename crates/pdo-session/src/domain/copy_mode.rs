//! When a terminal's input must take its session out of tmux's **copy mode**
//! (CORE-693). The wheel puts the session there to show older lines; its keys
//! are then tmux commands, so a message typed next would be lost, or cut (the
//! Space goes a page down, and leaves the mode at the end). Text goes to the
//! program: the bridge leaves the mode before it writes such a frame. Pure.

use std::time::{Duration, Instant};

use super::input_signal::{strokes, Stroke};

/// How long a check holds while text keeps coming: a scroll from another tab
/// is seen by no frame of this connection.
const CHECK_HOLDS: Duration = Duration::from_secs(1);

/// The rule of one connection to a terminal: tells before which of its frames
/// the session must leave copy mode, without a tmux call per keystroke.
#[derive(Debug, Default)]
pub struct CopyModeExit {
    /// The last check, `None` once the pane may have been scrolled since: a
    /// new connection (scrolled in an earlier visit), or a frame that is no
    /// text (the wheel, an arrow…).
    checked_at: Option<Instant>,
}

impl CopyModeExit {
    /// Whether the session must leave copy mode before `bytes` are written to
    /// it. A `true` counts as done at `now`.
    pub fn due_before(&mut self, bytes: &[u8], now: Instant) -> bool {
        if !holds_text(bytes) {
            self.checked_at = None;
            return false;
        }
        let holds = self
            .checked_at
            .is_some_and(|at| now.saturating_duration_since(at) < CHECK_HOLDS);
        if !holds {
            self.checked_at = Some(now);
        }
        !holds
    }
}

/// Whether a frame holds input meant for the program: a character, Enter, Tab,
/// Backspace, a paste, an Alt+key or a Ctrl+key. Not the keys that scroll
/// (escape sequences, as the mouse reports), nor Escape and Ctrl+C: scrolled
/// up, their first press only goes back to the end, so that a person coming
/// back down does not interrupt the agent.
fn holds_text(bytes: &[u8]) -> bool {
    strokes(bytes).any(|stroke| match stroke {
        Stroke::Byte(byte) => byte != CTRL_C,
        Stroke::Alt(byte) => byte != ESC,
        Stroke::Sequence | Stroke::Escape => false,
    })
}

const CTRL_C: u8 = 0x03;
const ESC: u8 = 0x1b;

#[cfg(test)]
mod tests {
    use super::*;

    fn due_first(bytes: &[u8]) -> bool {
        CopyModeExit::default().due_before(bytes, Instant::now())
    }

    #[test]
    fn text_takes_the_session_out_of_copy_mode() {
        for (what, bytes) in [
            ("a letter", "a".as_bytes()),
            ("Space", b" "),
            ("an accented letter", "é".as_bytes()),
            ("Enter", b"\r"),
            ("Shift+Enter", b"\x1b\r"),
            ("Tab", b"\t"),
            ("Backspace", b"\x7f"),
            ("Ctrl+R", b"\x12"),
            ("Alt+b", b"\x1bb"),
            ("Alt+[", b"\x1b["),
            ("a paste", b"\x1b[200~two words\x1b[201~"),
        ] {
            assert!(due_first(bytes), "{what}");
        }
    }

    #[test]
    fn scrolling_escape_ctrl_c_and_the_terminals_own_answers_do_not() {
        for (what, bytes) in [
            ("the wheel", b"\x1b[<64;10;10M".as_slice()),
            ("Up", b"\x1b[A"),
            ("Up, application mode", b"\x1bOA"),
            ("Ctrl+Left", b"\x1b[1;5D"),
            ("PageUp", b"\x1b[5~"),
            ("Home", b"\x1b[H"),
            ("Escape", b"\x1b"),
            ("Escape twice in a frame", b"\x1b\x1b"),
            ("Ctrl+C", b"\x03"),
            ("a focus report", b"\x1b[I"),
            ("a colour (OSC)", b"\x1b]11;rgb:0000/0000/0000\x1b\\"),
            ("a version (DCS)", b"\x1bP>|xterm.js(6.0.0)\x1b\\"),
        ] {
            assert!(!due_first(bytes), "{what}");
        }
    }

    #[test]
    fn a_burst_of_typing_checks_once_until_a_scroll_or_a_second_goes_by() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut exit = CopyModeExit::default();
        assert!(exit.due_before(b"a", at(0)));
        assert!(!exit.due_before(b"b", at(100)));

        assert!(!exit.due_before(b"\x1b[<64;10;10M", at(200)));
        assert!(exit.due_before(b"c", at(300)), "scrolled since");

        assert!(!exit.due_before(b"d", at(1_200)));
        assert!(exit.due_before(b"e", at(1_300)), "another tab may scroll");
    }
}
