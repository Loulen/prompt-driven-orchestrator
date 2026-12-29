//! The gestures on one session, and its probes, as they cross the link.

use serde::{Deserialize, Serialize};

/// A gesture on, or a probe of, one session: the session context's own
/// operations on tmux, run on the Runner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SessionOp {
    /// Whether it exists; answered with a bool.
    Alive,
    /// Its visible pane; answered with the text or null.
    Capture,
    Kill,
    /// Type `text` then Enter, as keystrokes.
    SendKeys {
        text: String,
    },
    /// `text` as one bracketed paste, then Enter.
    Paste {
        text: String,
    },
    /// `text` as one bracketed paste, without Enter; answered with a bool.
    PasteWithoutEnter {
        text: String,
    },
    /// Press Enter; answered with a bool.
    PressEnter,
    /// Press the key of this tmux name, one PDO presses (an answer, an
    /// interrupt); answered with a bool (`false` for any other key).
    SendKey {
        key: String,
    },
    /// Type `text` literally, without Enter; answered with a bool.
    TypeText {
        text: String,
    },
    /// Kill a Tentative's session and give its iteration's launch claims
    /// back (the daemon froze its pane first).
    ReapNode {
        run_id: String,
        node_id: String,
        iter: i64,
    },
    /// Stop a session the Runner declared (CORE-502) only if it still runs
    /// the declared Tentative: its environment's attempt is `attempt` (none
    /// when `None`). A Tentative launched since under the same name is never
    /// touched. Answered with whether it was stopped. Revision 4.
    StopDeclared {
        #[serde(default)]
        attempt: Option<u32>,
    },
}
