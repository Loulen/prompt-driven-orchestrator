/**
 * CORE-366: a native question in the Mode Conversation is a card — options as
 * chips (one, or several), « Other » for one's own answer, « Submit answers »
 * greyed until each question has one; once answered (here or at the
 * terminal) it reads the answers; a question no wait of PDO holds sends the
 * reader to the terminal.
 */
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { NodeState } from "../../../../shared/generated/NodeState";
import type { QuestionEntry } from "../../../model/conversation";

const answerNativeQuestion = vi.fn();
vi.mock("../../../../session/api/sessions", () => ({
  answerNativeQuestion: (...args: unknown[]) => answerNativeQuestion(...args),
}));

const { default: QuestionCard, SENT_GRACE_MS } = await import("./QuestionCard");

const awaiting: Pick<NodeState, "status" | "iter" | "awaiting" | "set_aside"> = {
  status: "awaiting_user",
  iter: 1,
  awaiting: { cause: "declared", message: "Which entries?", since: "2026-11-30T10:00:00Z" },
};

function entry(overrides: Partial<QuestionEntry> = {}, answers?: string[]): QuestionEntry {
  return {
    kind: "tool",
    index: 7,
    name: "AskUserQuestion",
    summary: "",
    status: "pending",
    question: {
      questions: [
        {
          header: "Thread",
          question: "Which entries should the thread show?",
          multi_select: true,
          options: [
            { label: "Messages", description: "" },
            { label: "Tool activity", description: "" },
            { label: "PDO runtime lines", description: "" },
          ],
        },
        {
          header: "Order",
          question: "Default order?",
          multi_select: false,
          options: [
            { label: "Oldest first", description: "Chronological" },
            { label: "Newest first", description: "" },
          ],
        },
      ],
      answers,
    },
    ...overrides,
  };
}

function card(props: { tool?: QuestionEntry; node?: typeof awaiting; live?: boolean; onOpenTerminal?: () => void } = {}) {
  return render(
    <QuestionCard
      runId="run-1"
      nodeId="design"
      iter={1}
      live={props.live ?? true}
      node={props.node ?? awaiting}
      tool={props.tool ?? entry()}
      onOpenTerminal={props.onOpenTerminal}
    />,
  );
}

beforeEach(() => {
  answerNativeQuestion.mockReset();
  answerNativeQuestion.mockResolvedValue({ ok: true, iter: 1, index: 7 });
});

describe("QuestionCard", () => {
  it("lists every question with its options, Submit greyed until each has an answer", async () => {
    card();
    expect(screen.getByText("Your input needed")).toBeInTheDocument();
    expect(screen.getByText("Thread ·")).toBeInTheDocument();
    expect(screen.getByText("Default order?")).toBeInTheDocument();
    expect(screen.getByText("Chronological")).toBeInTheDocument();
    expect(screen.getAllByPlaceholderText("Other, or add a note…")).toHaveLength(2);
    const submit = screen.getByTestId("question-submit");
    expect(submit).toHaveAttribute("aria-disabled", "true");
    // No hint until sent; the greyed Submit says why in its tooltip.
    expect(screen.queryByTestId("question-status")).toBeNull();

    await userEvent.click(screen.getByTestId("question-chip-0-0"));
    expect(submit).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(submit);
    expect(answerNativeQuestion).not.toHaveBeenCalled();
  });

  it("sends the options checked, several on a multiple choice, then says it was sent", async () => {
    card();
    await userEvent.click(screen.getByTestId("question-chip-0-0"));
    await userEvent.click(screen.getByTestId("question-chip-0-2"));
    await userEvent.click(screen.getByTestId("question-chip-1-0"));
    await userEvent.click(screen.getByTestId("question-chip-1-1"));
    expect(screen.getByTestId("question-chip-0-2")).toHaveAttribute("aria-checked", "true");
    expect(screen.getByTestId("question-chip-1-0")).toHaveAttribute("aria-checked", "false");

    await userEvent.click(screen.getByTestId("question-submit"));
    expect(answerNativeQuestion).toHaveBeenCalledWith("run-1", "design", {
      iter: 1,
      index: 7,
      answers: [{ choices: [0, 2] }, { choices: [1] }],
    });
    // Sent silently (CORE-488): the button locks, no « Sent » line.
    await waitFor(() => expect(screen.getByTestId("question-submit")).toHaveAttribute("aria-disabled", "true"));
    expect(screen.queryByText(/Sent —/)).toBeNull();
  });

  it("answers in « Other »: alone on a single choice, beside the options on a multiple one", async () => {
    card();
    await userEvent.click(screen.getByTestId("question-chip-1-0"));
    await userEvent.type(screen.getByTestId("question-other-1"), "Grouped by node");
    expect(screen.getByTestId("question-chip-1-0")).toHaveAttribute("aria-checked", "false");
    await userEvent.click(screen.getByTestId("question-chip-0-1"));
    await userEvent.type(screen.getByTestId("question-other-0"), "and costs");
    await userEvent.click(screen.getByTestId("question-submit"));
    expect(answerNativeQuestion).toHaveBeenCalledWith("run-1", "design", {
      iter: 1,
      index: 7,
      answers: [
        { choices: [1], other: "and costs" },
        { choices: [], other: "Grouped by node" },
      ],
    });
  });

  it("points at the terminal when a sent answer never reaches the Transcript", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const onOpenTerminal = vi.fn();
      card({ onOpenTerminal });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByTestId("question-chip-0-0"));
      await user.click(screen.getByTestId("question-chip-1-0"));
      await user.click(screen.getByTestId("question-submit"));
      await waitFor(() => expect(screen.getByTestId("question-submit")).toHaveAttribute("aria-disabled", "true"));
      expect(screen.queryByTestId("question-stale")).toBeNull();
      // The grace timer is armed by an effect of the sent render: flushed
      // first, so the clock never moves before it exists (a loaded machine).
      await act(async () => {});
      await act(async () => {
        vi.advanceTimersByTime(SENT_GRACE_MS);
      });
      await user.click(await screen.findByTestId("question-stale-terminal"));
      expect(onOpenTerminal).toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it("says a refusal and lets the reader try again", async () => {
    answerNativeQuestion.mockRejectedValueOnce(new Error("this question already has its answer; nothing typed"));
    card();
    await userEvent.click(screen.getByTestId("question-chip-0-0"));
    await userEvent.click(screen.getByTestId("question-chip-1-0"));
    await userEvent.click(screen.getByTestId("question-submit"));
    expect(await screen.findByRole("alert")).toHaveTextContent("already has its answer");
    expect(screen.getByTestId("question-submit")).not.toHaveAttribute("aria-disabled");
  });

  it("reads the answers once given, here or at the terminal", () => {
    card({ tool: entry({ status: "ok" }, ["Messages, PDO runtime lines", "Newest first"]) });
    expect(screen.queryByText("Your input needed")).not.toBeInTheDocument();
    expect(screen.queryByTestId("question-submit")).not.toBeInTheDocument();
    expect(screen.getByTestId("question-answer-0")).toHaveTextContent("Messages, PDO runtime lines");
    expect(screen.getByTestId("question-answer-1")).toHaveTextContent("Newest first");
  });

  it("sends a question no wait of PDO holds to the terminal", async () => {
    const onOpenTerminal = vi.fn();
    card({ node: { status: "running", iter: 1 }, onOpenTerminal });
    expect(screen.getByText("This question waits in the agent's terminal menu: answer it there.")).toBeInTheDocument();
    expect(screen.getByText("Messages · Tool activity · PDO runtime lines")).toBeInTheDocument();
    expect(screen.queryByTestId("question-submit")).not.toBeInTheDocument();
    await userEvent.click(screen.getByTestId("question-open-terminal"));
    expect(onOpenTerminal).toHaveBeenCalled();
  });

  // ADR-0133: no session to type the dialog's keys into; the Réponse box answers and resumes it.
  it("reads only on a node set aside, and points to the reply box", () => {
    card({ node: { ...awaiting, set_aside: true } });
    expect(screen.getByTestId("question-card")).toHaveAttribute("data-state", "set_aside");
    expect(screen.getByTestId("question-set-aside")).toHaveTextContent("Answer in the reply box below: the answer resumes the Run");
    expect(screen.getByText("Messages · Tool activity · PDO runtime lines")).toBeInTheDocument();
    expect(screen.queryByTestId("question-submit")).not.toBeInTheDocument();
    expect(screen.queryByTestId("question-chip-0-0")).not.toBeInTheDocument();
    expect(screen.queryByTestId("question-open-terminal")).not.toBeInTheDocument();
  });

  it("says a dialog closed without an answer", () => {
    card({ tool: entry({ status: "error" }) });
    expect(screen.getByText("Not answered")).toBeInTheDocument();
    card({ live: false });
    expect(screen.getAllByText("Not answered")).toHaveLength(2);
  });

  // CORE-542: the table an agent puts beside an option in the dialog is on screen here too.
  describe("an option's preview", () => {
    const table = "| Blank | Value | Source |\n|---|---|---|\n| checks | `npm test` | package.json |";
    function approval(status: QuestionEntry["status"] = "pending", answers?: string[]): QuestionEntry {
      return entry(
        {
          status,
          question: {
            questions: [
              {
                header: "Values",
                question: "Approve these values?",
                multi_select: false,
                options: [
                  { label: "Approve these values", description: "", preview: table },
                  { label: "Change a value", description: "" },
                ],
              },
            ],
            answers,
          },
        },
        answers,
      );
    }

    it("shows the first option's preview as a table, and the picked option's once one is picked", async () => {
      card({ tool: approval() });
      const preview = screen.getByTestId("question-preview-0");
      expect(preview.querySelector("table")).not.toBeNull();
      expect(preview).toHaveTextContent("npm test");
      await userEvent.click(screen.getByTestId("question-chip-0-1"));
      expect(screen.queryByTestId("question-preview-0")).not.toBeInTheDocument();
      await userEvent.click(screen.getByTestId("question-chip-0-0"));
      expect(screen.getByTestId("question-preview-0")).toHaveTextContent("package.json");
    });

    it("offers no « Other » beside a preview, as the dialog has no field for it, and sends the option", async () => {
      card({ tool: approval() });
      expect(screen.queryByTestId("question-other-0")).not.toBeInTheDocument();
      expect(screen.getByTestId("question-no-other-0")).toHaveTextContent("terminal");
      await userEvent.click(screen.getByTestId("question-chip-0-0"));
      expect(screen.getByTestId("question-submit")).not.toHaveAttribute("aria-disabled", "true");
    });

    it("shows it on a question waiting in the terminal, and on the option answered", () => {
      card({ tool: approval(), node: { status: "running", iter: 1 } });
      expect(screen.getByTestId("question-preview-0")).toHaveTextContent("npm test");
      card({ tool: approval("ok", ["Approve these values"]) });
      expect(screen.getAllByTestId("question-preview-0")).toHaveLength(2);
    });

    it("shows none for an answer with no preview, nor on a question without one", () => {
      card({ tool: approval("ok", ["Change a value"]) });
      expect(screen.queryByTestId("question-preview-0")).not.toBeInTheDocument();
      card();
      expect(screen.queryByTestId("question-preview-0")).not.toBeInTheDocument();
    });
  });
});
