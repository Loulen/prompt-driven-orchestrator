/**
 * A Run de session: the Run that executes the session of an extension. Its
 * Pipeline is one agent under a reserved id, of which the daemon names the
 * terminal (`pdo-session/src/domain/names.rs`).
 */

/** The one node of a Run de session. */
export const SESSION_NODE = "__session__";
/** Its one iteration: a relaunch goes on in it. */
export const SESSION_ITER = 1;

/** The session the Run `runId` executes: what its terminal is opened by. */
export function sessionOfRun(runId: string): string {
  return `pdo-${runId}-${SESSION_NODE}-iter-${SESSION_ITER}`;
}

/** Whether a tab's Pipeline is that of a Run de session: known before its Run is read. */
export function isSessionPipeline(pipeline: { nodes: readonly { id: string }[] }): boolean {
  return pipeline.nodes.some((node) => node.id === SESSION_NODE);
}
