import type { NodeStatus } from "../../../shared/generated/NodeStatus";
import { Section } from "../../../shared/ui/kit";
import type { NodePrompt } from "../../store/useNodePrompt";

/** The node's initial prompt, folded at first. */
export default function PromptSection({
  prompt,
  status,
  isArchived,
}: {
  prompt: NodePrompt;
  status: NodeStatus;
  isArchived?: boolean;
}) {
  const note = isArchived
    ? "Not preserved"
    : status === "pending"
      ? "After the node starts"
      : prompt.missing
        ? "No prompt"
        : "Loading…";
  return (
    <div data-testid="prompt-section">
      <Section title="Prompt" closed flush>
        <pre className="prompt-block ri-code">
          {prompt.text ?? (
            <span className="text-text-3">
              {note}
            </span>
          )}
        </pre>
      </Section>
    </div>
  );
}
