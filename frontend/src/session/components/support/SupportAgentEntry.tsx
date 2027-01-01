import { CircleHelp, LoaderCircle, Moon } from "lucide-react";
import { Tooltip } from "../../../shared/ui/kit";
import HarnessLogo from "../../../harness/components/HarnessLogo";
import { useSupportAgent, useSupportAgentUnread, whereIs, type SupportWhere } from "../../store/supportAgentStore";

const LABELS: Record<SupportWhere, string> = {
  opening: "Support agent: preparing",
  preparing: "Support agent: preparing",
  ready: "Support agent",
  set_aside: "Support agent: set aside",
  resuming: "Support agent: resuming",
};

/**
 * The Agent de support's entry, at the right end of the status bar: the logo
 * of its harness while one lives, which brings its terminal back; « ? »
 * otherwise, which opens the « Open support agent » window. A ring takes the
 * logo's place while it is prepared or resumes, a moon marks the one set aside,
 * and an amber dot says it answered since its terminal was minimized.
 */
export default function SupportAgentEntry() {
  const status = useSupportAgent((s) => s.status);
  const where = useSupportAgent(whereIs);
  const unread = useSupportAgentUnread() && where === "ready";
  const harness = where ? status?.agent?.harness : undefined;
  const label = !where ? "Ask the support agent" : unread ? "Support agent: new answer" : LABELS[where];
  const waits = where === "opening" || where === "preparing" || where === "resuming";
  const onClick = () => {
    const store = useSupportAgent.getState();
    if (where) store.expand();
    else store.showDialog();
  };
  return (
    <Tooltip label={label} side="top">
      <button
        type="button"
        className="sh-sb__item sa-entry"
        aria-label={label}
        onClick={onClick}
        data-state={where ? "open" : "none"}
        data-where={where ?? undefined}
        data-testid="support-agent-entry"
      >
        {waits ? (
          <LoaderCircle size={13} strokeWidth={1.5} className="d-spin" aria-hidden />
        ) : harness ? (
          <HarnessLogo harness={harness} size={13} />
        ) : (
          <CircleHelp size={13} strokeWidth={1.5} aria-hidden />
        )}
        {where === "set_aside" && (
          <Moon size={8} strokeWidth={2} className="sa-entry__moon" aria-hidden data-testid="support-agent-moon" />
        )}
        {unread && <span className="sa-entry__dot" aria-hidden data-testid="support-agent-unread" />}
      </button>
    </Tooltip>
  );
}
