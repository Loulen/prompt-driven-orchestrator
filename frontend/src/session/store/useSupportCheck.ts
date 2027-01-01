import { useEffect, useState } from "react";
import type { AgentChoice } from "../../shared/generated/AgentChoice";
import type { CheckSupportResponse } from "../../shared/generated/CheckSupportResponse";
import { checkSupportAgent } from "../api/support";

/** How often a refused choice is checked again: it opens once a Runner is back. */
export const RECHECK_MS = 5_000;

const UNKNOWN: CheckSupportResponse = { runner: null, refusal: null };

/**
 * Whether an agent on `choice` would open now, and on which Runner, asked as
 * the window opens and at each change of choice; a refused one is asked again
 * every {@link RECHECK_MS}. Not answered yet, or a daemon that cannot say:
 * neither a Runner nor a refusal, and opening tells.
 */
export function useSupportCheck(choice: AgentChoice | null): CheckSupportResponse {
  const key = choice ? JSON.stringify(choice) : null;
  const [known, setKnown] = useState<{ key: string; answer: CheckSupportResponse } | null>(null);
  useEffect(() => {
    if (key === null) return;
    let alive = true;
    let timer = 0;
    const check = async () => {
      const answer = await checkSupportAgent(JSON.parse(key) as AgentChoice).catch(() => null);
      if (!alive) return;
      // A daemon that went silent keeps what it last said of this choice.
      if (answer) setKnown({ key, answer });
      if (!answer || answer.refusal) timer = window.setTimeout(() => void check(), RECHECK_MS);
    };
    void check();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [key]);
  return known !== null && known.key === key ? known.answer : UNKNOWN;
}
