import { describe, expect, it } from "vitest";
import { ApiError } from "../../shared/http/client";
import { lossConsequence, lossCounts, lossesOf, reasonText, repoName, workNotRetainedOf, type RunLoss } from "./retainedWork";

const repo = (over: Partial<RunLoss["repos"][number]> = {}) => ({
  repo: "/home/me/pdo",
  reason: "not_integrated",
  commits: [],
  files: [],
  ...over,
});

describe("the Travail retenu as the UI reads it", () => {
  it("reads the runs of a refusal, dropping the malformed entries", () => {
    expect(
      lossesOf({
        runs: [
          { run_id: "r1", repos: [repo({ commits: [{ sha: "abc", subject: "s" }] }), { nope: true }] },
          { run_id: 3, repos: [] },
          { run_id: "r2", repos: [] },
        ],
      }),
    ).toEqual([{ run_id: "r1", repos: [repo({ commits: [{ sha: "abc", subject: "s" }] })] }]);
    expect(lossesOf(null)).toEqual([]);
  });

  it("tells a work_not_retained refusal from any other failure", () => {
    const body = { error: "work_not_retained", runs: [{ run_id: "r1", repos: [repo({ files: ["a"] })] }] };
    expect(workNotRetainedOf(new ApiError("x", { status: 409, body }))).toEqual(body.runs);
    expect(workNotRetainedOf(new ApiError("x", { status: 409, body: { error: "busy" } }))).toBeNull();
    expect(workNotRetainedOf(new ApiError("x", { status: 500, body }))).toBeNull();
    expect(workNotRetainedOf(new Error("x"))).toBeNull();
  });

  it("counts a commit two Runs of a family hold once", () => {
    const shared = { sha: "9c0d2e7", subject: "fix" };
    const losses: RunLoss[] = [
      { run_id: "parent", repos: [repo({ commits: [shared] })] },
      { run_id: "child", repos: [repo({ commits: [shared, { sha: "41aa8b0", subject: "t" }], files: ["a", "b"] })] },
    ];
    expect(lossCounts(losses)).toEqual({ commits: 2, files: 2, uncheckedClones: 0, unreadable: 0 });
    expect(lossConsequence(losses)).toBe("Loses 2 commits, 2 files");
  });

  it("says each reason for a person", () => {
    expect(reasonText(repo())).toBe("not merged, no other branch holds its head");
    expect(reasonText(repo({ detail: "Could not refresh from the remote (offline). This repository was never fetched." }))).toBe(
      "not merged, no other branch holds its head. Could not refresh from the remote (offline). This repository was never fetched.",
    );
    expect(reasonText(repo({ reason: "uncommitted" }))).toBe("files not committed");
    expect(reasonText(repo({ reason: "unreadable", detail: "fork point unknown" }))).toBe("git could not tell: fork point unknown");
    expect(reasonText(repo({ reason: "runner_unreachable", runner: "aws-1" }))).toBe(
      "Runner aws-1 did not answer: its clone could not be checked.",
    );
    expect(reasonText(repo({ reason: "set_aside" }))).toBe("set aside: only its resume point holds this work");
    expect(lossConsequence([{ run_id: "r", repos: [repo({ reason: "unreadable" })] }])).toBe("Loses an unreadable repository");
  });

  it("names a repository by its last path segment", () => {
    expect(repoName("/home/me/pdo/")).toBe("pdo");
    expect(repoName("pdo")).toBe("pdo");
  });
});
