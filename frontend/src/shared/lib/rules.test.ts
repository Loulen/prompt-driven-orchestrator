import { afterEach, expect, it, vi } from "vitest";
import { table } from "../../test/table";
import { actorKey, actorLabel } from "./actor";
import { copyImageToClipboard, copyToClipboard } from "./clipboard";
import { formatDiskBytes } from "./formatDiskBytes";
import { keepSame } from "./keepSame";
import { placeAtCaret } from "./placeAtCaret";
import { isTyping, label, matches, platformOf } from "./shortcuts";
import { trailingWindow } from "./trailingWindow";

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
  for (const key of ["clipboard", "execCommand"]) for (const at of [navigator, document]) Reflect.deleteProperty(at, key);
  Reflect.deleteProperty(window, "ClipboardItem");
});

it("names an Actor, and tells two of them apart", () => {
  table<Parameters<typeof actorLabel>[0], string[]>({
    "the person at the machine": [{ kind: "local_operator" }, ["Local operator", "local_operator"]],
    "an agent, by the end of its run": [{ kind: "agent", run_id: "20261005-181859-35eef7b", node_id: "dev" }, ["Agent dev of run -35eef7b", "agent:20261005-181859-35eef7b/dev"]],
    "a trigger": [{ kind: "trigger", trigger_id: "trg-1" }, ["Trigger trg-1", "trigger:trg-1"]],
    "someone an extension knows": [{ kind: "identified", namespace: "test", id: "alice" }, ["alice (test)", "identified:test/alice"]],
  }, (actor) => [actorLabel(actor), actorKey(actor)]);
});

it("writes a size on the disk in binary units, one decimal under ten", () => {
  const [KB, MB, GB] = [1024, 1024 ** 2, 1024 ** 3];
  const sizes: [number, string][] = [
    [0, "0 B"], [512, "512 B"], [1023, "1023 B"], [KB, "1.0 KB"], [1.5 * KB, "1.5 KB"], [4.5 * MB, "4.5 MB"], [9.9 * GB, "9.9 GB"], [9.97 * GB, "10 GB"],
    [18 * GB, "18 GB"], [300 * GB, "300 GB"], [2048 * GB, "2.0 TB"], [5000 * 1024 * GB, "5000 TB"], [-5, "0 B"], [NaN, "0 B"],
  ];
  expect(sizes.map(([bytes]) => formatDiskBytes(bytes))).toEqual(sizes.map(([, text]) => text));
});

it("keeps the very objects of the last answer wherever the new one says the same", () => {
  const run = (run_id: string, status = "running") => ({ run_id, status, nodes: [{ id: "a", status }] });
  const byId = (r: { run_id: string }) => r.run_id;
  const prev = [run("1"), run("2"), run("3")];
  /** Each part of the kept answer: `=` for the object it had, its value otherwise. */
  const against = (next: ReturnType<typeof run>[], keyOf?: typeof byId) => {
    const kept = keyOf ? keepSame(prev, next, keyOf) : keepSame(prev, next);
    expect(kept).toEqual(next);
    return kept === prev ? "all the same" : kept.map((r) => (prev.includes(r) ? `=${r.run_id}` : `new ${r.run_id}`)).join(" ");
  };
  table({
    "nothing changed": [against(structuredClone(prev)), "all the same"],
    "nothing changed, by key": [against(structuredClone(prev), byId), "all the same"],
    "one changed": [against([run("1"), run("2", "failed"), run("3")]), "=1 new 2 =3"],
    "one moved up": [against([run("3"), run("1"), run("2")], byId), "=3 =1 =2"],
    "one gone": [against([run("1"), run("2")], byId), "=1 =2"],
    "one more on top": [against([run("4"), run("1"), run("2"), run("3")], byId), "new 4 =1 =2 =3"],
  }, (seen) => seen);
  // A part of an item that changed is kept too.
  const [first] = keepSame(prev, [{ ...run("1"), status: "failed" }]);
  expect(first.nodes).toBe(prev[0].nodes);

  const same = { a: 1, list: [1], none: null };
  expect(keepSame(same, { a: 1, list: [1], none: null })).toBe(same);
  const others: [unknown, unknown][] = [[{ a: 1, b: 2 }, { a: 1 }], [{ a: 1 }, { b: undefined }], [{ a: undefined }, { b: undefined }], [[1], { 0: 1 }], [null, { a: 1 }], [{ a: 1 }, null], [[1, 2], [1]]];
  for (const [was, is] of others) expect(keepSame(was, is)).toStrictEqual(is);
});

it("opens a list under the caret, else on the side with the most room, inside the window", () => {
  const at = (top: number, left: number, height: number, window: number) =>
    placeAtCaret({ top, bottom: top + 16, left }, { width: 330, height, maxHeight: 280 }, { width: 1440, height: window });
  table({
    "it fits under": [at(100, 40, 200, 860), { top: 118, left: 40, maxHeight: 280 }],
    "it just fits under": [at(638, 40, 200, 860), { top: 656, left: 40, maxHeight: 200 }],
    "short under, room above": [at(790, 40, 240, 860), { bottom: 72, left: 40, maxHeight: 280 }],
    "taller than allowed, still under": [at(500, 40, 900, 860), { top: 518, left: 40, maxHeight: 280 }],
    "fits on neither, more room under": [at(120, 40, 240, 300), { top: 138, left: 40, maxHeight: 158 }],
    "fits on neither, more room above": [at(180, 40, 240, 300), { bottom: 122, left: 40, maxHeight: 174 }],
    "too far right": [at(100, 1300, 200, 860), { top: 118, left: 1106, maxHeight: 280 }],
    "out on the left": [at(100, -20, 200, 860), { top: 118, left: 4, maxHeight: 280 }],
  }, (place) => place);
});

it("knows the Agrandir chord, and draws it for the machine", () => {
  const chord = { key: "Enter", ctrlKey: true, shiftKey: true };
  table<KeyboardEventInit, boolean>({
    "Ctrl+Shift+Enter": [chord, true],
    "⌘⇧↩": [{ key: "Enter", metaKey: true, shiftKey: true }, true],
    "the key in capitals": [{ ...chord, key: "ENTER" }, true],
    "with Alt, so AltGr": [{ ...chord, altKey: true }, false],
    "no Ctrl": [{ key: "Enter", shiftKey: true }, false],
    "no Shift": [{ key: "Enter", ctrlKey: true }, false],
    "another key": [{ ...chord, key: "m" }, false],
    "while an accent is composed": [{ ...chord, isComposing: true }, false],
  }, (init) => {
    const field = document.body.appendChild(document.createElement("textarea"));
    const events: boolean[] = [];
    field.addEventListener("keydown", (e) => events.push(matches("agrandir", e)));
    field.dispatchEvent(new KeyboardEvent("keydown", init));
    return events[0]; // typing in a field does not stop it
  });
  expect([label("agrandir", "mac"), label("agrandir", "other")]).toEqual(["⌘⇧↩", "Ctrl+Shift+Enter"]);
  table({
    "a Mac by its platform": [{ platform: "MacIntel", userAgent: "" }, "mac"],
    "a Mac by its user agent": [{ platform: "", userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)" }, "mac"],
    Linux: [{ platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux x86_64)" }, "other"],
  }, platformOf);
});

it("knows where the user is typing", () => {
  const typed = { "a field": "<input>", "a search field": "<input type=search>", "a text area": "<textarea></textarea>", "a select": "<select></select>", "an editable zone": "<p contenteditable></p>", "inside an editable zone": "<div contenteditable=true><p></p></div>", "the terminal": "<div class=xterm><p></p></div>" };
  const not = { "a button": "<button></button>", "a checkbox": "<input type=checkbox>", "a file": "<input type=file>", "a zone no longer editable": "<div contenteditable=false><p></p></div>", "a paragraph": "<p></p>" };
  const deepest = (html: string) => {
    document.body.innerHTML = html;
    return document.body.querySelector("p") ?? document.body.firstElementChild;
  };
  expect(Object.keys(typed).filter((k) => !isTyping(deepest(typed[k as keyof typeof typed])))).toEqual([]);
  expect(Object.keys(not).filter((k) => isTyping(deepest(not[k as keyof typeof not])))).toEqual([]);
  expect([isTyping(document.body), isTyping(document), isTyping(null)]).toEqual([false, false, false]);
});

it("runs a burst once at the end of its window, and a steady stream once per window", () => {
  vi.useFakeTimers();
  const at: number[] = [];
  const start = Date.now();
  const refresh = trailingWindow(() => at.push(Date.now() - start));
  for (let i = 0; i < 10; i++) refresh();
  vi.advanceTimersByTime(1_000);
  for (let t = 0; t < 900; t += 50, vi.advanceTimersByTime(50)) refresh();
  expect(at).toEqual([300, 1_300, 1_600, 1_900]);
  refresh();
  refresh.cancel();
  vi.advanceTimersByTime(1_000);
  refresh();
  vi.advanceTimersByTime(300);
  expect(at.slice(4)).toEqual([3_200]);
});

it("copies a text on any page, and an image where the browser can", async () => {
  const has = (at: object, key: string, value: unknown) => Object.defineProperty(at, key, { value, configurable: true });
  const field = document.body.appendChild(document.createElement("input"));
  /** What reached the clipboard, and what the button is told. */
  const copy = async (writeText: unknown, execCommand: unknown) => {
    const copied: string[] = [];
    has(navigator, "clipboard", writeText && { writeText: async (text: string) => (writeText as (t: string) => void)(copied[copied.push(`clipboard: ${text}`) - 1]) });
    has(document, "execCommand", execCommand && ((what: string) => (copied.push(`${what}: ${(document.activeElement as HTMLTextAreaElement).value}`), (execCommand as () => boolean)())));
    field.focus();
    const told = await copyToClipboard("abc");
    expect([document.querySelectorAll("textarea").length, document.activeElement]).toEqual([0, field]); // the page is as it was
    return [told, copied];
  };
  const denied = () => {
    throw new Error("denied");
  };
  const seen = {
    "over https": await copy(() => {}, () => true),
    "over plain http": await copy(undefined, () => true),
    "the browser denies the clipboard": await copy(denied, () => true),
    "neither works": await copy(undefined, () => false),
    "both throw": await copy(denied, denied),
    "a browser with neither": await copy(undefined, undefined),
  };
  expect(seen).toEqual({
    "over https": [true, ["clipboard: abc"]],
    "over plain http": [true, ["copy: abc"]],
    "the browser denies the clipboard": [true, ["clipboard: abc", "copy: abc"]],
    "neither works": [false, ["copy: abc"]],
    "both throw": [false, ["clipboard: abc", "copy: abc"]],
    "a browser with neither": [false, []],
  });

  const png = new Blob(["x"], { type: "image/png" });
  const items: Record<string, Promise<Blob>>[] = [];
  class Item {
    constructor(item: Record<string, Promise<Blob>>) {
      items.push(item);
    }
  }
  has(window, "ClipboardItem", Item);
  has(navigator, "clipboard", undefined);
  expect(await copyImageToClipboard(png)).toBe(false);
  has(navigator, "clipboard", { write: () => Promise.reject(new Error("denied")) });
  expect(await copyImageToClipboard(png)).toBe(false);
  const write = vi.fn(async () => {});
  has(navigator, "clipboard", { write });
  expect(await copyImageToClipboard(png)).toBe(true);
  expect([write.mock.calls, await items.at(-1)!["image/png"]]).toEqual([[[[expect.any(Item)]]], png]);

  // A photo is drawn again as a PNG, the one type every clipboard takes.
  const drawn = new Blob(["drawn"], { type: "image/png" });
  vi.stubGlobal("createImageBitmap", async () => ({ width: 30, height: 20 }));
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: () => {} } as never);
  const toBlob = vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (this: HTMLCanvasElement, done, type) {
    done(this.width === 30 && this.height === 20 && type === "image/png" ? drawn : null);
  });
  expect([await copyImageToClipboard(new Blob(["y"], { type: "image/jpeg" })), await items.at(-1)!["image/png"]]).toEqual([true, drawn]);
  toBlob.mockRestore();
});

it("every Copy of the interface goes through copyToClipboard", () => {
  const sources = import.meta.glob<string>(["../../**/*.{ts,tsx}", "!../../**/*.test.{ts,tsx}"], { query: "?raw", import: "default", eager: true });
  const writers = Object.keys(sources).filter((path) => /clipboard\??\.writeText/.test(sources[path]));
  expect(writers).toEqual(["./clipboard.ts"]);
});
