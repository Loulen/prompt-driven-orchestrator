import { formatEstCost } from "../../../run/model/costLabel";
import { openedFrom } from "../../../run/model/listedSessions";
import ActorLabel from "../../../shared/actors/ActorLabel";
import type { RunState } from "../../../shared/generated/RunState";
import { KeyValue, type KeyValueRow } from "../../../shared/ui/kit";
import { folderLabel, type HostedSession } from "../../model/hostedSession";
import { sessionOfRun } from "../../model/sessionRun";
import { useHostedSession } from "../../store/useHostedSession";
import "../hosted/hostedSession.css";

function lastSegment(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

/** Where it works: its copy of a repository and its branch, an empty folder,
 *  or a folder of the machine used as it is. */
function placeRows(run: RunState, session: HostedSession | null): KeyValueRow[] {
  if (!run.no_repo && run.target_repo) {
    const from = run.source_branch ?? run.fork_sha?.slice(0, 9);
    return [
      { k: "Repository", v: lastSegment(run.target_repo), mono: true, tip: run.target_repo },
      { k: "Branch", v: `pdo/run-${run.run_id}`, mono: true },
      ...(from ? [{ k: "Cut from", v: from, mono: true, tip: run.fork_sha ? `${from} at ${run.fork_sha}` : from }] : []),
    ];
  }
  if (session && (session.folder.kind === "path" || session.folder.kind === "home")) {
    return [{ k: "Folder", v: folderLabel(session), mono: true, tip: session.cwd }];
  }
  return [{ k: "Repository", v: "None: an empty folder" }];
}

function runnerRow(run: RunState): KeyValueRow {
  const phase = run.set_aside?.phase;
  if (phase === "set_aside" || phase === "waiting") return { k: "Runner", v: "None: its place was given back" };
  if (run.status === "waiting_for_runner") return { k: "Runner", v: "None yet: it waits for a place" };
  // A Run on the embedded Runner records none.
  return { k: "Runner", v: run.runner_name ?? run.runner ?? "embedded", mono: true, tip: run.runner };
}

/** What a Run de session is: what opened it, where it works, who started it
 *  and what it cost, which no Pipeline's figure counts. */
export default function SessionRunDetails({ run }: { run: RunState }) {
  const { session } = useHostedSession(sessionOfRun(run.run_id));
  if (!run.session) return null;
  const startedBy = run.created_by ?? session?.started_by;
  const cost = run.cost
    ? formatEstCost(
        run.cost.usd,
        run.cost.partial,
        run.cost.unpriced_models,
        run.cost.uncosted_harnesses ?? [],
        run.cost.by_harness ?? [],
      )
    : null;
  const rows: KeyValueRow[] = [
    { k: "Opened from", v: openedFrom(run.session), tip: `${openedFrom(run.session)} (${run.session.extension})` },
    ...placeRows(run, session),
    runnerRow(run),
    { k: "Started by", v: startedBy ? <ActorLabel actor={startedBy} /> : "Unknown" },
    { k: "Cost", v: cost ? `${cost.text}${cost.dagger ? "†" : ""}` : "—", mono: true, tip: cost?.title ?? "Nothing read yet" },
  ];
  return (
    <section className="hs-block" data-testid="session-run-details">
      <div className="hs-block__head">
        <span className="hs-block__title">Session</span>
      </div>
      <KeyValue rows={rows} />
    </section>
  );
}
