import { useEffect, useId, useState } from "react";
import { CircleCheck, Loader2 } from "lucide-react";
import { ConfirmDialog, TextInput } from "../../shared/ui/kit";
import type { CascadeImpact } from "../model/runTree";
import { checkArchive } from "../api/commands";
import { lossConsequence, type RunLoss } from "../model/retainedWork";
import UnretainedWork from "./UnretainedWork";

interface Props {
  runId: string;
  /**
   * The archive itself, forced when its work is known not retained: the
   * dialog closes as it is sent; the archive goes on in the status bar and on
   * the Run's row, its failure in a toast.
   */
  onConfirm: (force: boolean) => Promise<unknown>;
  onCancel: () => void;
  isLive?: boolean;
  /** #815 — what the daemon's cascade drags along (finished children archived
   *  too; live children make the daemon refuse). Absent = childless. */
  cascade?: CascadeImpact;
  /** The refusal the archive got at send (the state changed since the dry
   *  run): the dialog reopens on it, without checking again. */
  refused?: RunLoss[];
  /** A Run's name, for the list of what would be lost. */
  nameOf?: (runId: string) => string | undefined;
}

/** Where the check of its work stands (the dry run sent as the dialog opens). */
type Verdict =
  | { at: "checking" }
  | { at: "retained" }
  | { at: "lost"; losses: RunLoss[] }
  | { at: "unchecked"; message: string };

/** The dry run as the dialog opens, or the refusal it reopens on. */
function useVerdict(runId: string, refused: RunLoss[] | undefined): Verdict {
  const [verdict, setVerdict] = useState<Verdict>(
    refused && refused.length > 0 ? { at: "lost", losses: refused } : { at: "checking" },
  );
  const reopened = refused !== undefined && refused.length > 0;
  useEffect(() => {
    if (reopened) return;
    let alive = true;
    checkArchive(runId).then(
      (v) => {
        if (alive) setVerdict(v.retained ? { at: "retained" } : { at: "lost", losses: v.losses });
      },
      (error: unknown) => {
        if (alive) setVerdict({ at: "unchecked", message: error instanceof Error ? error.message : String(error) });
      },
    );
    return () => {
      alive = false;
    };
  }, [runId, reopened]);
  return verdict;
}

/** The check's line under the target, for every verdict but « lost ». */
function VerdictLine({ verdict }: { verdict: Verdict }) {
  if (verdict.at === "checking")
    return (
      <p className="d-confirm__line flex items-center gap-2 text-text-3" data-testid="cleanup-checking">
        <Loader2 size={12} className="shrink-0 animate-spin" aria-hidden />
        Checking that its work is kept elsewhere…
      </p>
    );
  if (verdict.at === "retained")
    return (
      <p className="d-confirm__line flex items-center gap-2 text-st-done" data-testid="cleanup-retained">
        <CircleCheck size={12} className="shrink-0" aria-hidden />
        Its work is kept: no commit nor file only it holds.
      </p>
    );
  if (verdict.at === "unchecked")
    return (
      <p className="d-confirm__line text-text-3" data-testid="cleanup-unchecked">
        Could not check its work ({verdict.message}). The archive checks it again.
      </p>
    );
  return null;
}

/** The cascade sentence for the dialog body, or null when there is nothing to say. */
function cascadeCopy(cascade: CascadeImpact | undefined): string | null {
  if (!cascade || (cascade.finished === 0 && cascade.live === 0)) return null;
  const parts: string[] = [];
  if (cascade.finished > 0) {
    parts.push(
      `${cascade.finished} finished child run${cascade.finished === 1 ? "" : "s"} will be archived with it.`,
    );
  }
  if (cascade.live > 0) {
    parts.push(
      `${cascade.live} child run${cascade.live === 1 ? " is" : "s are"} still live: the daemon will refuse until ${cascade.live === 1 ? "it is" : "they are"} stopped.`,
    );
  }
  return parts.join(" ");
}

/**
 * The confirmation of a Run's archive, on the kit's `ConfirmDialog`, closed as
 * it is sent (`closeOnConfirm`, CORE-378): the archive does not block, the
 * status bar counts it, the row waits, a failure is toasted with the daemon's
 * message. A live Run asks for its id's 7-hex suffix first, so the user
 * proves they archive the Run they think they do. As it opens, it checks
 * (dry run) that the work of the Run and its cascade is retained: the Archive
 * button waits for the verdict; a work not retained is listed, by Run and by
 * repository, and the button turns « Archive anyway » (a forced archive).
 * #315/ADR-0020: completed
 * outputs are kept on archive, so the copy never claims they are lost.
 */
export default function CleanupConfirmModal({
  runId,
  onConfirm,
  onCancel,
  isLive = false,
  cascade,
  refused,
  nameOf = () => undefined,
}: Props) {
  const cascadeText = cascadeCopy(cascade);
  const verdict = useVerdict(runId, refused);
  const lost = verdict.at === "lost" ? verdict.losses : null;
  const family = lost !== null && lost.some((l) => l.run_id !== runId);
  const shortId = runId.slice(-7);
  const [confirmText, setConfirmText] = useState("");
  const inputId = useId();
  const canConfirm = !isLive || confirmText.trim() === shortId;

  return (
    <ConfirmDialog
      title={
        lost ? "Archive this run and lose its work?" : isLive ? "Archive this run before it completes?" : "Archive this run?"
      }
      consequence={
        lost ? lossConsequence(lost) : isLive ? "Kills its active sessions" : "Removes its worktrees, keeps its outputs"
      }
      target={runId}
      actionLabel={lost ? "Archive anyway" : "Archive"}
      pendingLabel="Archiving…"
      failedTitle="Archiving failed"
      danger
      closeOnConfirm
      confirmDisabled={!canConfirm || verdict.at === "checking"}
      onConfirm={() => onConfirm(lost !== null)}
      onClose={onCancel}
      data-testid="cleanup-confirm-modal"
      confirmTestId="cleanup-confirm-button"
    >
      {cascadeText && (
        <p className="d-confirm__line" data-testid="cleanup-cascade">
          {cascadeText}
        </p>
      )}
      <VerdictLine verdict={verdict} />
      {lost && (
        <>
          <p className="d-confirm__line" data-testid="cleanup-lost-intro">
            {family
              ? "A child run holds work no other branch keeps. Archiving deletes it for the whole family:"
              : "No other branch keeps this work. Archiving deletes it:"}
          </p>
          <UnretainedWork losses={lost} roots={[runId]} nameOf={nameOf} />
          <p className="d-confirm__line" data-testid="cleanup-remedy">
            To keep it, merge or push its branch first, then archive.
          </p>
        </>
      )}
      {isLive && (
        <>
          <label className="d-confirm__hint" htmlFor={inputId}>
            Type <code className="d-code">{shortId}</code> to confirm
          </label>
          <TextInput
            id={inputId}
            mono
            placeholder={shortId}
            value={confirmText}
            onChange={(e) => setConfirmText(e.target.value)}
            data-testid="cleanup-confirm-input"
            data-autofocus=""
            autoComplete="off"
            spellCheck={false}
          />
        </>
      )}
    </ConfirmDialog>
  );
}
