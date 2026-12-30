//! What a chunk of PTY input typed in the browser amounts to, for the Enter
//! rule of the declared wait ([`super::declared_wait`]); and the reading of its
//! escape sequences, shared with the copy mode rule ([`super::copy_mode`]).
//! Pure.

/// What a chunk of PTY input from the browser amounts to, for the Enter rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputSignal {
    /// At least one **typed** byte: printable ASCII or a UTF-8 lead/continuation
    /// byte, outside any escape sequence. Arrow keys, mouse reports and scroll
    /// (all `ESC [ …`), Backspace, Tab and bare control bytes do not count.
    pub typed: bool,
    /// At least one Enter (`\r`, or `\n` for a client that sends it) outside any
    /// escape sequence.
    pub enter: bool,
}

/// Classify one binary frame from the PTY WebSocket. What an escape sequence
/// or an Alt+key holds never counts ([`strokes`]).
pub fn classify_input(bytes: &[u8]) -> InputSignal {
    let mut signal = InputSignal::default();
    for stroke in strokes(bytes) {
        match stroke {
            Stroke::Byte(b'\r' | b'\n') => signal.enter = true,
            Stroke::Byte(0x20..=0x7e | 0x80..) => signal.typed = true,
            _ => {}
        }
    }
    signal
}

/// One element of a frame of terminal input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stroke {
    /// A byte outside any escape sequence: a character (or a part of one), or
    /// a control key.
    Byte(u8),
    /// `ESC <byte>`: a key pressed with Alt. It covers a sequence's introducer
    /// alone at the end of the frame (`ESC [`, Alt+`[`).
    Alt(u8),
    /// A whole escape sequence: an arrow, a mouse report, a paste marker, the
    /// terminal's own answer to a query…
    Sequence,
    /// An `ESC` alone: the Escape key.
    Escape,
}

/// Read a frame stroke by stroke. Escape sequences are skipped whole: `ESC [ …
/// <final 0x40..=0x7e>` (CSI, which covers arrows, mouse reports,
/// bracketed-paste markers, focus reports and the DA / cursor-position
/// replies), `ESC O <byte>` (SS3 keypad), the control strings `ESC ] …` (OSC),
/// `ESC P …` (DCS), `ESC _ …` (APC), `ESC ^ …` (PM) and `ESC X …` (SOS) up to
/// their `ESC \` or BEL terminator, plus a bare `ESC <byte>`.
///
/// The control strings matter because a terminal answers queries on its own:
/// when a client attaches, tmux asks the browser's xterm.js for its colours
/// (OSC 10/11) and its version (XTVERSION, a DCS reply), and xterm.js answers
/// through the same bridge as the keyboard. Read byte by byte, `rgb:1e1e/…`
/// would be a person typing, and opening a node's terminal would take the
/// floor (`node_typed`) with no key pressed. A string cut at the frame's end
/// swallows the rest of the frame.
pub(super) fn strokes(bytes: &[u8]) -> impl Iterator<Item = Stroke> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let first = *bytes.get(i)?;
        i += 1;
        if first != 0x1b {
            return Some(Stroke::Byte(first));
        }
        let Some(&second) = bytes.get(i) else {
            return Some(Stroke::Escape);
        };
        i += 1;
        if i == bytes.len() {
            return Some(Stroke::Alt(second));
        }
        match second {
            b'[' => {
                while let Some(&c) = bytes.get(i) {
                    i += 1;
                    if (0x40..=0x7e).contains(&c) {
                        break;
                    }
                }
            }
            b'O' => i += 1,
            b']' | b'P' | b'_' | b'^' | b'X' => i = skip_control_string(bytes, i),
            _ => return Some(Stroke::Alt(second)),
        }
        Some(Stroke::Sequence)
    })
}

/// The index just past the control string whose body starts at `start`: past
/// its BEL, or past its `ESC \` (ST). An `ESC` followed by anything else ends
/// the string there, as a terminal would; no terminator swallows the frame.
fn skip_control_string(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while let Some(&c) = bytes.get(i) {
        match c {
            0x07 => return i + 1,
            0x1b if bytes.get(i + 1) == Some(&b'\\') => return i + 2,
            0x1b => return i,
            _ => i += 1,
        }
    }
    bytes.len()
}
