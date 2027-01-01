import { useEffect } from "react";
import { useSupportAgent } from "../../store/supportAgentStore";
import SupportAgentDialog from "./SupportAgentDialog";
import SupportAgentWindow from "./SupportAgentWindow";
import SupportStillThere from "./SupportStillThere";
import "./supportAgent.css";

/**
 * The Agent de support of the app: its « Open support agent » window, its
 * enlarged terminal and « Still there? », mounted once. It reads, as the page
 * loads, whether the caller's agent lives: a reload finds it again.
 */
export default function SupportAgent() {
  const refresh = useSupportAgent((s) => s.refresh);
  const dialog = useSupportAgent((s) => s.dialog);
  const opening = useSupportAgent((s) => s.opening);
  const status = useSupportAgent((s) => s.status);
  const expanded = useSupportAgent((s) => s.expanded);
  const stillThere = useSupportAgent((s) => s.stillThere);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return (
    <>
      {expanded && (opening || status?.alive) && <SupportAgentWindow status={status} opening={opening} />}
      {dialog && <SupportAgentDialog question={dialog.question} choice={dialog.choice} />}
      {stillThere && status?.alive && (
        <SupportStillThere asked={stillThere} harness={status.agent?.harness ?? ""} />
      )}
    </>
  );
}
