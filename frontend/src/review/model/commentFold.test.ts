import { describe, expect, it } from "vitest";
import type { ReviewComment } from "../../shared/generated/ReviewComment";
import { foldChoice, isFolded } from "./commentStatus";

const open: ReviewComment = {
  id: "rc-001",
  excerpt: "",
  path: "a.ts",
  side: "new",
  line: 1,
  from_ref: "fork",
  to_ref: "tip",
  text: "x",
  author: "user",
  sent_at: "2026-01-01T00:00:00Z",
  status: "sent",
};
const resolved: ReviewComment = { ...open, status: "resolved", resolved_at: "2026-01-02T00:00:00Z" };

describe("isFolded: what the person chose holds until the comment is resolved or reopened", () => {
  it.each([
    ["an untouched open comment", undefined, open, false, false],
    ["an untouched resolved comment", undefined, resolved, false, true],
    ["an untouched outdated comment", undefined, open, true, true],
    ["a resolved comment the person unfolded", foldChoice(resolved, false), resolved, false, false],
    ["the same, outdated since", foldChoice(resolved, false), resolved, true, false],
    ["a comment resolved after the choice", foldChoice(open, false), resolved, false, true],
    ["a comment resolved again after the choice", foldChoice(resolved, false), { ...resolved, resolved_at: "2026-01-03T00:00:00Z" }, false, true],
    ["a resolved comment folded by hand, reopened", foldChoice(resolved, true), open, false, false],
    ["an open comment folded by hand", foldChoice(open, true), open, false, true],
  ])("%s", (_, choice, comment, outdated, folded) => {
    expect(isFolded(choice, comment, outdated)).toBe(folded);
  });
});
