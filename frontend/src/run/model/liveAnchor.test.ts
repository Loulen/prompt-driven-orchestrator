import { describe, expect, it } from "vitest";
import type { ThreadItem, ToolEntry } from "./conversation";
import { placeLiveArtifacts, writeOrdinal, writesFile } from "./liveAnchor";

const ROOT = "/home/me/repo/.pdo/artifacts";
const RESULTS = "planner/iter-1/live/results.md";

function tool(index: number, name: string, summary: string, status: ToolEntry["status"] = "ok"): ToolEntry {
  return { kind: "tool", index, name, summary, status } as ToolEntry;
}
function act(index: number, ...tools: ToolEntry[]): ThreadItem {
  return { kind: "activity", key: `a${index}`, index, tools };
}
function msg(index: number, text: string): ThreadItem {
  return { kind: "message", key: `m${index}`, index, from: "agent", text };
}
function artifact(name: string, ...paths: string[]) {
  return { name, files: paths.map((path) => ({ path, exists: true, size: 1, frontmatter: null })) };
}

describe("writesFile", () => {
  it("matches an absolute path ending with the artifact's path", () => {
    expect(writesFile(`${ROOT}/${RESULTS}`, RESULTS)).toBe(true);
  });
  it("matches a path relative to the worktree, or the path itself", () => {
    expect(writesFile(`.pdo/artifacts/${RESULTS}`, RESULTS)).toBe(true);
    expect(writesFile(RESULTS, RESULTS)).toBe(true);
  });
  it("does not match another file, nor a file whose name only ends the same", () => {
    expect(writesFile(`${ROOT}/planner/iter-1/live/other.md`, RESULTS)).toBe(false);
    expect(writesFile(`${ROOT}/xplanner/iter-1/live/results.md`, RESULTS)).toBe(false);
    expect(writesFile(`${ROOT}/planner/iter-2/live/results.md`, RESULTS)).toBe(false);
    expect(writesFile("", RESULTS)).toBe(false);
  });
});

describe("placeLiveArtifacts", () => {
  const results = artifact("results", RESULTS);

  it("anchors an artifact under the row of actions that wrote it", () => {
    const items = [msg(0, "Here"), act(1, tool(1, "Bash", "ls"), tool(2, "Write", `${ROOT}/${RESULTS}`)), msg(3, "Done")];
    const { anchored, tail } = placeLiveArtifacts(items, [results]);
    expect(anchored.get("a1")).toEqual([{ artifact: results, writes: 1 }]);
    expect(tail).toEqual([]);
  });

  it("moves a rewritten artifact under its latest write and counts the writes", () => {
    const items = [
      act(1, tool(1, "Write", `${ROOT}/${RESULTS}`)),
      msg(2, "Updated"),
      act(3, tool(3, "Edit", "src/cart.ts"), tool(4, "Edit", `${ROOT}/${RESULTS}`)),
    ];
    const { anchored } = placeLiveArtifacts(items, [results]);
    expect(anchored.has("a1")).toBe(false);
    expect(anchored.get("a3")).toEqual([{ artifact: results, writes: 2 }]);
  });

  it("ignores a write that failed, and a read of the file", () => {
    const items = [act(1, tool(1, "Write", `${ROOT}/${RESULTS}`)), act(2, tool(2, "Write", `${ROOT}/${RESULTS}`, "error"), tool(3, "Read", `${ROOT}/${RESULTS}`))];
    const { anchored } = placeLiveArtifacts(items, [results]);
    expect(anchored.get("a1")?.[0].writes).toBe(1);
    expect(anchored.has("a2")).toBe(false);
  });

  it("anchors a folder artifact at the write of any of its files", () => {
    const screens = artifact("screens", "planner/iter-1/live/screens/a.md", "planner/iter-1/live/screens/b.md");
    const items = [act(1, tool(1, "Write", `${ROOT}/planner/iter-1/live/screens/b.md`))];
    expect(placeLiveArtifacts(items, [screens]).anchored.get("a1")?.[0].artifact).toBe(screens);
  });

  it("keeps two artifacts written in one row in their order", () => {
    const costs = artifact("costs", "planner/iter-1/live/costs.md");
    const items = [act(1, tool(1, "Write", `${ROOT}/planner/iter-1/live/costs.md`), tool(2, "Write", `${ROOT}/${RESULTS}`))];
    expect(placeLiveArtifacts(items, [results, costs]).anchored.get("a1")?.map((a) => a.artifact)).toEqual([results, costs]);
  });

  it("poses an artifact no write of the rows names at the foot, to keep it in sight", () => {
    const items = [msg(0, "Hi"), act(1, tool(1, "Bash", `printf x > ${ROOT}/${RESULTS}`))];
    expect(placeLiveArtifacts(items, [results]).tail).toEqual([results]);
  });

  it("does not count the files the execution found on disk", () => {
    const inherited = { name: "old", files: [{ path: RESULTS, exists: true, size: 1, frontmatter: null, inherited: true }] };
    const items = [act(1, tool(1, "Write", `${ROOT}/${RESULTS}`))];
    expect(placeLiveArtifacts(items, [inherited]).anchored.size).toBe(0);
  });
});

describe("writeOrdinal", () => {
  it("says nothing of a first write and counts the others", () => {
    expect(writeOrdinal(1)).toBeNull();
    expect(writeOrdinal(2)).toBe("2nd write");
    expect(writeOrdinal(3)).toBe("3rd write");
    expect(writeOrdinal(4)).toBe("4th write");
    expect(writeOrdinal(11)).toBe("11th write");
    expect(writeOrdinal(21)).toBe("21st write");
    expect(writeOrdinal(22)).toBe("22nd write");
  });
});
