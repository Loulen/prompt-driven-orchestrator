import { describe, expect, it } from "vitest";
import type { DiffFile } from "../../shared/generated/DiffFile";
import { createBoxMemory, placeOf } from "./openBoxes";

function file(path: string, lines: { old_no: number | null; new_no: number | null }[]): DiffFile {
  return {
    old_path: path,
    new_path: path,
    status: "modified",
    binary: false,
    additions: 1,
    deletions: 1,
    hunks:
      lines.length === 0
        ? []
        : [{ old_start: 1, old_lines: 1, new_start: 1, new_lines: 1, header: "", lines: lines.map((l) => ({ kind: "context", content: "x", ...l })) }],
  } as DiffFile;
}

const FILES = [file("src/a.ts", [{ old_no: 4, new_no: null }, { old_no: null, new_no: 7 }]), file("src/renamed.ts", [])];

describe("placeOf: where an open box goes on a diff", () => {
  it.each([
    ["its number is in the hunks, on its side", { path: "src/a.ts", side: "new", line: 7 }, "line"],
    ["its number is only on the other side", { path: "src/a.ts", side: "new", line: 4 }, "top"],
    ["its number is absent", { path: "src/a.ts", side: "new", line: 60 }, "top"],
    ["its file has no hunk", { path: "src/renamed.ts", side: "new", line: 7 }, "top"],
    ["its file is absent", { path: "src/b.ts", side: "new", line: 7 }, "gone"],
  ] as const)("%s", (_, anchor, place) => {
    expect(placeOf(anchor, FILES)).toBe(place);
  });
});

describe("createBoxMemory: what is typed outlives the field", () => {
  function field(text: string) {
    const el = document.createElement("textarea");
    el.value = text;
    document.body.append(el);
    return el;
  }

  it("gives the text, the caret and the keyboard to the next field of the same box", () => {
    const memory = createBoxMemory();
    const first = field("");
    const leave = memory.enter("b", first);
    expect(document.activeElement).toBe(first);
    first.value = "half a sentence";
    memory.type("b", first.value);
    first.setSelectionRange(4, 6);
    leave();
    first.remove();

    expect(memory.get("b")).toMatchObject({ text: "half a sentence", caret: [4, 6] });
    const next = field(memory.get("b")!.text);
    memory.enter("b", next);
    expect(document.activeElement).toBe(next);
    expect([next.selectionStart, next.selectionEnd]).toEqual([4, 6]);
  });

  it("leaves the keyboard where the person put it", () => {
    const memory = createBoxMemory();
    const leave = memory.enter("b", field("text"));
    const elsewhere = document.body.appendChild(document.createElement("input"));
    elsewhere.focus();
    leave();
    memory.enter("b", field("text"));
    expect(document.activeElement).toBe(elsewhere);
  });

  it("keeps nothing of a closed box, even as its field leaves the page", () => {
    const memory = createBoxMemory();
    const leave = memory.enter("b", field("text"));
    memory.forget("b");
    leave();
    expect(memory.get("b")).toBeUndefined();
  });

  it("tells a box on screen from one hidden in a folded file", () => {
    const memory = createBoxMemory();
    const leave = memory.show("b", document.createElement("div"));
    expect(memory.isShown("b")).toBe(true);
    leave();
    expect(memory.isShown("b")).toBe(false);
  });

  /** An editor 50 px high, `top` pixels down the window, in a page that scrolls from 100 to 900. */
  function editor(top: number) {
    const main = document.body.appendChild(document.createElement("div"));
    main.className = "rv-main";
    main.getBoundingClientRect = () => new DOMRect(0, 100, 100, 800);
    const el = main.appendChild(document.createElement("div"));
    el.append(document.createElement("button"));
    el.getBoundingClientRect = () => new DOMRect(0, top, 100, 50);
    return el;
  }

  it("the box in use is the one with the keyboard, else one the page shows", () => {
    (document.activeElement as HTMLElement | null)?.blur();
    const memory = createBoxMemory();
    const away = editor(910);
    memory.show("away", away);
    // On the window, but scrolled past, behind the top bar.
    memory.show("behind", editor(20));
    expect(memory.inUse()).toBeUndefined();
    memory.show("seen", editor(200));
    expect(memory.inUse()).toBe("seen");
    away.querySelector("button")!.focus();
    expect(memory.inUse()).toBe("away");
  });

  it("knows whether a box had the keyboard once its field left the page", () => {
    const memory = createBoxMemory();
    const el = field("text");
    const leave = memory.enter("b", el);
    expect(memory.hasKeyboard("b")).toBe(true);
    leave();
    el.remove();
    expect(memory.hasKeyboard("b")).toBe(true);
    memory.forget("b");
    expect(memory.hasKeyboard("b")).toBe(false);
  });
});
