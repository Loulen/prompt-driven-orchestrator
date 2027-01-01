import type { ReactNode } from "react";
import { LoaderCircle } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import "../../../run/components/inspector.css";

/**
 * The Agent de support before its terminal exists: where it is prepared, the
 * question it answers first, and a bar whose gestures work already.
 */
export default function SupportPreparing({
  runner,
  question,
  identity,
  endButton,
  minimize,
}: {
  /** The Runner that prepares it; `null` on this machine. */
  runner: string | null;
  question: string | null;
  identity: ReactNode;
  endButton: ReactNode;
  minimize: () => void;
}) {
  return (
    <div className="sa-prep" data-mode="dark" data-testid="support-agent-preparing">
      <div className="ri-term-bar">
        {identity}
        <span className="ri-term-bar__fill" />
        <span className="ri-term-bar__tools sa-prep__tools">
          <Button tone="ghost" size="sm" onClick={minimize} data-testid="support-agent-minimize">
            Minimize
          </Button>
          {endButton}
        </span>
      </div>
      <div className="sa-prep__body" role="status">
        <LoaderCircle size={20} strokeWidth={1.5} className="d-spin sa-prep__ring" aria-hidden />
        <p className="sa-prep__where">{runner ? `Preparing on ${runner}` : "Preparing"}</p>
        {question && (
          <p className="sa-prep__first">
            It answers first:
            <span className="sa-prep__question">{question}</span>
          </p>
        )}
      </div>
    </div>
  );
}
