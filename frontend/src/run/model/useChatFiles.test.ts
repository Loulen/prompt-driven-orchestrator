import { describe, expect, it } from "vitest";
import type { PortIO } from "../api/nodes";
import { mergePorts } from "./useChatFiles";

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
