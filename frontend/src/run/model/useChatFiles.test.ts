import { describe, expect, it } from "vitest";
import type { PortIO } from "../api/nodes";
import type { LiveArtifactIO } from "../../shared/generated/LiveArtifactIO";
import { filesIterations, mergeLive, mergePorts } from "./useChatFiles";

const file = (path: string) => ({ path, exists: true, size: 1, frontmatter: null });
const port = (name: string, paths: string[], missing = false): PortIO => ({
  port: name,
  repeated: false,
  files: paths.map(file),
  missing,
});

describe("mergePorts", () => {
  it("pools the files of a port across iterations, once each", () => {
    const merged = mergePorts([[port("out", ["a/1.md"])], [port("out", ["a/1.md", "a/2.md"])]]);
    expect(merged).toHaveLength(1);
    expect(merged[0].files.map((f) => f.path)).toEqual(["a/1.md", "a/2.md"]);
  });
  it("keeps a port missing only while every iteration lacks it", () => {
    expect(mergePorts([[port("o", [], true)], [port("o", ["x"], false)]])[0].missing).toBe(false);
    expect(mergePorts([[port("o", [], true)], [port("o", [], true)]])[0].missing).toBe(true);
  });
});

describe("mergeLive", () => {
  const live = (name: string, path: string): LiveArtifactIO => ({
    name,
    port_type: "markdown",
    declared: false,
    path,
    files: [file(path)],
    schema_warnings: [],
    updated_at: null,
  });
  it("lists the live artifacts of every iteration in their order, each once", () => {
    const merged = mergeLive([
      [live("notes", "a/iter-1/live/notes.md")],
      [live("notes", "a/iter-2/live/notes.md"), live("results", "a/iter-2/live/results.md")],
      [live("results", "a/iter-2/live/results.md")],
    ]);
    expect(merged.map((a) => a.path)).toEqual(["a/iter-1/live/notes.md", "a/iter-2/live/notes.md", "a/iter-2/live/results.md"]);
  });

  const declared = (name: string, path: string): LiveArtifactIO => ({ ...live(name, path), declared: true, files: [] });
  it("lists a declared artifact not produced once, and not at all once an iteration produced it", () => {
    const merged = mergeLive([
      [declared("notes", "a/iter-1/live/notes.md"), declared("results", "a/iter-1/live/results.md")],
      [declared("notes", "a/iter-2/live/notes.md"), live("results", "a/iter-2/live/results.md")],
      [declared("notes", "a/iter-3/live/notes.md"), declared("results", "a/iter-3/live/results.md")],
    ]);
    expect(merged.map((a) => a.path)).toEqual(["a/iter-1/live/notes.md", "a/iter-2/live/results.md"]);
  });
});

describe("filesIterations", () => {
  it("reads the current iteration, or every iteration from the first", () => {
    expect(filesIterations(3, "current")).toEqual([3]);
    expect(filesIterations(3, "all")).toEqual([1, 2, 3]);
    expect(filesIterations(1, "all")).toEqual([1]);
  });
});
