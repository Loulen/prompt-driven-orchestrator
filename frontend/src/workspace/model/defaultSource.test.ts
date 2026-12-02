import { describe, it, expect } from "vitest";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";
import { pickDefaultBranch } from "./branchSelect";
import { defaultSourceRow, isDefaultSource } from "./defaultSource";
import { memberBranchOf } from "./project";
import { fixableBranches } from "./projectsSettings";

/** CORE-380: the default branche source, as the launch form and Settings read it. */

const ref = (name: string, kind: "local" | "remote" = "local"): BranchRef => ({
  name,
  kind,
  upstream: null,
  ahead: null,
  behind: null,
  head: false,
  last_commit_at: null,
  last_commit_subject: null,
});

const source = (name: string, kind: DefaultSource["kind"] = "remote"): DefaultSource => ({
  name,
  kind,
  local: null,
  ahead_of_local: null,
  last_commit_at: null,
  last_commit_subject: null,
});

describe("the seed of the branch field", () => {
  it("is the daemon's default branche source, even unlisted beside a local main", () => {
    expect(pickDefaultBranch([ref("main")], source("origin/main"))).toBe("origin/main");
    expect(pickDefaultBranch([ref("main")], source("main", "local_head"))).toBe("main");
  });

  it("falls back on the locality rule for a detached HEAD or an older daemon", () => {
    expect(pickDefaultBranch([ref("dev"), ref("main")], source("HEAD", "local_head"))).toBe("main");
    expect(pickDefaultBranch([ref("dev"), ref("main")], undefined)).toBe("main");
  });
});

describe("the default row of the quick pick", () => {
  it("is the listed branch when listed, else a remote row; none for a detached HEAD", () => {
    const listed = ref("origin/develop", "remote");
    expect(defaultSourceRow([listed], source("origin/develop"))).toBe(listed);
    expect(defaultSourceRow([ref("main")], source("origin/main"))).toMatchObject({
      name: "origin/main",
      kind: "remote",
    });
    // Unlisted, it still shows its tip's age and subject, like any row.
    const dated = { ...source("origin/main"), last_commit_at: "2026-11-30T10:00:00Z", last_commit_subject: "fix: x" };
    expect(defaultSourceRow([ref("main")], dated)).toMatchObject({
      last_commit_at: "2026-11-30T10:00:00Z",
      last_commit_subject: "fix: x",
    });
    expect(defaultSourceRow([], source("HEAD", "local_head"))).toBeNull();
    expect(isDefaultSource("origin/main", source("origin/main"))).toBe(true);
    expect(isDefaultSource("", source("origin/main"))).toBe(false);
    expect(isDefaultSource("main", null)).toBe(false);
  });
});

describe("the source branch of a member in Settings › Projects", () => {
  it("offers each branch once by its bare name, main first, never HEAD", () => {
    expect(
      fixableBranches([
        ref("feature"),
        ref("main"),
        ref("origin/main", "remote"),
        ref("origin/develop", "remote"),
        ref("origin/HEAD", "remote"),
      ]),
    ).toEqual(["main", "feature", "develop"]);
  });

  it("leaves out the Runs' own branches", () => {
    expect(
      fixableBranches([ref("main"), ref("pdo/run-20261130-191325-63d1bf8"), ref("origin/pdo/run-x", "remote")]),
    ).toEqual(["main"]);
  });

  it("reads the branch a member fixes, none for a stranger", () => {
    const project = {
      members: ["/r/web", "/r/api"],
      source_branches: [
        { path: "/r/api", branch: "develop" },
        { path: "/r/gone", branch: "main" },
      ],
    };
    expect(memberBranchOf(project, "/r/api")).toBe("develop");
    expect(memberBranchOf(project, "/r/web")).toBeUndefined();
    expect(memberBranchOf(project, "/r/gone")).toBeUndefined();
    expect(memberBranchOf(null, "/r/api")).toBeUndefined();
  });
});
