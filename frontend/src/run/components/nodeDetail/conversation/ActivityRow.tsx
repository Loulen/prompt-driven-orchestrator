import { useState } from "react";
import { ChevronDown, ChevronRight, CircleCheck, CircleDashed, CircleX, LoaderCircle } from "lucide-react";
import { activityCount, activityDigest, activityLead, activityState, hasUnanswered, type ToolEntry } from "../../../model/conversation";
import NoResult from "../transcript/NoResult";
import ToolCallRow from "../transcript/ToolCallRow";

const STATE_ICON = { running: LoaderCircle, error: CircleX, unanswered: CircleDashed, done: CircleCheck } as const;

/**
 * Consecutive tool calls of the thread on one line, « ✓ Tool · detail +N »:
 * the step in progress (spinning) or the first, « no result » when the iteration
 * ended before one of them returned; unfolded, each call as the
 * Transcript tab shows it, its input and output read on demand.
 */
export default function ActivityRow({
  runId,
  nodeId,
  iter,
  tools,
  live,
  digest = false,
}: {
  runId: string;
  nodeId: string;
  iter: number;
  tools: ToolEntry[];
  live: boolean;
  /** Mode Chat (CORE-482): « ✓ 3 actions · Bash ls, Read a.md », every call named on one quiet line. */
  digest?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const state = activityState(tools, live);
  const lead = activityLead(tools);
  const Icon = STATE_ICON[state];
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <div className="ri-cv__act" data-testid="conversation-activity" data-state={state}>
      <button type="button" className="ri-cv__actline" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <Icon size={14} strokeWidth={1.75} className={state === "running" ? "d-spin ri-cv__acticon" : "ri-cv__acticon"} aria-hidden />
        {digest ? (
          <>
            <span className="ri-cv__actlead">{activityCount(tools.length)}</span>
            <span className="ri-cv__actsum" title={activityDigest(tools, true)}>
              · {activityDigest(tools)}
            </span>
          </>
        ) : (
          <>
            <span className="ri-cv__actname">{lead.name}</span>
            <span className="ri-cv__actsum" title={lead.summary}>
              {lead.summary ? `· ${lead.summary}` : ""}
            </span>
          </>
        )}
        {hasUnanswered(tools, live) && <NoResult />}
        {!digest && tools.length > 1 && (
          <span className="ri-cv__actn" data-testid="conversation-activity-more">
            +{tools.length - 1}
          </span>
        )}
        <Chevron size={13} strokeWidth={1.5} aria-hidden />
      </button>
      {open && (
        <div className="ri-cv__actlist" data-testid="conversation-activity-calls">
          {tools.map((tool) => (
            <ToolCallRow
              key={tool.index}
              runId={runId}
              nodeId={nodeId}
              iter={iter}
              index={tool.index}
              name={tool.name}
              summary={tool.summary}
              status={tool.status}
              outputBytes={tool.output_bytes}
              diff={tool.diff}
              live={live}
            />
          ))}
        </div>
      )}
    </div>
  );
}
