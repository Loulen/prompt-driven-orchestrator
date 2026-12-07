import { describe, expect, it } from "vitest";
import { blockAsText, hasInjectedBlock, splitInjectedBlocks, threadParts } from "./injectedBlocks";

describe("splitInjectedBlocks", () => {
  it("keeps plain text as one text segment", () => {
    expect(splitInjectedBlocks("hello")).toEqual([{ kind: "text", text: "hello" }]);
  });
  it("cuts text, block, text in order", () => {
    const msg = 'Before\n```openui\nroot = Table(["A"], [["x"]])\n```\nAfter';
    expect(splitInjectedBlocks(msg)).toEqual([
      { kind: "text", text: "Before\n" },
      { kind: "block", source: 'root = Table(["A"], [["x"]])' },
      { kind: "text", text: "\nAfter" },
    ]);
  });
  it("finds several blocks", () => {
    const msg = "```openui\nroot = A()\n```\n\n```openui\nroot = B()\n```";
    expect(splitInjectedBlocks(msg).map((s) => s.kind)).toEqual(["block", "block"]);
  });
  it("leaves an unclosed fence and other fences as text", () => {
    expect(splitInjectedBlocks("```openui\nroot = Table(")).toEqual([{ kind: "text", text: "```openui\nroot = Table(" }]);
    expect(splitInjectedBlocks("```js\nalert(1)\n```")).toEqual([{ kind: "text", text: "```js\nalert(1)\n```" }]);
  });
  it("round-trips a block to text", () => {
    expect(blockAsText("root = X()")).toBe("```openui\nroot = X()\n```");
  });
});

describe("hasInjectedBlock", () => {
  it("is true for a message with an openui block", () =>
    expect(hasInjectedBlock("a\n```openui\nroot = Table([\"A\"], [[1]])\n```")).toBe(true));
  it("is false for plain markdown, another fence or an unclosed fence", () => {
    expect(hasInjectedBlock("# Title")).toBe(false);
    expect(hasInjectedBlock("```js\nx\n```")).toBe(false);
    expect(hasInjectedBlock("```openui\nroot = Table(")).toBe(false);
  });
});

describe("threadParts", () => {
  const ok = (source: string) => source.startsWith("root = Table");
  it("takes a renderable block out of the text, at its place", () => {
    const msg = 'Before\n```openui\nroot = Table(["A"], [["x"]])\n```\nAfter';
    expect(threadParts(splitInjectedBlocks(msg), ok)).toEqual([
      { kind: "text", segments: [{ kind: "text", text: "Before\n" }] },
      { kind: "component", source: 'root = Table(["A"], [["x"]])' },
      { kind: "text", segments: [{ kind: "text", text: "\nAfter" }] },
    ]);
  });
  it("keeps a block it cannot render with the text around it, in one bubble", () => {
    const msg = "Before\n```openui\nroot = Nope()\n```\nAfter";
    const parts = threadParts(splitInjectedBlocks(msg), ok);
    expect(parts).toHaveLength(1);
    expect(parts[0].kind === "text" && parts[0].segments.map((s) => s.kind)).toEqual(["text", "block", "text"]);
  });
  it("lays two components side by side in the order written", () => {
    const msg = '```openui\nroot = Table(["A"], [])\n```\n\n```openui\nroot = Table(["B"], [])\n```';
    expect(threadParts(splitInjectedBlocks(msg), ok).map((p) => p.kind)).toEqual(["component", "component"]);
  });
});
