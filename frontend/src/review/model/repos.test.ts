import { describe, expect, it } from "vitest";
import { isMultiRepo, repoHint, repoName, repoOfValue, repoPosition, repoTitle, repoValue } from "./repos";
import { addDraft, draftsForPair, draftsToSend, toSendInputs } from "./drafts";
import { mergeEntries } from "./entries";
import type { ReviewComment } from "../../shared/generated/ReviewComment";

const REPOS = {
  repos: [
    { id: null, name: "core", role: "primary" as const, path: "/w/core", files: 4, comments: 0 },
    { id: "ext", name: "ext", role: "secondary" as const, path: "/w/ext", files: 7, comments: 2 },
  ],
  read_only: ["infra"],
};

describe("the repositories of a Review (CORE-384)", () => {
  it("needs a selector only with several writable repositories", () => {
    expect(isMultiRepo(REPOS)).toBe(true);
    expect(isMultiRepo({ repos: [REPOS.repos[0]], read_only: ["infra"] })).toBe(false);
    expect(isMultiRepo(null)).toBe(false);
  });

  it("describes each repository, its position and what is left out", () => {
    expect(repoHint(REPOS.repos[0])).toBe("primary · 4 files");
    expect(repoHint(REPOS.repos[1])).toBe("secondary · rw · 7 files · 2 comments");
    expect(repoPosition(REPOS, null)).toBe("1/2");
    expect(repoPosition(REPOS, "ext")).toBe("2/2");
    expect(repoTitle(REPOS)).toBe("Reviewed repository · 2 writable in this Run\nRead-only ones (infra) are not reviewed");
    expect(repoName(REPOS, null)).toBe("core");
    expect(repoName(REPOS, "ext")).toBe("ext");
    expect(repoOfValue(repoValue(null))).toBeNull();
    expect(repoOfValue(repoValue("ext"))).toBe("ext");
  });

  it("keeps a draft in its repository and sends it there", () => {
    const anchor = { path: "a.rs", side: "new" as const, line: 1 };
    const pair = { from: "fork", to: "worktree" };
    let drafts = addDraft([], anchor, pair, "primary");
    drafts = addDraft(drafts, anchor, { ...pair, repo: "ext" }, "secondary");
    expect(drafts[0].repo).toBeUndefined();
    expect(draftsForPair(drafts, pair).map((d) => d.text)).toEqual(["primary"]);
    expect(draftsForPair(drafts, { ...pair, repo: "ext" }).map((d) => d.text)).toEqual(["secondary"]);
    expect(toSendInputs(drafts).map((i) => i.repo)).toEqual([undefined, "ext"]);
  });

  it("sends the displayed pair's drafts and every draft of the other reviewed repositories", () => {
    const anchor = { path: "a.rs", side: "new" as const, line: 1 };
    const pair = { from: "upstream", to: "worktree" };
    let drafts = addDraft([], anchor, pair, "primary, this pair");
    drafts = addDraft(drafts, anchor, { from: "fork", to: "tip" }, "primary, another pair");
    drafts = addDraft(drafts, anchor, { from: "fork", to: "tip", repo: "ext" }, "secondary");
    drafts = addDraft(drafts, anchor, { from: "fork", to: "tip", repo: "gone" }, "no longer reviewed");
    const reviewed = [null, "ext"];
    expect(draftsToSend(drafts, pair, reviewed).map((d) => d.text)).toEqual(["primary, this pair", "secondary"]);
    expect(draftsToSend(drafts, { from: "fork", to: "tip", repo: "ext" }, reviewed).map((d) => d.text)).toEqual([
      "secondary",
      "primary, this pair",
      "primary, another pair",
    ]);
  });

  it("places on a pair only the comments of its repository", () => {
    const c = (id: string, repo?: string): ReviewComment => ({
      id,
      ...(repo ? { repo } : {}),
      path: "a.rs",
      side: "new",
      line: 1,
      from_ref: "fork",
      to_ref: "worktree",
      text: id,
      excerpt: "",
      author: "user",
      sent_at: "2026-11-30T00:00:00Z",
      status: "sent",
    });
    const comments = [c("rc-001"), c("rc-002", "ext")];
    const ids = (repo?: string) =>
      mergeEntries([], comments, { from: "fork", to: "worktree", repo }, ["a.rs"]).map((e) =>
        e.kind === "sent" ? e.comment.id : "",
      );
    expect(ids()).toEqual(["rc-001"]);
    expect(ids("ext")).toEqual(["rc-002"]);
  });
});
