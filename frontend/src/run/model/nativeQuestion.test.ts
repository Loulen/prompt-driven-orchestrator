import { describe, expect, it } from "vitest";
import type { NativeQuestionItem } from "../../shared/generated/NativeQuestionItem";
import {
  answeredPreview,
  clickOption,
  nativeAnswers,
  NO_PICK,
  questionCardState,
  shownPreview,
  takesOwnAnswer,
  typeOther,
} from "./nativeQuestion";

const single: NativeQuestionItem = {
  header: "Layout",
  question: "Which layout?",
  multi_select: false,
  options: [
    { label: "A", description: "a" },
    { label: "B", description: "" },
  ],
};
const multi: NativeQuestionItem = { ...single, question: "Which entries?", multi_select: true };

describe("questionCardState (CORE-366)", () => {
  const awaiting = { status: "awaiting_user" as const, iter: 2, awaiting: { cause: "declared", since: "" } };
  const pending = { status: "pending" as const, answered: false };

  it("answers in the card only while PDO's hook holds the wait on the live iteration", () => {
    expect(questionCardState(pending, awaiting, 2, true)).toBe("open");
    expect(questionCardState(pending, { ...awaiting, awaiting: undefined }, 2, true)).toBe("open");
    expect(questionCardState(pending, { status: "running", iter: 2 }, 2, true)).toBe("terminal");
    expect(questionCardState(pending, { ...awaiting, awaiting: { cause: "turn_ended", since: "" } }, 2, true)).toBe(
      "terminal",
    );
  });

  it("stays open under the wait for a secret, which its hook leaves in place", () => {
    const awaiting = { cause: "secret_requested", since: "", secret: "DEMO" };
    expect(questionCardState(pending, { status: "awaiting_user", iter: 2, awaiting }, 2, true)).toBe("open");
  });

  it("reads the answers, given here or at the terminal, and a dialog closed without one", () => {
    expect(questionCardState({ status: "ok", answered: true }, awaiting, 2, true)).toBe("answered");
    // ADR-0133: a session stopped with its Run set aside takes no keys.
    expect(questionCardState(pending, { ...awaiting, set_aside: true }, 2, true)).toBe("set_aside");
    expect(questionCardState(pending, { ...awaiting, set_aside: true }, 1, true)).toBe("closed");
    expect(questionCardState({ status: "ok", answered: true }, { ...awaiting, set_aside: true }, 2, true)).toBe("answered");
    expect(questionCardState({ status: "error", answered: false }, awaiting, 2, true)).toBe("closed");
    expect(questionCardState(pending, awaiting, 1, false)).toBe("closed");
    expect(questionCardState(pending, awaiting, 1, true)).toBe("closed");
    expect(questionCardState(pending, undefined, 2, true)).toBe("closed");
  });
});

describe("a person's picks", () => {
  it("takes one option on a single choice, toggles them on a multiple one", () => {
    expect(clickOption(single, { choices: [0], other: "mine" }, 1)).toEqual({ choices: [1], other: "" });
    const one = clickOption(multi, NO_PICK, 1);
    expect(clickOption(multi, one, 0)).toEqual({ choices: [0, 1], other: "" });
    expect(clickOption(multi, { choices: [0, 1], other: "x" }, 0)).toEqual({ choices: [1], other: "x" });
  });

  it("lets « Other » replace the option of a single choice, add to a multiple one", () => {
    expect(typeOther(single, { choices: [0], other: "" }, "mine")).toEqual({ choices: [], other: "mine" });
    expect(typeOther(multi, { choices: [0], other: "" }, "and this")).toEqual({ choices: [0], other: "and this" });
  });

  it("sends one answer per question once each has one", () => {
    expect(nativeAnswers([single, multi], [{ choices: [1], other: "" }, NO_PICK])).toBeNull();
    expect(nativeAnswers([single, multi], [{ choices: [1], other: "  " }, { choices: [], other: " note " }])).toEqual([
      { choices: [1] },
      { choices: [], other: "note" },
    ]);
  });
});

describe("the preview of an option (CORE-542)", () => {
  const table = "| Blank | Value |\n|---|---|\n| checks | `npm test` |";
  const approval: NativeQuestionItem = {
    header: "Values",
    question: "Approve these values?",
    multi_select: false,
    options: [
      { label: "Approve these values", description: "", preview: table },
      { label: "Change a value", description: "" },
    ],
  };

  it("shows the first option's preview until an option is picked, then the picked option's", () => {
    expect(shownPreview(approval)).toBe(table);
    // As the dialog, focused on its first option: nothing beside it.
    expect(shownPreview({ ...approval, options: [...approval.options].reverse() })).toBeNull();
    expect(shownPreview(approval, 0)).toBe(table);
    expect(shownPreview(approval, 1)).toBeNull();
    expect(shownPreview(single)).toBeNull();
  });

  it("takes no answer of one's own on a single choice with previews, as the dialog has no field for it", () => {
    expect(takesOwnAnswer(approval)).toBe(false);
    expect(takesOwnAnswer(single)).toBe(true);
    expect(takesOwnAnswer({ ...approval, multi_select: true })).toBe(true);
  });

  it("shows, once answered, the preview of the option answered", () => {
    expect(answeredPreview(approval, "Approve these values")).toBe(table);
    expect(answeredPreview(approval, "Change a value")).toBeNull();
    expect(answeredPreview(approval, "my own answer")).toBeNull();
    expect(answeredPreview(approval, undefined)).toBeNull();
  });
});
