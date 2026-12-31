import { useState } from "react";
import { bumpRegion } from "../../run/api/commands";
import { ConfirmDialog, Field, TextInput } from "../../shared/ui/kit";
import { toast } from "../../shared/ui/toast";
import { lapReached, lapsOutcome, lapsTyped, type LoopDecision } from "../model/loopDecision";

/** « 5 done, up to lap 6 »: where the laps typed lead, on a loop out of laps or at work. */
function reachText(loop: LoopDecision, laps: number | null): string {
  const now = loop.waiting ? `${loop.lap} done` : `On lap ${loop.lap}`;
  const reached = laps === null ? null : lapReached(loop, laps);
  return reached === null ? now : `${now}, up to lap ${reached}`;
}

/** « How many more laps? »: a whole number from 1, and the lap the loop may then reach. */
export default function AddLapsDialog({
  runId,
  loop,
  nameOf,
  onClose,
}: {
  runId: string;
  loop: LoopDecision;
  /** A node's name, for the notification. */
  nameOf: (nodeId: string) => string;
  onClose: () => void;
}) {
  const [text, setText] = useState("1");
  const laps = lapsTyped(text);
  return (
    <ConfirmDialog
      data-testid="add-laps-dialog"
      confirmTestId="add-laps-confirm"
      title="How many more laps?"
      actionLabel={laps === null ? "Add laps" : `Add ${laps} ${laps === 1 ? "lap" : "laps"}`}
      pendingLabel="Adding…"
      failedTitle="Adding laps failed"
      confirmDisabled={laps === null}
      onConfirm={async () => {
        if (laps === null) return;
        const { text: said, kind } = lapsOutcome(await bumpRegion(runId, loop.regionId, laps), loop, laps, nameOf);
        toast(said, kind);
      }}
      onClose={onClose}
    >
      <Field label="Laps to add" error={laps === null ? "A whole number, 1 or more" : null}>
        <TextInput
          type="number"
          min={1}
          step={1}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onFocus={(e) => e.target.select()}
          data-autofocus=""
          data-testid="add-laps-input"
        />
      </Field>
      <p className="d-confirm__line" data-testid="add-laps-reach">
        {reachText(loop, laps)}
      </p>
    </ConfirmDialog>
  );
}
