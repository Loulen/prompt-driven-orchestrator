import mermaid from "mermaid";
import { act, fireEvent, screen, within } from "@testing-library/react";
import { beforeAll, beforeEach, expect, it, type MockInstance, vi } from "vitest";
import type { FileInfo, PortIO } from "./api/nodes";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { type Asked, settle } from "../test/daemon";
import { toggleMode } from "../hooks/useTheme";
import { pressAgrandir } from "../test/agrandir";
import { aroundEachPanel, at, click, iteration, key, look, open, panel, press, settled } from "../test/nodePanel";

/**
 * The images and the diagrams of an artifact opened from its node, in the viewer and in the Visionneuse.
 * Mermaid parses for real; its drawing needs a browser, so a drawing is only its source.
 */
aroundEachPanel();
let drawn: string[];
let settings: MockInstance<typeof mermaid.initialize>;
beforeAll(() => mermaid.parse("graph TD; A-->B"), 30_000); // its grammar is loaded, as after a first diagram
beforeEach(() => {
  resetModalFrameMemory();
  drawn = [];
  settings = vi.spyOn(mermaid, "initialize");
  vi.spyOn(mermaid, "render").mockImplementation(async (_id, source) => (drawn.push(source), { svg: `<svg viewBox="0 0 400 300"><title>${source.replace("-->", " to ")}</title></svg>`, diagramType: "" }));
});

const png = (name: string, over: Partial<FileInfo> = {}): FileInfo => ({ path: `impl/iter-1/${name}`, exists: true, size: 1200, frontmatter: null, ...over });
const port = (name: string, port_type: PortIO["port_type"], files: FileInfo[]): PortIO => ({ port: name, repeated: false, port_type, files, missing: false });
const fence = (source: string) => `\`\`\`mermaid\n${source}\n\`\`\``;
const DOC = ["# Doc", "![first](/a.png)", fence("graph TD; A-->B"), "![](/a.png)", fence("graph TD; A-->B"), fence("invalid ::: diagram"), "![last](/c.png)"].join("\n\n");
const openDoc = async (text = DOC) => {
  const ui = await open({ io: { outputs: [port("doc", "markdown", [png("doc/output.md")])] } });
  panel.on("GET /runs/*/artifact", text);
  await click("port-row-open");
  await settle(100);
  return ui;
};
const artifact = () => screen.getByTestId("artifact-modal");
const body = () => artifact().querySelector<HTMLElement>(".art__body")!;
/** The Visionneuse: its bar's place in the series, what it draws. */
const viewer = () => {
  const el = screen.queryByTestId("viewer");
  if (!el) return "closed";
  const place = el.querySelector('[data-testid="viewer-counter"]')?.textContent ?? "alone";
  const img = el.querySelector("img");
  return `${place}: ${img ? `${decodeURIComponent(img.getAttribute("src")!)}${img.alt ? ` (${img.alt})` : ""}` : el.querySelector("title")!.textContent}`;
};
const focused = () => document.activeElement!.getAttribute("aria-label") ?? document.activeElement!.tagName;
/** A person reaches the control, then clicks it. */
const choose = async (el: HTMLElement) => (act(() => el.focus()), fireEvent.click(el), settled());

it("the images and the diagrams of a document are one series, in its order, an invalid diagram left as its code", async () => {
  await openDoc();
  expect([...body().querySelectorAll("img")].map((img) => [img.getAttribute("src"), img.alt])).toEqual([
    ["/a.png", "first"],
    ["/a.png", ""],
    ["/c.png", "last"],
  ]);
  expect(look(body())).toEqual([
    "Doc",
    "[ Open first]",
    "<icon>",
    "[off <maximize> Fit] [<zoom-in> Zoom in] [off <zoom-out> Zoom out] [<expand> Expand]",
    "[ Open image]",
    "<icon>",
    "[off <maximize> Fit] [<zoom-in> Zoom in] [off <zoom-out> Zoom out] [<expand> Expand]",
    "invalid ::: diagram",
    "[ Open last]",
  ]);
  const openers = [...body().querySelectorAll<HTMLElement>("button.cursor-zoom-in, [data-viewer-expand]")];
  const said: string[][] = [];
  for (const opener of openers) {
    await choose(opener);
    const shown = viewer();
    await key({ key: "Escape" }, document.body);
    await settled();
    said.push([opener.getAttribute("aria-label")!, shown, viewer(), String(document.activeElement === opener)]);
  }
  expect(said).toEqual([
    ["Open first", "1 of 5: /a.png (first)", "closed", "true"],
    ["Expand", "2 of 5: graph TD; A to B", "closed", "true"],
    ["Open image", "3 of 5: /a.png", "closed", "true"],
    ["Expand", "4 of 5: graph TD; A to B", "closed", "true"],
    ["Open last", "5 of 5: /c.png (last)", "closed", "true"],
  ]);
  await choose(openers[0]);
  const walk = [viewer()];
  for (let i = 0; i < 5; i++) {
    await key({ key: "ArrowRight" }, document.body);
    await settle(100);
    walk.push(viewer());
  }
  expect(walk).toEqual([
    "1 of 5: /a.png (first)",
    "2 of 5: graph TD; A to B",
    "3 of 5: /a.png",
    "4 of 5: graph TD; A to B",
    "5 of 5: /c.png (last)",
    "5 of 5: /c.png (last)",
  ]);
  expect(artifact().getAttribute("aria-label")).toEqual("doc");
});

it("a diagram is drawn again in the palette chosen since, never less strict (#759, ADR-0013)", async () => {
  await openDoc(fence("graph TD; A-->B"));
  const root = document.documentElement;
  root.style.setProperty("--surface-1", "rgb(1, 2, 3)");
  act(toggleMode);
  await settled();
  root.style.removeProperty("--surface-1");
  expect(drawn).toEqual(["graph TD; A-->B", "graph TD; A-->B"]);
  const { startOnLoad, securityLevel, suppressErrorRendering, secure, themeVariables } = settings.mock.lastCall![0];
  expect([startOnLoad, securityLevel, suppressErrorRendering, secure, themeVariables.background]).toEqual([
    false,
    "strict",
    true,
    ["secure", "securityLevel", "startOnLoad", "maxTextSize", "suppressErrorRendering", "maxEdges"],
    "#010203",
  ]);
});

it("a document of one visual has no counter; the one that replaces it has its own series", async () => {
  const ui = await open({
    node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] },
    io: (iter) => ({ outputs: [port("doc", "markdown", [png(`${iter}/output.md`)])] }),
  });
  void ui;
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => (query.path.includes("/2/") ? "![last](/c.png)" : `![one](/1.png)\n\n![two](/2.png)`));
  await click("port-row-open");
  await press("Open last");
  const said = [viewer()];
  await key({ key: "ArrowLeft" }, document.body);
  await settled();
  said.push(viewer());
  await key({ key: "Escape" }, document.body);
  await key({ key: "ArrowLeft" }, document.body);
  await settled();
  await press("Open two");
  said.push(viewer());
  expect(said).toEqual(["alone: /c.png (last)", "alone: /c.png (last)", "2 of 2: /2.png (two)"]);
  expect(panel.asked(/artifact/)).toEqual([
    "GET /runs/r1/artifact?path=impl/iter-1/2/output.md",
    "GET /runs/r1/artifact?path=impl/iter-1/1/output.md",
  ]);
});

it("a diagram stays drawn, at the zoom a person gave it, while the panel reads the node again (#369)", async () => {
  const size = [vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(600), vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400)];
  const ui = await openDoc(fence("graph TD; A-->B"));
  const diagram = screen.getByTestId("mermaid-diagram");
  const fitted = diagram.style.transform;
  fireEvent.click(within(screen.getByRole("toolbar", { name: "Diagram zoom" })).getByRole("button", { name: "Zoom in" }));
  await settled();
  const zoomed = diagram.style.transform;
  const reads = panel.asked(/\/io\?/).length;
  await settle(6000);
  await ui.node({ completed_at: null, frontmatter_retries: 1 });
  expect(panel.asked(/\/io\?/).length - reads).toEqual(3);
  expect(screen.getByTestId("mermaid-diagram")).toBe(diagram);
  expect([zoomed === fitted, diagram.style.transform === zoomed]).toEqual([false, true]);
  expect([drawn, panel.asked(/artifact/)]).toEqual([["graph TD; A-->B"], ["GET /runs/r1/artifact?path=impl/iter-1/doc/output.md"]]);
  size.forEach((spy) => spy.mockRestore());
});

it("the Agrandir shortcut opens the first diagram in view, else enlarges the viewer (CORE-544)", async () => {
  await openDoc();
  /** The body shows 0 to 500 px; the diagrams are 300 px tall, at `tops`. */
  let tops: number[] = [];
  const rect = (top: number, height: number) => ({ top, bottom: top + height, left: 0, right: 800, width: 800, height, x: 0, y: top }) as DOMRect;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.classList.contains("art__body")) return rect(0, 500);
    const place = [...document.querySelectorAll(".mermaid-zoom")].indexOf(this);
    return place < 0 ? rect(0, 0) : tops[place] === undefined ? rect(0, 0) : rect(tops[place], 300);
  });
  const said: Record<string, string[]> = {};
  for (const [where, at] of Object.entries({ "the second only": [-400, 200], "the first in part": [-250, 900], "both": [0, 200], "just above and just under": [-300, 500], "a pixel of the second": [-300, 499], "folded away": [] })) {
    tops = at;
    const state = () => `${viewer()}${"maximised" in artifact().dataset ? ", enlarged" : ""}`;
    const took = pressAgrandir();
    await settled();
    const after = state();
    pressAgrandir();
    await settled();
    said[where] = [String(took), after, state()];
  }
  expect(said).toEqual({
    "the second only": ["true", "4 of 5: graph TD; A to B", "closed"],
    "the first in part": ["true", "2 of 5: graph TD; A to B", "closed"],
    "both": ["true", "2 of 5: graph TD; A to B", "closed"],
    "just above and just under": ["true", "closed, enlarged", "closed"],
    "a pixel of the second": ["true", "4 of 5: graph TD; A to B", "closed"],
    "folded away": ["true", "closed, enlarged", "closed"],
  });
  // Opened on an image, the Visionneuse closes all the same.
  await press("Open first");
  const image = viewer();
  pressAgrandir();
  await settled();
  expect([image, viewer(), "maximised" in artifact().dataset]).toEqual(["1 of 5: /a.png (first)", "closed", false]);
});

it("the images of a port open in the Visionneuse among those that exist, and give the focus back", async () => {
  const files = [png("shots/a.png"), png("shots/lost.png", { exists: false }), png("shots/b.jpg"), png("shots/c d.webp")];
  await open({ io: { outputs: [port("shots", "image_list", files), port("logo", "image", files), port("bundle", "files", [files[3]])] } });
  const rows = screen.getAllByTestId("port-row-open");
  const pictures = () => [...body().querySelectorAll("img")].map((img) => `${decodeURIComponent(img.getAttribute("src")!)} (${img.alt})`);
  const said: Record<string, unknown> = {};
  for (const [i, name] of ["shots", "logo", "bundle"].entries()) {
    fireEvent.click(rows[i]);
    await settled();
    const opener = [...body().querySelectorAll<HTMLElement>("button, .art__body > img")].at(-1)!;
    const page = [...look(artifact()).filter((line) => !/Zoom|Expand/.test(line)), ...pictures()];
    await choose(opener);
    const shown = viewer();
    await key({ key: "ArrowLeft" }, document.body);
    await settled();
    const before = viewer();
    await key({ key: "Escape" }, document.body);
    await settled();
    said[name] = { page, shown, before, then: viewer(), focus: focused() };
    await press(/^Close/);
  }
  expect(said).toEqual({
    "shots": {
      "page": [
        "<file-image> shots impl/iter-1/shots/a.png [off <chevron-left> Previous file] file 1 of 4 [<chevron-right> Next file] <download>",
        "[ Open a.png] a.png",
        "[ Open b.jpg] b.jpg",
        "[ Open c d.webp] c d.webp",
        "Add a cart · image_list · 1.2 kB",
        "/runs/r1/artifact?path=impl/iter-1/shots/a.png (a.png)",
        "/runs/r1/artifact?path=impl/iter-1/shots/b.jpg (b.jpg)",
        "/runs/r1/artifact?path=impl/iter-1/shots/c d.webp (c d.webp)",
      ],
      "shown": "3 of 3: /runs/r1/artifact?path=impl/iter-1/shots/c d.webp",
      "before": "2 of 3: /runs/r1/artifact?path=impl/iter-1/shots/b.jpg",
      "then": "closed",
      "focus": "Open c d.webp",
    },
    "logo": {
      "page": [
        "<file-image> logo impl/iter-1/shots/a.png [off <chevron-left> Previous file] file 1 of 4 [<chevron-right> Next file] <download>",
        "[ Open a.png] a.png",
        "Add a cart · image · 1.2 kB",
        "/runs/r1/artifact?path=impl/iter-1/shots/a.png (a.png)",
      ],
      "shown": "1 of 3: /runs/r1/artifact?path=impl/iter-1/shots/a.png",
      "before": "1 of 3: /runs/r1/artifact?path=impl/iter-1/shots/a.png",
      "then": "closed",
      "focus": "Open a.png",
    },
    "bundle": {
      "page": [
        "<file-text> bundle impl/iter-1/shots/c d.webp <download>",
        "Add a cart · files · 1.2 kB",
        "/runs/r1/artifact?path=impl/iter-1/shots/c d.webp (c d.webp)",
      ],
      "shown": "alone: /runs/r1/artifact?path=impl/iter-1/shots/c d.webp",
      "before": "alone: /runs/r1/artifact?path=impl/iter-1/shots/c d.webp",
      "then": "closed",
      "focus": "bundle",
    },
  });
  expect(panel.asked(/artifact/)).toEqual([]);
});
