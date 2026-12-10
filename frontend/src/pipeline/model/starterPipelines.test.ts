import { describe, expect, it } from "vitest";
import { defaultPrimary, existingStarters, setUpHold } from "./starterPipelines";

const project = (members: string[], primary_repo?: string) => ({ members, primary_repo });

describe("the starter pipelines already imported", () => {
  it("are the starters the list names, in their order, a copy counting for its starter", () => {
    const list = [{ name: "pr-review" }, { name: "deploy" }, { name: "implement-loop (2)" }, { name: "simple-conversation" }];
    expect(existingStarters(list)).toEqual(["simple-conversation", "pr-review", "implement-loop"]);
  });

  it("are none on a registry without starter", () => {
    expect(existingStarters([{ name: "implement-loopy" }, { name: "setup-starter-pipelines" }])).toEqual([]);
  });
});

describe("the repository the setup reads", () => {
  it("is the chosen primary while a member, else the first member, else none", () => {
    expect(defaultPrimary(project(["/a", "/b"], "/b"))).toBe("/b");
    expect(defaultPrimary(project(["/a"], "/gone"))).toBe("/a");
    expect(defaultPrimary(project([]))).toBeNull();
    expect(defaultPrimary(null)).toBeNull();
  });
});

describe("why Set up is held", () => {
  const ready = project(["/a"]);
  it("names the first thing missing", () => {
    const hold = (over: Partial<Parameters<typeof setUpHold>[0]>) =>
      setUpHold({ projectCount: 1, offeredCount: 1, project: ready, readingBranches: false, ...over });
    expect(hold({ projectCount: null, project: null })).toBe("readingProjects");
    expect(hold({ projectCount: 0, offeredCount: 0, project: null })).toBe("createProjectFirst");
    expect(hold({ projectCount: 2, offeredCount: 0, project: null })).toBe("noProjectOffered");
    expect(hold({ projectCount: 2, offeredCount: 2, project: null })).toBe("pickProject");
    expect(hold({ project: project([]) })).toBe("noRepository");
    expect(hold({ readingBranches: true })).toBe("readingBranches");
    expect(hold({})).toBeNull();
  });
});
