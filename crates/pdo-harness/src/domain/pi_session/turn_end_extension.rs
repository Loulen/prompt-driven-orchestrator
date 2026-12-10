//! The per-node turn-end extension pi loads through `-e` (#707, CORE-497): the
//! twin of `claude`'s injected `Stop` hook.

/// File-name suffix of the per-node turn-end extension the daemon writes beside the
/// prompt (`<node>-iter-<n>.turn-end.ts`), the twin of `claude`'s
/// `.settings.json`. TypeScript because pi loads extensions through jiti and its
/// documentation names `.ts` as the extension file format.
pub const TURN_END_EXTENSION_SUFFIX: &str = ".turn-end.ts";

/// Writes one turn-end extension: the shared frame around `$steps`, the `pdo`
/// signals sent on `agent_settled`, in order.
macro_rules! turn_end_extension {
    ($steps:literal) => {
        concat!(
            r#"// PDO turn-end extension for pi (#707 and CORE-497, ADR-0043 and ADR-0113).
// Ephemeral: written per node by the daemon for an interactive node or when
// `autocomplete_turn_end` is on, and loaded through `-e`. On `agent_settled` (no
// retry, compaction retry or queued follow-up left) it signals PDO. It never exits
// pi and never blocks: every signal swallows its own outcome, so a refused
// completion (exit 3, an output still missing) leaves the session resident and the
// wait is still declared. `pdo` and the `PDO_*` env come from the session shell.
async function signal(pi: any, args: string[]) {
  try {
    await pi.exec("pdo", args, { timeout: 60000 });
  } catch (_error) {
    // Best-effort: the sweep's session-tail fallback still covers the node.
  }
}

export default function (pi: any) {
  pi.on("agent_settled", async () => {
"#,
            $steps,
            r#"  });
}
"#
        )
    };
}

/// The turn-end extension pi loads through `-e` when `autocomplete_turn_end` is on
/// (#707, ADR-0043 applied; CORE-497, ADR-0113). Four properties are load-bearing,
/// mirroring `claude`'s `Stop` hook wrapper:
///
/// - **`agent_settled`, not `agent_end` / `turn_end`.** `agent_end` fires while pi
///   may still auto-retry or compact-and-retry; `turn_end` fires between tool
///   rounds. `agent_settled` is the one pi documents for "status integrations that
///   need to know Pi will not continue running automatically" — so pi never has a
///   *travail en arrière-plan* open when it fires.
/// - **Completion first, then the wait.** It runs `pdo complete --auto`, then
///   `pdo wait-user --turn-ended`: an interactive node whose completion is refused
///   now waits on its user (`turn_ended`); the daemon ignores the wait for a node
///   that is not interactive, completed, or already waiting.
/// - **Never forces the exit, never blocks.** Every signal swallows its outcome
///   on its own, so nothing here can loop or complete prematurely.
/// - **No env threaded in.** `pdo` is on the session PATH and the `PDO_*` exports of
///   the session shell are inherited by `pi.exec`'s child, exactly as the `Stop`
///   hook inherits them.
pub const TURN_END_EXTENSION_TS: &str = turn_end_extension!(
    r#"    await signal(pi, ["complete", "--auto"]);
    await signal(pi, ["wait-user", "--turn-ended"]);
"#
);

/// The turn-end extension of an **interactive** node without auto-completion
/// (CORE-497, ADR-0113): on `agent_settled` it only declares the `turn_ended`
/// wait, the twin of `claude`'s bare `Stop` hook.
pub const TURN_END_WAIT_EXTENSION_TS: &str = turn_end_extension!(
    r#"    await signal(pi, ["wait-user", "--turn-ended"]);
"#
);
