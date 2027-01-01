import { useCallback, type ReactNode } from "react";
import { Power } from "lucide-react";
import type { SupportAgentView } from "../../../shared/generated/SupportAgentView";
import type { SupportStatusResponse } from "../../../shared/generated/SupportStatusResponse";
import { Button } from "../../../shared/ui/kit";
import { lazyView } from "../../../shared/lib/lazyView";
import { useForegroundSurface } from "../../../shared/lib/useForegroundSurface";
import HarnessLogo from "../../../harness/components/HarnessLogo";
import { harnessColor } from "../../../harness/model/color";
import { useEnlargedTerminal } from "../../../run/components/nodeDetail/useEnlargedTerminal";
import { agentTag } from "../../model/supportAgent";
import { SESSION_ITER, SESSION_NODE } from "../../model/sessionRun";
import { useSupportAgent, type Opening } from "../../store/supportAgentStore";
import SessionTerminal from "../SessionTerminal";
import SupportAsking from "./SupportAsking";
import SupportAsideFooter from "./SupportAsideFooter";
import SupportPreparing from "./SupportPreparing";

const TmuxTerminal = lazyView(() => import("../TmuxTerminal"));

/** The enlarged terminal's drop shadow and backdrop, as a node's (#44). */
const OVERLAY_SHADOW = "0 30px 80px var(--shadow)";
const OVERLAY_BACKDROP = { background: "var(--dim)", backdropFilter: "blur(4px)" } as const;

type ShownAgent = Pick<SupportAgentView, "harness" | "model">;

function Identity({ agent }: { agent: ShownAgent | null }) {
  return (
    <span className="sa-ident" data-testid="support-agent-identity">
      {agent && <HarnessLogo harness={agent.harness} size={16} />}
      <span className="sa-ident__name">Support agent</span>
      {agent && <span className="sa-ident__tag">{agentTag(agent)}</span>}
    </span>
  );
}

/**
 * The open Agent de support in the « Terminal agrandi », over the whole app:
 * its harness, « Support agent » and its combination at the head of the bar.
 * While its Runner prepares it, where it is prepared and the question it
 * answers first; then its terminal; set aside, its last screen and what resumes
 * it. The questions it does not read yet, or that were not sent, are under it.
 * Minimize (or Escape, or the backdrop) hides it and the agent goes on; End
 * session ends it, without confirmation.
 */
export default function SupportAgentWindow({
  status,
  opening,
}: {
  status: SupportStatusResponse | null;
  opening: Opening | null;
}) {
  const collapse = useSupportAgent((s) => s.collapse);
  const end = useSupportAgent((s) => s.end);
  const pending = useSupportAgent((s) => s.pending);
  const asking = useSupportAgent((s) => s.asking);
  const stableCollapse = useCallback(() => collapse(), [collapse]);
  const { frameRef, onFramePointerDownCapture, onBackdropPointerDown, onBackdropPointerUp } = useEnlargedTerminal(
    true,
    stableCollapse,
  );
  // Not an enlargeable surface: over the whole app, it hides the node's
  // terminal from the Agrandir shortcut, which does not touch it (CORE-425).
  useForegroundSurface({ kind: "screen", layer: "modal" });
  const agent = opening?.agent ?? status?.agent ?? null;
  const identity = <Identity agent={agent} />;
  const endButton = (
    <Button
      tone="ghost"
      size="sm"
      icon={Power}
      // One that opens is ended as soon as it opened.
      disabled={pending && !opening}
      onClick={() => void end()}
      data-testid="support-agent-end"
    >
      End session
    </Button>
  );
  return (
    <>
      <div
        className="fixed inset-0 z-40"
        style={OVERLAY_BACKDROP}
        data-testid="support-agent-backdrop"
        onPointerDown={onBackdropPointerDown}
        onPointerUp={onBackdropPointerUp}
      />
      <div
        ref={frameRef}
        className="fixed inset-4 z-[41] flex flex-col overflow-hidden rounded border"
        style={{
          borderColor: agent ? `color-mix(in oklab, ${harnessColor(agent.harness)} 50%, var(--line))` : "var(--line)",
          boxShadow: OVERLAY_SHADOW,
        }}
        role="dialog"
        aria-modal
        aria-label="Support agent"
        data-testid="support-agent-terminal"
        onPointerDownCapture={onFramePointerDownCapture}
      >
        {body(status, opening, { identity, endButton, minimize: stableCollapse })}
        {!opening && asking.map((one) => <SupportAsking key={one.id} asking={one} />)}
      </div>
    </>
  );
}

interface Bar {
  identity: ReactNode;
  endButton: ReactNode;
  minimize: () => void;
}

/** What the frame shows, by where the agent is. */
function body(status: SupportStatusResponse | null, opening: Opening | null, bar: Bar): ReactNode {
  const preparing = (runner: string | null, question: string | null) => (
    <SupportPreparing runner={runner} question={question} {...bar} />
  );
  if (opening) return preparing(opening.runner, opening.question);
  if (!status?.terminal || status.phase === "preparing") {
    return preparing(status?.runner ?? null, status?.last_question ?? null);
  }
  const terminal = {
    session: status.terminal,
    sessionLabel: status.session,
    expanded: true,
    onExpand: bar.minimize,
    toolbarIdentity: bar.identity,
    toolbarEnd: bar.endButton,
  };
  if (status.phase === "set_aside" && status.run_id) {
    return (
      <TmuxTerminal
        key={`${status.terminal}:set-aside`}
        {...terminal}
        paneSource={{ runId: status.run_id, nodeId: SESSION_NODE, iter: SESSION_ITER }}
        held={{ as: "set aside", footer: <SupportAsideFooter setAside={status.set_aside} runner={status.runner} /> }}
      />
    );
  }
  return <SessionTerminal {...terminal} />;
}
