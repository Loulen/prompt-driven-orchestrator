import { Inbox } from "lucide-react";
import { EmptyState, Section } from "../../../shared/ui/kit";
import type { PortDef } from "../../../shared/generated/PortDef";
import { derivePooledInputs, type PooledInputSource } from "../../../lib/derivePooledInputs";
import { inputsThatMayMiss, isRequired, withRequired } from "../../model/missingInput";
import type { EditorNodeDef, EditorPipelineDef } from "../../model/pipeline";
import PooledInputRow from "../PooledInputRow";

/**
 * The inputs of a node, emergent (#149): derived from its incoming edges, the
 * same-named ones pooled into one list. The one thing the node says of an input is
 * what it does when that input never comes, asked only where it changes something.
 */
export default function InputsSection({
  pipeline,
  node,
  highlightedPort,
  onDeleteSource,
  onChange,
}: {
  pipeline: EditorPipelineDef;
  node: EditorNodeDef;
  highlightedPort?: string | null;
  /** Absent: the sources are read, not deleted. */
  onDeleteSource?: (source: PooledInputSource) => void;
  /** What the node declares about its inputs. Absent: read-only. */
  onChange?: (inputs: PortDef[]) => void;
}) {
  const inputs = derivePooledInputs(pipeline, node.id);
  const order = inputs.map((input) => input.name);
  const mayMiss = inputsThatMayMiss(pipeline, node.id);
  return (
    <Section title="Inputs" count={inputs.length} flush>
      {inputs.length === 0 ? (
        <div title="Wire an output into this node to create one">
          <EmptyState icon={Inbox} layout="row">
            Not wired
          </EmptyState>
        </div>
      ) : (
        inputs.map((input, i) => {
          const required = isRequired(node.inputs, input.name);
          return (
            <PooledInputRow
              key={input.name}
              input={input}
              highlighted={highlightedPort === input.name}
              isLast={i === inputs.length - 1}
              onDeleteSource={onDeleteSource}
              ifMissing={
                required || mayMiss.has(input.name)
                  ? {
                      choice: required ? "skip" : "start",
                      onChange: onChange && ((choice) => onChange(withRequired(node.inputs, input.name, choice === "skip", order))),
                    }
                  : undefined
              }
            />
          );
        })
      )}
    </Section>
  );
}
