/**
 * « Out of laps » in the panel of a bounded loop: what comes next when its laps
 * run out. It reads and writes the loop's « limit reached » edge, the one the
 * handle of its frame draws.
 */
import { Field, Select, type SelectOption } from "../../shared/ui/kit";
import type { EditorPipelineDef } from "../model/pipeline";
import { outOfLapsChoices, outOfLapsTarget } from "../model/outOfLaps";
import { useEditStore } from "../store/editStore";

/** No edge: the Run waits for the person. No node has an empty id. */
const WAIT = "";

export default function OutOfLapsField({ pipeline, regionId }: { pipeline: EditorPipelineDef; regionId: string }) {
  const setOutOfLaps = useEditStore((s) => s.setOutOfLaps);
  const choices = outOfLapsChoices(pipeline, regionId);
  const isTwin = (name: string) => choices.filter((c) => c.name === name).length > 1;
  const options: SelectOption[] = [
    { value: WAIT, label: "Wait for me" },
    ...choices.map(({ target, name, refused }) => ({
      value: target,
      label: `Go to ${name}`,
      hint: isTwin(name) ? target : undefined,
      disabled: refused !== null,
      title: refused ?? undefined,
    })),
  ];
  return (
    <Field label="Out of laps" help="When laps run out: what comes next if the loop asks for one more lap and has none left">
      <Select
        label="Out of laps"
        value={outOfLapsTarget(pipeline, regionId) ?? WAIT}
        options={options}
        onChange={(target) => setOutOfLaps(regionId, target === WAIT ? null : target)}
      />
    </Field>
  );
}
