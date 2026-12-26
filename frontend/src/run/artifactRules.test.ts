import { describe, expect, it } from "vitest";
import { table } from "../test/table";
import { artifactMeta } from "./model/artifactMeta";
import * as fm from "./model/frontmatter";
import { filesPreviewKind } from "./model/nodeDetailFormat";

/** The rules of an artifact that a scenario only reaches by their corners. */

describe("the frontmatter of a file", () => {
  it("is what its first fence holds; the text is what comes after", () => {
    table(
      {
        "a fence": ["---\nverdict: PASS\n---\n\n# Review\n", "# Review\n"],
        "after blank lines": ["\n\n  ---\na: 1\n---\nBody", "Body"],
        "none": ["# No fence\n---\nnot: one\n---\n", "# No fence\n---\nnot: one\n---\n"],
        "never closed": ["---\na: 1\n", "---\na: 1\n"],
        "a rule in the text": ["---\na: 1\n---\nOne\n---\nTwo", "One\n---\nTwo"],
        "an empty one": ["---\n---\nBody", "Body"],
        "nothing": ["", ""],
      },
      fm.stripFrontmatter,
    );
  });
  it("keeps the order the file writes it in, what the file does not show last", () => {
    const keys = ([fields, content]: [Record<string, unknown>, string | null]) => fm.frontmatterEntries(fields, content).map(([k, v]) => `${k}=${JSON.stringify(v)}`).join(" ");
    table<[Record<string, unknown>, string | null], string>(
      {
        "its order": [[{ c: 1, b: [2], a: 3 }, "---\na: 3\nb:\n  - 2\nc: 1\n---\n"], "a=3 b=[2] c=1"],
        "nested keys and comments are not fields": [[{ x: 0, zeta: 1, meta: {} }, "---\nmeta:\n  zeta: 1\n# x: 1\nzeta: 1\nx: 0\n---\n"], "meta={} zeta=1 x=0"],
        "quoted keys, a value with a colon, a key without a space": [[{ d: 4, "c d": 1, b: "u:v", a: 0 }, "---\n'a': 0\n\"b\": u:v\nd:4\nc d : 1\n---\n"], 'a=0 b="u:v" c d=1 d=4'],
        "unknown ones last, as they came": [[{ y: 1, x: 2, a: 3 }, "---\na: 3\n---\n"], "a=3 y=1 x=2"],
        "no text yet": [[{ b: 1, a: 2 }, null], "b=1 a=2"],
        "a file without a fence": [[{ b: 1, a: 2 }, "a: 2\nb: 1"], "b=1 a=2"],
      },
      keys,
    );
  });
  it("puts the verdict first where only a few fit", () => {
    const order = (values: Parameters<typeof fm.verdictFirst>[0]) => fm.verdictFirst(values).map(([k]) => k).join(" ");
    table<Parameters<typeof fm.verdictFirst>[0], string>(
      {
        "a field of that name, whatever its value": [{ state: "done", link: 1, Verdict: "who knows" }, "Verdict state link"],
        "else the first value that reads as one": [[["count", 3], ["outcome", "PASS"], ["state", "failed"]], "outcome count state"],
        "already first": [{ verdict: 1, b: 2 }, "verdict b"],
        "none": [{ b: 1, a: "x" }, "b a"],
        "nothing": [{}, ""],
      },
      order,
    );
  });
});

describe("a value of a frontmatter", () => {
  it("reads as text, never as JSON", () => {
    table<unknown, string>(
      {
        text: ["PASS", "PASS"], number: [4.5, "4.5"], zero: [0, "0"], no: [false, "false"], nothing: [null, ""], absent: [undefined, ""],
        list: [["alice", "bob", 3, null], "alice, bob, 3, "],
        map: [{ zeta: 1, tags: ["a", "b"], in: { x: null, y: [{ z: true }] } }, "zeta: 1, tags: [a, b], in: {x: , y: [{z: true}]}"],
      },
      fm.frontmatterValue,
    );
  });
  it("has the tone of a verdict when it is one", () => {
    const words = ["pass", "Passed", "APPROVED", "ok", "done", "finished", true, "fail", "failed", "Rejected", false, "needs_work", "pending", "passing", "", null, 1, ["pass"]];
    expect(words.map((word) => `${JSON.stringify(word)} ${fm.verdictTone(word) ?? "-"}`)).toEqual([
      "\"pass\" done",
      "\"Passed\" done",
      "\"APPROVED\" done",
      "\"ok\" done",
      "\"done\" done",
      "\"finished\" done",
      "true done",
      "\"fail\" failed",
      "\"failed\" failed",
      "\"Rejected\" failed",
      "false failed",
      "\"needs_work\" awaiting",
      "\"pending\" awaiting",
      "\"passing\" -",
      "\"\" -",
      "null -",
      "1 -",
      "[\"pass\"] done",
    ]);
  });
  it("is an address to open, or takes a line of its own", () => {
    const say = (text: string) => `${fm.isWebUrl(text) ? "address " : ""}${fm.isWideValue(text) ? "wide" : "short"}`;
    table(
      {
        "http": ["http://localhost:6391/", "address wide"],
        "https, in capitals, with spaces around": [" HTTPS://x.y ", "address wide"],
        "an address in a sentence": ["see https://x.y", "short"],
        "an address then words": ["https://x.y z", "short"],
        "another protocol": ["ftp://host/file", "short"],
        "javascript": ["javascript:alert(1)//http://x", "short"],
        "32 characters": ["x".repeat(32), "short"],
        "33 characters": ["x".repeat(33), "wide"],
        "nothing": ["", "short"],
      },
      say,
    );
  });
});

describe("a file", () => {
  it("is shown by its extension", () => {
    const kinds = (paths: (string | undefined)[]) => paths.map((path) => filesPreviewKind(path)).join(" ");
    expect(kinds(["a/b.PNG", "b.webp", "rows.csv", "notes.md", "a.JSON", "report.pdf", "png", "md", "Makefile", "", undefined, "a.png/b"])).toEqual("image image text text text none image text none none none none");
  });
  it("is named by the Run, the node and the iteration it comes from, its kind and its size", () => {
    const base = { component: false, runName: "Add a cart", nodeId: "impl", iter: 2, portType: "markdown", size: 2048 };
    table(
      {
        "whole": [base, "Add a cart · impl · iter 2 · markdown · 2.0 kB"],
        "alone, its size unknown": [{ ...base, nodeId: undefined, iter: undefined, size: null }, "Add a cart · markdown"],
        "of a Run without a name, empty": [{ ...base, runName: null, iter: 0, size: 0 }, "impl · iter 0 · markdown · 0 B"],
        "a component enlarged": [{ ...base, component: true }, "markdown"],
      },
      artifactMeta,
    );
  });
});
