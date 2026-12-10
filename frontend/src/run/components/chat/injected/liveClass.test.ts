/** CORE-490: a live artifact is a component of the thread, or a file of the Files only. */
import { describe, expect, it } from "vitest";
import { classifyLive, liveTypeLabel } from "./liveClass";

const TABLE = '```openui\nroot = Table(["Name","Score"], [["a", 1]], "Results")\n```';

describe("classifyLive", () => {
  it("is a component when the file is one block of the catalogue, its kind and caption read", () => {
    const cls = classifyLive("markdown", TABLE);
    expect(cls).toEqual({ component: true, only: expect.stringContaining("Table("), head: { kind: "Table", title: "Results" } });
  });

  it("is a component when a renderable block sits among text, with no kind of its own", () => {
    expect(classifyLive("markdown", `Some context.\n\n${TABLE}\n\nMore.`)).toEqual({ component: true, only: null, head: null });
  });

  it("reads past the frontmatter", () => {
    expect(classifyLive("markdown", `---\ntitle: x\n---\n${TABLE}`)?.component).toBe(true);
  });

  it("is not a component for markdown alone", () => {
    expect(classifyLive("markdown", "# Progress\n\nStep 3/4.")).toEqual({ component: false });
  });

  it("is not a component for a block the catalogue does not render", () => {
    expect(classifyLive("markdown", "```openui\nroot = Nope(1)\n```")).toEqual({ component: false });
  });

  it("is not a component for another type, read or not", () => {
    expect(classifyLive("image", null)).toEqual({ component: false });
    expect(classifyLive("html", TABLE)).toEqual({ component: false });
  });

  it("cannot be told while a markdown file is not read", () => {
    expect(classifyLive("markdown", null)).toBeNull();
  });
});

describe("liveTypeLabel", () => {
  it("names a component by its kind, a mixed one as a component, anything else by its type", () => {
    expect(liveTypeLabel("markdown", classifyLive("markdown", TABLE))).toBe("component · table");
    expect(liveTypeLabel("markdown", classifyLive("markdown", `Text\n\n${TABLE}`))).toBe("component");
    expect(liveTypeLabel("markdown", classifyLive("markdown", "# Notes"))).toBe("markdown");
    expect(liveTypeLabel("markdown", null)).toBe("markdown");
    expect(liveTypeLabel("image", null)).toBe("image");
  });
});
