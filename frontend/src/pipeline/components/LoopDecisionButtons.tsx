/**
 * What a person does of a bounded loop: give it laps, send the Run past it,
 * cancel the Run. One component for its banner, its frame on the canvas and its
 * panel, so the three read and behave the same. Words alone, no icon: the three
 * fit the frame of a loop of one column.
 */
import { useState } from "react";
import { createPortal } from "react-dom";
import { ChevronDown } from "lucide-react";
import CancelRunDialog from "../../run/components/CancelRunDialog";
import { forceRoute } from "../../run/api/commands";
import { alreadyRanOf } from "../../run/model/lateRoute";
import { progressOf } from "../../run/model/cancelRun";
import { useWhyNotOnRun } from "../../run/store/gestureRightsStore";
import type { RunState } from "../../shared/generated/RunState";
import { Button, Menu, usePending } from "../../shared/ui/kit";
import { showToast, toast } from "../../shared/ui/toast";
import { CLOSED_LOOP, nodeNamed, routeOutcome, routeTooLate, type LoopDecision, type LoopExit } from "../model/loopDecision";
import AddLapsDialog from "./AddLapsDialog";
import "./inspect.css";

interface Props {
  run: RunState;
  loop: LoopDecision;
}

/**
 * A dialog opened from the canvas or the panel: at the page's root, out of the
 * canvas's zoom and of a followed Run's locked fields, its events kept from the
 * node card React would hand them to.
 */
function AtRoot({ children }: { children: React.ReactNode }) {
  const keep = (e: React.SyntheticEvent) => e.stopPropagation();
  return createPortal(
    <div className="contents" onClick={keep} onDoubleClick={keep} onPointerDown={keep} onMouseDown={keep} onKeyDown={keep} onContextMenu={keep}>
      {children}
    </div>,
    document.body,
  );
}

const namesOf = (run: RunState) => (id: string) => nodeNamed(id, null, run);

/** « Add laps… », greyed on a loop closed by hand. */
export function AddLapsButton({ run, loop, primary }: Props & { primary?: boolean }) {
  const [open, setOpen] = useState(false);
  const refused = useWhyNotOnRun(run.run_id)("bump_region");
  return (
    <>
      <Button
        size="sm"
        tone={primary ? "primary" : "default"}
        disabledReason={loop.closed ? CLOSED_LOOP : refused}
        onClick={() => setOpen(true)}
        data-testid="loop-add-laps"
      >
        Add laps…
      </Button>
      {open && (
        <AtRoot>
          <AddLapsDialog runId={run.run_id} loop={loop} nameOf={namesOf(run)} onClose={() => setOpen(false)} />
        </AtRoot>
      )}
    </>
  );
}

/** « Continue to <exit> », or a menu when the loop has several; nothing when it has none. */
function ContinueButton({ run, loop }: Props) {
  const refused = useWhyNotOnRun(run.run_id)("force_route");
  const route = usePending();
  const follow = (exit: LoopExit) =>
    void route
      .run(async () => {
        const { text, kind } = routeOutcome(await forceRoute(run.run_id, loop.regionId, exit.target), exit, namesOf(run));
        toast(text, kind);
      })
      // The request names any other failure (« Continuing the run failed »).
      .catch((error: unknown) => {
        const ran = alreadyRanOf(error);
        if (ran) showToast({ kind: "error", message: routeTooLate(ran, exit, namesOf(run)), wrap: true });
      });
  const button = {
    size: "sm",
    disabledReason: refused,
    pending: route.pending && "Continuing…",
    "data-testid": "loop-continue",
  } as const;
  if (loop.exits.length === 0) return null;
  if (loop.exits.length === 1) {
    const [exit] = loop.exits;
    return (
      <Button {...button} className="loop-decision__continue" title={`Continue to ${exit.name}`} onClick={() => follow(exit)}>
        <span className="loop-decision__exit">Continue to {exit.name}</span>
      </Button>
    );
  }
  return (
    <Menu
      label="Continue to"
      entries={loop.exits.map((exit) => ({ label: exit.name, onSelect: () => follow(exit) }))}
      trigger={({ open, toggle }) => (
        <Button {...button} aria-haspopup="menu" aria-expanded={open} onClick={toggle}>
          Continue to
          <ChevronDown size={12} strokeWidth={1.5} aria-hidden />
        </Button>
      )}
    />
  );
}

function CancelRunButton({ run }: { run: RunState }) {
  const [open, setOpen] = useState(false);
  const refused = useWhyNotOnRun(run.run_id)("cancel_run");
  return (
    <>
      <Button size="sm" tone="ghost" disabledReason={refused} onClick={() => setOpen(true)} data-testid="loop-cancel-run">
        Cancel run
      </Button>
      {open && (
        <AtRoot>
          <CancelRunDialog runId={run.run_id} status={run.status} nodes={progressOf(run)} onClose={() => setOpen(false)} />
        </AtRoot>
      )}
    </>
  );
}

export default function LoopDecisionButtons({ run, loop }: Props) {
  return (
    <span className="loop-decision" data-testid="loop-decision">
      <AddLapsButton run={run} loop={loop} primary />
      <ContinueButton run={run} loop={loop} />
      <CancelRunButton run={run} />
    </span>
  );
}
