import { isLiveRun } from "../../../run/model/runStatus";
import type { RunState } from "../../../shared/generated/RunState";
import { lazyView } from "../../../shared/lib/lazyView";
import { SESSION_ITER, SESSION_NODE, sessionOfRun } from "../../model/sessionRun";
import SessionTerminal from "../SessionTerminal";
import SessionSetAsideFooter from "./SessionSetAsideFooter";
import "./sessionRun.css";

const TmuxTerminal = lazyView(() => import("../TmuxTerminal"));

/**
 * The centre of the page of a Run de session: its terminal, and nothing of a
 * Pipeline. Set aside, or ended, its last screen, read only; `run` is `null`
 * until read.
 */
export default function SessionRunCenter({ runId, run }: { runId: string; run: RunState | null }) {
  const session = sessionOfRun(runId);
  const setAside = run?.set_aside;
  const held = setAside != null && setAside.phase !== "resuming";
  const ended = run != null && !isLiveRun(run.status);
  return (
    <div className="sr-center" data-testid="session-run-center">
      {run === null ? null : held || ended ? (
        <TmuxTerminal
          key={`${session}:last-screen`}
          session={session}
          // Its process is gone: the screen the daemon kept, never a connection.
          status={ended ? "stopped" : undefined}
          paneSource={{ runId, nodeId: SESSION_NODE, iter: SESSION_ITER }}
          held={held ? { as: "set aside", footer: <SessionSetAsideFooter runId={runId} setAside={setAside} /> } : null}
        />
      ) : (
        <SessionTerminal session={session} />
      )}
    </div>
  );
}
