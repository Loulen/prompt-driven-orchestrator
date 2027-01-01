// The caller's Agent de support as the daemon answers it, in each place it can
// be: what the tests of its surfaces start from.

import type { SupportStatusResponse } from "../../shared/generated/SupportStatusResponse";

/** None is open. */
export const noSupportAgent: SupportStatusResponse = {
  session: "pdo-support-operator",
  alive: false,
  phase: null,
  run_id: null,
  terminal: null,
  runner: null,
  runners_provided: false,
  set_aside: null,
  agent: null,
  last_choice: null,
  last_question: null,
  last_input_at: null,
  last_output_at: null,
  still_there: null,
};

/** One that answers, on this machine. */
export const liveSupportAgent: SupportStatusResponse = {
  ...noSupportAgent,
  alive: true,
  phase: "ready",
  run_id: "20270101-run",
  terminal: "pdo-20270101-run-__session__-iter-1",
  agent: {
    choice: { mode: "profile", profile_id: "default" },
    label: "Default",
    harness: "claude",
    model: "opus",
    effort: null,
    opened_at: "",
  },
};

/** One the Runner aws-1 prepares. */
export const preparingSupportAgent: SupportStatusResponse = {
  ...liveSupportAgent,
  phase: "preparing",
  runner: "aws-1",
  runners_provided: true,
  last_question: "Which Runs are in progress?",
};

/** One set aside after 30 min without a question, on the Runner aws-1. */
export const asideSupportAgent: SupportStatusResponse = {
  ...preparingSupportAgent,
  phase: "set_aside",
  set_aside: { idle_secs: 1800, resuming: false, refusal: null },
};
