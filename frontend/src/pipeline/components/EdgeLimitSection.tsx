// What the Conditions section of the edge detail panel says of a « limit reached »
// edge: it takes no condition. One written by hand all the same, which the daemon
// refuses, is shown as written and can be removed.
import { TimerOff } from "lucide-react";
import { Section } from "../../shared/ui/kit";
import type { EdgeDef } from "../../shared/generated/EdgeDef";
import { KeptCondition } from "./EdgeWhenControls";

export function LimitSection({ edge, onRemoveCondition }: { edge: EdgeDef; onRemoveCondition: () => void }) {
  const refused = edge.when != null ? `when: ${JSON.stringify(edge.when)}` : edge.else === true ? "else: true" : null;
  return (
    <Section title="Conditions" flush>
      <div className="ei-limit" data-testid="limit-note">
        <TimerOff size={14} strokeWidth={1.5} aria-hidden />
        <span>
          Limit reached: followed when the loop asks for one more lap and has none left. It takes no condition.
        </span>
      </div>
      {refused && <KeptCondition text={refused} onDelete={onRemoveCondition} />}
    </Section>
  );
}
