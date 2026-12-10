import { Hand, SquareTerminal } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import { inputNeededText, inTerminalOnly, type InputNeeded } from "../../model/inputNeeded";

/**
 * The line above the Réponse box that says the agent waits for the person
 * (CORE-488, in place of the thread's « Your input needed » card): who waits
 * and for what, in what PDO knows of it. When only its terminal can answer (a
 * permission, a dialog of the harness, a wait with no question), « Open the
 * terminal » shows it in the thread's place. Tinted as the box of a wait.
 */
export default function InputNeededLine({
  needed,
  name,
  onOpenTerminal,
  onShowThread,
}: {
  needed: InputNeeded;
  /** The waiting node's name. */
  name: string;
  onOpenTerminal: () => void;
  /**
   * Another node than the one read waits (the Réponse's recipient): its thread, where the line
   * says what for and opens its terminal. Absent: the node read waits.
   */
  onShowThread?: () => void;
}) {
  const { lead, detail } = inputNeededText(needed, name);
  const code = needed.kind === "permission";
  return (
    <div className="chat-input-needed" data-kind={needed.kind} role="status" data-testid="chat-input-needed">
      <Hand size={16} strokeWidth={1.5} aria-hidden className="chat-input-needed__icon" />
      <p className="chat-input-needed__text">
        <strong>{lead}</strong>
        {detail && (
          <>
            {" · "}
            {code ? (
              <>
                to run <code>{needed.action}</code>
              </>
            ) : (
              detail
            )}
          </>
        )}
      </p>
      {onShowThread && needed.kind !== "question" && (
        <Button size="sm" onClick={onShowThread} data-testid="chat-input-needed-thread">
          Show its thread
        </Button>
      )}
      {!onShowThread && inTerminalOnly(needed) && (
        <Button size="sm" icon={SquareTerminal} onClick={onOpenTerminal} data-testid="chat-input-needed-terminal">
          Open the terminal
        </Button>
      )}
    </div>
  );
}
