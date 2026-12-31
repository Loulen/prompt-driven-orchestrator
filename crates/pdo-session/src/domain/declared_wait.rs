//! The **declared wait** (#588 / ADR-0069 §1): a node is `awaiting_user` when its
//! agent says so — never inferred from a spawn or from a silence.
//!
//! Six doors into the wait, one out by keystroke:
//! - `pdo wait-user [--message "<question>"] [--option "<choice>"]… [--multi]`
//!   → cause `declared`; accepted on **any** node holding a live session,
//!   interactive or not (a node stuck on a question becomes visible, #290);
//!   refused by name on a `script` node or without a live session; idempotent
//!   (a repeat with the same message and options is a `noop`, a new one
//!   refreshes the banner). The options it proposes (CORE-367,
//!   [`super::proposed_answers`]) go with the wait.
//! - a refused `pdo complete` on an unreleased interactive node → the daemon
//!   declares the wait for the agent, cause `completion_not_released`.
//! - the turn end of an **interactive** node, signalled by its harness (the
//!   `Stop` hook under `claude`) → cause `turn_ended` (CORE-364, ADR draft « la
//!   fin de tour d'un nœud interactif déclare l'attente », amends ADR-0069);
//!   never over a wait already declared, never on a non-interactive node.
//! - the orchestrator binding marker (ADR-0064) keeps its own `children_pending`.
//! - the watch of the harness dialogs (CORE-400) → cause `harness_dialog`: the
//!   harness blocks on a dialog, at start or while its agent works; the dialog
//!   leaving the screen lifts it too.
//! - `pdo secret request <NAME>` → cause `secret_requested`
//!   ([`super::secret_request`]).
//! - **Out**: an Enter key that crossed the UI's PTY bridge after at least one
//!   typed byte since the declaration ([`classify_input`]) appends `NodeResumed`;
//!   the completion release (ADR-0068) keeps its own event. Arrow keys, scroll,
//!   mouse reports and the runtime's own paste never lift a wait — the first two
//!   are escape sequences, the last never crosses the bridge.
//!
//! Pure: the facts come from the Run's projection, the decision is taken here.

use super::proposed_answers::{ProposedAnswers, MULTI_WITHOUT_OPTIONS_MESSAGE};
use super::secret_request::{awaits_secret, CAUSE_SECRET_REQUESTED};

/// The agent declared the wait (`pdo wait-user`).
pub const CAUSE_DECLARED: &str = "declared";

/// The daemon declared it on a refused unreleased completion (ADR-0068).
pub const CAUSE_COMPLETION_NOT_RELEASED: &str = "completion_not_released";

/// The daemon declared it on its harness's blocking dialog (CORE-400): the
/// answer typed in the terminal lifts it, as the dialog leaving the screen does.
pub const CAUSE_HARNESS_DIALOG: &str = "harness_dialog";
/// The harness signalled the turn end of an interactive node (CORE-364).
pub const CAUSE_TURN_ENDED: &str = "turn_ended";

/// `--message` is capped so the banner never grows past one line (design
/// decision, 2026-09-12). Both the CLI and the daemon truncate — the daemon
/// defensively, for a client that is not `pdo`.
pub const MESSAGE_MAX_CHARS: usize = 100;

/// Truncate a wait message to [`MESSAGE_MAX_CHARS`] characters, with an ellipsis.
/// Whitespace is collapsed to one line first: the banner has one line to give.
pub fn truncate_message(raw: &str) -> String {
    let one_line: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= MESSAGE_MAX_CHARS {
        return one_line;
    }
    let mut out: String = one_line.chars().take(MESSAGE_MAX_CHARS - 1).collect();
    out.push('…');
    out
}

/// The daemon's sentence when a refused `pdo complete` declares the wait. The
/// banner (A3) shows its own words and a « Show Approve » action instead.
pub const COMPLETION_NOT_RELEASED_MESSAGE: &str =
    "Completion not released. Choose Auto-approve when ready in the Approve menu so the agent can finish, or click Approve to take the artifacts as they are.";

/// Why a wait could not be declared. Every variant is a named refusal; the CLI
/// maps them to exit 3 (refused, still your turn — nothing terminal happened).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitRefusal {
    RunNotFound,
    RunNotLive,
    NodeNotFound,
    /// A `script` node runs no agent: nobody there can be waiting on a human.
    NodeIsScript,
    NodeSessionNotLive,
    /// `--multi` with no `--option` (CORE-367).
    MultiWithoutOptions,
}

impl WaitRefusal {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::RunNotFound => "run_not_found",
            Self::RunNotLive => "run_not_live",
            Self::NodeNotFound => "node_not_found",
            Self::NodeIsScript => "node_is_script",
            Self::NodeSessionNotLive => "node_session_not_live",
            Self::MultiWithoutOptions => "multi_without_options",
        }
    }

    pub fn message(&self, run_id: &str, node_id: &str, iter: i64) -> String {
        match self {
            Self::RunNotFound => format!("run {run_id} does not exist"),
            Self::RunNotLive => format!("run {run_id} has no live session to wait on"),
            Self::NodeNotFound => format!("node {node_id} is not part of run {run_id}"),
            Self::NodeIsScript => {
                format!("node {node_id} is a script node: it runs no agent that could wait on you")
            }
            Self::NodeSessionNotLive => {
                format!("node {node_id} iter {iter} has no live session")
            }
            Self::MultiWithoutOptions => MULTI_WITHOUT_OPTIONS_MESSAGE.to_string(),
        }
    }

    /// The same refusal for a gesture that speaks to the node's agent (a text
    /// sent to its input, a file imported for it) rather than a wait.
    pub fn gesture_message(&self, run_id: &str, node_id: &str, iter: i64) -> String {
        match self {
            Self::RunNotLive => format!("run {run_id} is not running"),
            Self::NodeIsScript => {
                format!("node {node_id} is a script node: no agent runs there")
            }
            _ => self.message(run_id, node_id, iter),
        }
    }

    /// Whether the refusal names something that does not exist (a `404`), rather
    /// than a state that forbids the wait (a `409`).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::RunNotFound | Self::NodeNotFound)
    }

    /// Whether the refusal is about the request itself (a `400`), whatever the
    /// node's state.
    pub fn is_bad_request(&self) -> bool {
        matches!(self, Self::MultiWithoutOptions)
    }
}

/// What one declaration did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclareOutcome {
    /// The node was running: it is now awaiting, with this message.
    Declared,
    /// Already awaiting with the same cause and message: nothing written.
    Noop,
    /// Already awaiting; the message (or cause) changed, so the banner refreshes.
    Refreshed,
}

/// Whether `(node, iter)` may wait at all, before tmux is asked whether its
/// session is really up. Any iteration that holds one may: the items of a
/// collection work side by side.
pub fn check_target(facts: Option<&WaitFacts>, iter: i64) -> Result<(), WaitRefusal> {
    let Some(facts) = facts else {
        return Err(WaitRefusal::RunNotFound);
    };
    if !facts.run_live {
        return Err(WaitRefusal::RunNotLive);
    }
    let Some(node) = facts.node.as_ref() else {
        // A defined-but-never-started node has no session either; say which.
        return Err(if facts.defined {
            WaitRefusal::NodeSessionNotLive
        } else {
            WaitRefusal::NodeNotFound
        });
    };
    if facts.is_script {
        return Err(WaitRefusal::NodeIsScript);
    }
    let mut attempts = node.iterations.iter();
    if !attempts.any(|a| a.iter == iter && a.holds_session) {
        return Err(WaitRefusal::NodeSessionNotLive);
    }
    Ok(())
}

/// The iteration a gesture toward a node's agent addresses — `iter`, or the
/// node's current one when absent — once [`check_target`] accepts it. A
/// refusal names the iteration it was about. tmux still has to confirm the
/// session.
pub fn live_target(
    facts: Option<&WaitFacts>,
    iter: Option<i64>,
) -> Result<i64, (WaitRefusal, i64)> {
    let current = facts
        .and_then(|f| f.node.as_ref())
        .map(|node| node.iter)
        .unwrap_or(1);
    let iter = iter.unwrap_or(current);
    check_target(facts, iter).map_err(|refusal| (refusal, iter))?;
    Ok(iter)
}

/// What a declaration by iteration `iter` writes: nothing (`None`, a no-op), or the
/// `NodeAwaitingUser` payload and whether it refreshes a wait already shown.
/// The `proposed` answers (CORE-367) ride in the payload as `options` and
/// `multi`, only when there are some.
pub fn plan_declaration(
    node: &NodeWaitFacts,
    iter: i64,
    cause: &str,
    message: Option<&str>,
    proposed: &ProposedAnswers,
) -> Option<(serde_json::Value, DeclareOutcome)> {
    // A question asked meanwhile leaves the masked field of the secret open.
    if cause == CAUSE_DECLARED && awaits_secret(node, iter) {
        return None;
    }
    // The cap is for the agent's `--message`; the daemon's own sentence on a
    // refused completion is authored to fit the banner and stays whole.
    let message = message
        .map(|m| {
            if cause == CAUSE_DECLARED {
                truncate_message(m)
            } else {
                m.trim().to_string()
            }
        })
        .filter(|m| !m.is_empty());
    let (awaiting, shown) = node.wait_of(iter);
    if shown.is_some_and(|current| {
        current.cause == cause && current.message == message && &current.proposed == proposed
    }) {
        return None;
    }
    let mut payload = serde_json::json!({ "cause": cause });
    if let Some(m) = &message {
        payload["message"] = serde_json::json!(m);
    }
    if !proposed.is_empty() {
        payload["options"] = serde_json::json!(proposed.options);
        if proposed.multi {
            payload["multi"] = serde_json::json!(true);
        }
    }
    let outcome = if awaiting {
        DeclareOutcome::Refreshed
    } else {
        DeclareOutcome::Declared
    };
    Some((payload, outcome))
}

/// What the turn end of `(node, iter)` declares (CORE-364): the
/// `NodeAwaitingUser` payload of cause `turn_ended` and what it does, or `None`
/// — the iteration is not interactive (an autonomous node ends its turns
/// waiting on nobody), or the node already shows another wait, which is never
/// replaced (its message and cause stay, `pdo wait-user`'s question first of
/// all). A wait of the same cause is refreshed (CORE-495): the agent resumed on
/// its own and ended a new turn before the sweep lifted the first wait, which
/// must now date from this turn end, never be lifted on the turn it closes. No
/// message: the banner has its own words for the cause.
pub fn plan_turn_end(
    node: &NodeWaitFacts,
    iter: i64,
) -> Option<(serde_json::Value, DeclareOutcome)> {
    let interactive = node
        .iterations
        .iter()
        .any(|attempt| attempt.iter == iter && attempt.interactive);
    let outcome = match node.wait_of(iter) {
        (false, _) => DeclareOutcome::Declared,
        (true, Some(marker)) if marker.cause == CAUSE_TURN_ENDED => DeclareOutcome::Refreshed,
        (true, _) => return None,
    };
    interactive.then(|| (serde_json::json!({ "cause": CAUSE_TURN_ENDED }), outcome))
}

/// Whether a keystroke may lift the wait `(node, iter)` shows: a declared,
/// turn-end, refused-completion, harness-dialog or requested-secret cause.
/// Never a `children_pending` marker (the orchestrator gave its turn back,
/// ADR-0064).
pub fn liftable(node: &NodeWaitFacts, iter: i64) -> bool {
    let lifted = [
        CAUSE_DECLARED,
        CAUSE_TURN_ENDED,
        CAUSE_COMPLETION_NOT_RELEASED,
        CAUSE_HARNESS_DIALOG,
        CAUSE_SECRET_REQUESTED,
    ];
    node.waits_for(iter, &lifted)
}

/// The `source` of the `NodeResumed` the harness's hook writes once the user
/// answered its native question tool (CORE-349). The keystroke writes
/// `pty_enter`.
pub const SOURCE_HARNESS_ANSWER: &str = "harness_answer";

/// The `source` of the `NodeResumed` that lifts a `turn_ended` wait when the
/// agent took up a turn again on its own, woken by the end of its background
/// work (CORE-495, ADR-0113 §3): written by the liveness sweep, and by a turn
/// end that finds background work open again (CORE-496).
pub const SOURCE_AGENT_RESUMED: &str = "agent_resumed";

/// Whether a turn end that finds background work open lifts the wait
/// `(node, iter)` shows: only a `turn_ended` wait of that iteration, which the
/// agent left behind when it went back to work (CORE-496). A wait the agent
/// declared keeps its question.
pub fn lifted_by_background_work(node: &NodeWaitFacts, iter: i64) -> bool {
    node.waits_for(iter, &[CAUSE_TURN_ENDED])
}

/// Whether the answer to a native question may lift the wait `(node, iter)`
/// shows: the cause `declared` only. Never
/// a refused completion — only its release frees it (ADR-0068) — nor a
/// `children_pending` marker.
pub fn answer_liftable(node: &NodeWaitFacts, iter: i64) -> bool {
    node.waits_for(iter, &[CAUSE_DECLARED])
}

/// The banner of a wait the native question tool opens, read off the JSON input
/// of the hook that runs before it (`tool_input.questions[].question`): the
/// first question, followed by « (+N) » when the dialog holds N more, the whole
/// within [`MESSAGE_MAX_CHARS`] (the question gives way, never the count).
/// `None` for an input that cannot be read: the wait is declared without a
/// message, never refused.
pub fn banner_from_hook_input(input: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(input).ok()?;
    let questions = value.get("tool_input")?.get("questions")?.as_array()?;
    let first = questions
        .first()?
        .get("question")?
        .as_str()
        .map(|q| q.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|q| !q.is_empty())?;
    let more = questions.len() - 1;
    let suffix = if more > 0 {
        format!(" (+{more})")
    } else {
        String::new()
    };
    let room = MESSAGE_MAX_CHARS - suffix.chars().count();
    let question = if first.chars().count() <= room {
        first
    } else {
        let mut cut: String = first.chars().take(room - 1).collect();
        cut.push('…');
        cut
    };
    Some(format!("{question}{suffix}"))
}

pub use super::input_signal::{classify_input, InputSignal};
pub use super::wait_facts::{AwaitingMarker, IterationFacts, NodeWaitFacts, WaitFacts};

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn message_is_collapsed_to_one_line_and_capped_with_an_ellipsis() {
        assert_eq!(truncate_message("  a\n b  "), "a b");
        let long = "x".repeat(150);
        let capped = truncate_message(&long);
        assert_eq!(capped.chars().count(), MESSAGE_MAX_CHARS);
        assert!(capped.ends_with('…'));
        let exact = "y".repeat(MESSAGE_MAX_CHARS);
        assert_eq!(truncate_message(&exact), exact);
    }

    #[test]
    fn typed_text_then_enter_is_both() {
        let s = classify_input(b"the strip\r");
        assert_eq!(
            s,
            InputSignal {
                typed: true,
                enter: true
            }
        );
    }

    #[test]
    fn a_bare_enter_is_not_typed() {
        assert_eq!(
            classify_input(b"\r"),
            InputSignal {
                typed: false,
                enter: true
            }
        );
        assert_eq!(
            classify_input(b"\n"),
            InputSignal {
                typed: false,
                enter: true
            }
        );
    }

    #[test]
    fn arrows_mouse_and_scroll_are_neither() {
        // Up arrow, left arrow (application mode), SGR mouse wheel report.
        for seq in [
            &b"\x1b[A"[..],
            b"\x1bOD",
            b"\x1b[<64;10;5M",
            b"\x1b[<65;10;5M",
        ] {
            assert_eq!(classify_input(seq), InputSignal::default(), "{seq:?}");
        }
    }

    /// A terminal answers queries on its own: tmux asks the browser's xterm.js
    /// for its colours, its version and its attributes when a client attaches,
    /// and xterm.js reports focus changes. None of those replies is a person
    /// typing, so merely opening a node's terminal never takes the floor.
    #[test]
    fn terminal_replies_are_neither() {
        for seq in [
            // OSC 10/11 colour replies, ended by ST or by BEL.
            &b"\x1b]10;rgb:d8d8/d8d8/d8d8\x1b\\"[..],
            b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07",
            // DCS: XTVERSION and DECRQSS replies.
            b"\x1bP>|xterm.js(5.5.0)\x1b\\",
            b"\x1bP1$r0;1m\x1b\\",
            // APC, PM and SOS strings.
            b"\x1b_Gi=1;OK\x1b\\",
            b"\x1b^private\x1b\\",
            b"\x1bXstring\x1b\\",
            // DA1, DA2, a cursor position report, focus in and out.
            b"\x1b[?1;2c",
            b"\x1b[>0;276;0c",
            b"\x1b[12;40R",
            b"\x1b[I",
            b"\x1b[O",
        ] {
            assert_eq!(classify_input(seq), InputSignal::default(), "{seq:?}");
        }
        // Back to back, as one frame on attach.
        assert_eq!(
            classify_input(b"\x1b[?1;2c\x1b]11;rgb:0000/0000/0000\x1b\\\x1b[I"),
            InputSignal::default()
        );
    }

    /// A reply cut at the frame's end swallows the rest of the frame, never
    /// counts it as typed; the next frame is read afresh.
    #[test]
    fn an_unterminated_string_reply_is_not_typed() {
        assert_eq!(
            classify_input(b"\x1b]11;rgb:0000/00"),
            InputSignal::default()
        );
        assert_eq!(
            classify_input(b"after\r"),
            InputSignal {
                typed: true,
                enter: true
            }
        );
    }

    #[test]
    fn text_typed_after_a_reply_still_counts() {
        assert_eq!(
            classify_input(b"\x1b]11;rgb:0000/0000/0000\x07yes\r"),
            InputSignal {
                typed: true,
                enter: true
            }
        );
    }

    #[test]
    fn the_terminals_own_replies_are_neither() {
        // What xterm.js answers on its own when the program in the pane queries
        // it: a background colour (OSC 11, ended by ST or BEL), its version
        // (XTVERSION, a DCS string), a status report (DECRQSS), a device
        // attributes report (CSI). None of it was typed by a person.
        for seq in [
            &b"\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\"[..],
            b"\x1b]10;rgb:ffff/ffff/ffff\x07",
            b"\x1bP>|xterm.js(6.0.0)\x1b\\",
            b"\x1bP1$r0;1m\x1b\\",
            b"\x1b_Gi=1;OK\x1b\\",
            b"\x1b[?1;2c",
        ] {
            assert_eq!(classify_input(seq), InputSignal::default(), "{seq:?}");
        }
    }

    #[test]
    fn a_keystroke_after_a_terminal_reply_still_counts() {
        assert_eq!(
            classify_input(b"\x1b]11;rgb:0/0/0\x07y\r"),
            InputSignal {
                typed: true,
                enter: true
            }
        );
    }

    #[test]
    fn backspace_tab_and_control_bytes_are_not_typed() {
        assert_eq!(classify_input(b"\x7f\t\x03"), InputSignal::default());
    }

    #[test]
    fn utf8_counts_as_typed() {
        assert_eq!(
            classify_input("é".as_bytes()),
            InputSignal {
                typed: true,
                enter: false
            }
        );
    }

    #[test]
    fn bracketed_paste_text_counts_as_typed() {
        let s = classify_input(b"\x1b[200~pasted answer\x1b[201~");
        assert_eq!(
            s,
            InputSignal {
                typed: true,
                enter: false
            }
        );
    }

    #[test]
    fn refusal_slugs_are_stable() {
        assert_eq!(WaitRefusal::NodeIsScript.slug(), "node_is_script");
        assert_eq!(
            WaitRefusal::NodeSessionNotLive.slug(),
            "node_session_not_live"
        );
        assert_eq!(WaitRefusal::RunNotLive.slug(), "run_not_live");
    }

    fn started(iter: i64, awaiting: Option<AwaitingMarker>) -> NodeWaitFacts {
        NodeWaitFacts {
            iter,
            awaiting: awaiting.is_some(),
            marker: awaiting,
            iterations: vec![IterationFacts {
                iter,
                holds_session: true,
                interactive: false,
                wait: None,
            }],
        }
    }

    fn interactive(mut node: NodeWaitFacts) -> NodeWaitFacts {
        for attempt in &mut node.iterations {
            attempt.interactive = true;
        }
        node
    }

    #[test]
    fn the_turn_end_of_an_interactive_node_declares_the_wait() {
        assert_eq!(
            plan_turn_end(&interactive(started(1, None)), 1),
            Some((
                serde_json::json!({ "cause": "turn_ended" }),
                DeclareOutcome::Declared
            ))
        );
    }

    /// CORE-495: the agent resumed on its own and ended a new turn before the
    /// sweep lifted the first wait: the wait now dates from this turn end.
    #[test]
    fn a_new_turn_end_refreshes_a_turn_end_wait() {
        let waiting = interactive(started(
            1,
            Some(AwaitingMarker {
                cause: CAUSE_TURN_ENDED.into(),
                message: None,
                proposed: Default::default(),
            }),
        ));
        assert_eq!(
            plan_turn_end(&waiting, 1),
            Some((
                serde_json::json!({ "cause": "turn_ended" }),
                DeclareOutcome::Refreshed
            ))
        );
    }

    #[test]
    fn the_turn_end_of_a_non_interactive_node_declares_nothing() {
        assert_eq!(plan_turn_end(&started(1, None), 1), None);
        assert_eq!(
            plan_turn_end(&interactive(started(1, None)), 2),
            None,
            "an iteration the node does not hold"
        );
    }

    #[test]
    fn the_turn_end_never_replaces_a_wait_already_shown() {
        for cause in [
            CAUSE_DECLARED,
            CAUSE_COMPLETION_NOT_RELEASED,
            CAUSE_HARNESS_DIALOG,
            "children_pending",
        ] {
            let waiting = interactive(started(
                1,
                Some(AwaitingMarker {
                    cause: cause.into(),
                    message: Some("Which DB?".into()),
                    proposed: Default::default(),
                }),
            ));
            assert_eq!(plan_turn_end(&waiting, 1), None, "{cause}");
        }
    }

    fn facts(node: Option<NodeWaitFacts>) -> WaitFacts {
        WaitFacts {
            run_live: true,
            defined: true,
            is_script: false,
            node,
        }
    }

    #[test]
    fn a_wait_needs_a_live_run_and_an_iteration_holding_a_session() {
        assert_eq!(check_target(None, 1), Err(WaitRefusal::RunNotFound));
        let mut dead = facts(Some(started(1, None)));
        dead.run_live = false;
        assert_eq!(check_target(Some(&dead), 1), Err(WaitRefusal::RunNotLive));
        let mut unknown = facts(None);
        unknown.defined = false;
        assert_eq!(
            check_target(Some(&unknown), 1),
            Err(WaitRefusal::NodeNotFound)
        );
        assert_eq!(
            check_target(Some(&facts(None)), 1),
            Err(WaitRefusal::NodeSessionNotLive),
            "a defined node that never started has no session"
        );
        let mut script = facts(Some(started(1, None)));
        script.is_script = true;
        assert_eq!(
            check_target(Some(&script), 1),
            Err(WaitRefusal::NodeIsScript)
        );
        let live = facts(Some(started(2, None)));
        assert_eq!(
            check_target(Some(&live), 1),
            Err(WaitRefusal::NodeSessionNotLive),
            "an iteration with no session"
        );
        assert_eq!(check_target(Some(&live), 2), Ok(()));
    }

    /// Three items of a collection at work: item 1 asks `question`, the node
    /// speaks for it; item 3 waits after its turn.
    fn three_items(question: &str) -> NodeWaitFacts {
        let marker = |cause: &str, message: Option<&str>| AwaitingMarker {
            cause: cause.into(),
            message: message.map(str::to_string),
            proposed: Default::default(),
        };
        let asked = marker(CAUSE_DECLARED, Some(question));
        let waits = [
            Some(asked.clone()),
            None,
            Some(marker(CAUSE_TURN_ENDED, None)),
        ];
        NodeWaitFacts {
            iter: 1,
            awaiting: true,
            marker: Some(asked),
            iterations: (1..=3)
                .zip(waits)
                .map(|(iter, wait)| IterationFacts {
                    iter,
                    holds_session: true,
                    interactive: true,
                    wait,
                })
                .collect(),
        }
    }

    #[test]
    fn each_item_of_a_collection_waits_for_itself() {
        let node = three_items("Which DB?");
        for iter in 1..=3 {
            assert_eq!(check_target(Some(&facts(Some(node.clone()))), iter), Ok(()));
        }
        let declare = |iter, question| {
            let none = ProposedAnswers::default();
            plan_declaration(&node, iter, CAUSE_DECLARED, Some(question), &none).map(|(_, o)| o)
        };
        assert_eq!(declare(1, "Which DB?"), None, "a repeat");
        assert_eq!(declare(1, "Which port?"), Some(DeclareOutcome::Refreshed));
        assert_eq!(declare(2, "Which DB?"), Some(DeclareOutcome::Declared));
        assert_eq!(declare(3, "Which DB?"), Some(DeclareOutcome::Refreshed));

        let turn_end = |iter| plan_turn_end(&node, iter).map(|(_, outcome)| outcome);
        assert_eq!(turn_end(1), None, "its question stays");
        assert_eq!(turn_end(2), Some(DeclareOutcome::Declared));
        assert_eq!(turn_end(3), Some(DeclareOutcome::Refreshed));

        let which = |lifts: fn(&NodeWaitFacts, i64) -> bool| -> Vec<i64> {
            (1..=3).filter(|iter| lifts(&node, *iter)).collect()
        };
        assert_eq!(which(liftable), [1, 3]);
        assert_eq!(which(answer_liftable), [1]);
        assert_eq!(which(lifted_by_background_work), [3]);
    }

    #[test]
    fn a_repeat_is_a_noop_and_a_new_message_refreshes() {
        let running = started(1, None);
        let (payload, outcome) = plan_declaration(
            &running,
            1,
            CAUSE_DECLARED,
            Some(" Which DB? "),
            &ProposedAnswers::default(),
        )
        .unwrap();
        assert_eq!(
            payload,
            serde_json::json!({"cause": "declared", "message": "Which DB?"})
        );
        assert_eq!(outcome, DeclareOutcome::Declared);

        let waiting = started(
            1,
            Some(AwaitingMarker {
                cause: CAUSE_DECLARED.into(),
                message: Some("Which DB?".into()),
                proposed: Default::default(),
            }),
        );
        assert_eq!(
            plan_declaration(
                &waiting,
                1,
                CAUSE_DECLARED,
                Some("Which DB?"),
                &ProposedAnswers::default()
            ),
            None
        );
        let (_, outcome) = plan_declaration(
            &waiting,
            1,
            CAUSE_DECLARED,
            Some("Which cache?"),
            &ProposedAnswers::default(),
        )
        .unwrap();
        assert_eq!(outcome, DeclareOutcome::Refreshed);
        let (payload, _) = plan_declaration(
            &running,
            1,
            CAUSE_DECLARED,
            Some("   "),
            &ProposedAnswers::default(),
        )
        .unwrap();
        assert_eq!(
            payload,
            serde_json::json!({"cause": "declared"}),
            "a blank message is none"
        );
    }

    #[test]
    fn the_proposed_answers_ride_with_the_wait_and_a_change_refreshes_it() {
        let proposed = ProposedAnswers {
            options: vec!["CORE-363".into(), "CORE-365".into()],
            multi: true,
        };
        let (payload, outcome) = plan_declaration(
            &started(1, None),
            1,
            CAUSE_DECLARED,
            Some("Which?"),
            &proposed,
        )
        .unwrap();
        assert_eq!(
            payload,
            serde_json::json!({
                "cause": "declared",
                "message": "Which?",
                "options": ["CORE-363", "CORE-365"],
                "multi": true,
            })
        );
        assert_eq!(outcome, DeclareOutcome::Declared);

        let waiting = started(
            1,
            Some(AwaitingMarker {
                cause: CAUSE_DECLARED.into(),
                message: Some("Which?".into()),
                proposed: proposed.clone(),
            }),
        );
        assert_eq!(
            plan_declaration(&waiting, 1, CAUSE_DECLARED, Some("Which?"), &proposed),
            None,
            "the same question with the same options"
        );
        let single = ProposedAnswers {
            options: proposed.options.clone(),
            multi: false,
        };
        let (payload, outcome) =
            plan_declaration(&waiting, 1, CAUSE_DECLARED, Some("Which?"), &single).unwrap();
        assert_eq!(outcome, DeclareOutcome::Refreshed);
        assert_eq!(
            payload.get("multi"),
            None,
            "single choice writes no `multi`"
        );
        let (payload, outcome) = plan_declaration(
            &waiting,
            1,
            CAUSE_DECLARED,
            Some("Which?"),
            &ProposedAnswers::default(),
        )
        .unwrap();
        assert_eq!(outcome, DeclareOutcome::Refreshed, "options withdrawn");
        assert_eq!(payload.get("options"), None);
    }

    #[test]
    fn a_multi_without_options_is_a_bad_request() {
        assert_eq!(
            WaitRefusal::MultiWithoutOptions.slug(),
            "multi_without_options"
        );
        assert!(WaitRefusal::MultiWithoutOptions.is_bad_request());
        assert!(!WaitRefusal::MultiWithoutOptions.is_not_found());
    }

    #[test]
    fn the_daemon_sentence_is_never_capped() {
        let (payload, _) = plan_declaration(
            &started(1, None),
            1,
            CAUSE_COMPLETION_NOT_RELEASED,
            Some(COMPLETION_NOT_RELEASED_MESSAGE),
            &ProposedAnswers::default(),
        )
        .unwrap();
        assert_eq!(payload["message"], COMPLETION_NOT_RELEASED_MESSAGE);
        assert!(COMPLETION_NOT_RELEASED_MESSAGE.chars().count() > MESSAGE_MAX_CHARS);
    }

    #[test]
    fn only_a_declared_turn_end_or_refused_completion_wait_is_lifted_by_a_keystroke() {
        let marker = |cause: &str| {
            Some(AwaitingMarker {
                cause: cause.into(),
                message: None,
                proposed: Default::default(),
            })
        };
        assert!(liftable(&started(1, marker(CAUSE_DECLARED)), 1));
        assert!(liftable(
            &started(1, marker(CAUSE_COMPLETION_NOT_RELEASED)),
            1
        ));
        assert!(
            liftable(&started(1, marker(CAUSE_HARNESS_DIALOG)), 1),
            "the answer typed to a harness's dialog (CORE-400)"
        );
        assert!(liftable(&started(1, marker(CAUSE_TURN_ENDED)), 1));
        assert!(
            liftable(&started(1, marker(CAUSE_SECRET_REQUESTED)), 1),
            "another answer than the secret"
        );
        assert!(!liftable(&started(1, marker("children_pending")), 1));
        assert!(
            !liftable(&started(2, marker(CAUSE_DECLARED)), 1),
            "an older iteration"
        );
        assert!(!liftable(&started(1, None), 1), "a running node");
        let mut no_cause = started(1, None);
        no_cause.awaiting = true;
        assert!(
            liftable(&no_cause, 1),
            "a wait with no cause counts as declared"
        );
    }

    #[test]
    fn only_a_declared_wait_is_lifted_by_the_answer_to_a_native_question() {
        let marker = |cause: &str| {
            Some(AwaitingMarker {
                cause: cause.into(),
                message: None,
                proposed: Default::default(),
            })
        };
        assert!(answer_liftable(&started(1, marker(CAUSE_DECLARED)), 1));
        assert!(!answer_liftable(
            &started(1, marker(CAUSE_COMPLETION_NOT_RELEASED)),
            1
        ));
        assert!(!answer_liftable(&started(1, marker("children_pending")), 1));
        assert!(!answer_liftable(
            &started(1, marker(CAUSE_HARNESS_DIALOG)),
            1
        ));
        assert!(!answer_liftable(&started(2, marker(CAUSE_DECLARED)), 1));
        assert!(!answer_liftable(&started(1, None), 1), "a running node");
    }

    fn hook_input(questions: &[&str]) -> String {
        serde_json::json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "AskUserQuestion",
            "tool_input": {
                "questions": questions
                    .iter()
                    .map(|q| serde_json::json!({ "question": q, "options": [] }))
                    .collect::<Vec<_>>()
            }
        })
        .to_string()
    }

    #[test]
    fn the_banner_is_the_first_question() {
        assert_eq!(
            banner_from_hook_input(&hook_input(&["Strip or card?"])).as_deref(),
            Some("Strip or card?")
        );
    }

    #[test]
    fn the_banner_counts_the_other_questions() {
        assert_eq!(
            banner_from_hook_input(&hook_input(&["Strip or card?", "Dark?", "Font?"])).as_deref(),
            Some("Strip or card? (+2)")
        );
    }

    #[test]
    fn the_banner_is_truncated_to_the_cap_and_keeps_the_count() {
        let long = "q".repeat(300);
        let one = banner_from_hook_input(&hook_input(&[&long])).unwrap();
        assert_eq!(one.chars().count(), MESSAGE_MAX_CHARS);
        assert!(one.ends_with('…'));
        let many = banner_from_hook_input(&hook_input(&[&long, "b", "c"])).unwrap();
        assert_eq!(many.chars().count(), MESSAGE_MAX_CHARS);
        assert!(many.ends_with("… (+2)"), "{many}");
    }

    #[test]
    fn an_unreadable_hook_input_gives_no_banner() {
        assert_eq!(banner_from_hook_input("not json"), None);
        assert_eq!(banner_from_hook_input("{}"), None);
        assert_eq!(banner_from_hook_input(&hook_input(&[])), None);
        assert_eq!(banner_from_hook_input(&hook_input(&["   "])), None);
    }
}
