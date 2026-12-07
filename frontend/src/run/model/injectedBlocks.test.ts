import { describe, expect, it } from "vitest";
import { blockAsText, hasInjectedBlock, splitInjectedBlocks } from "./injectedBlocks";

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
