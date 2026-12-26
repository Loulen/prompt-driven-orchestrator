import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { FileInfo, NodeIO, PortIO } from "./api/nodes";
import type { LiveArtifactIO } from "../shared/generated/LiveArtifactIO";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import type { DecorationProps, PortItemContext, TabProps } from "../shared/extensions/contract";
import { setBundleLoader } from "../shared/extensions/store";
import { type Asked, later, settle, Status } from "../test/daemon";
import { aroundEachPanel, at, calls, click, copied, event, hint, iteration, key, look, open, panel, part, press, says, settled, tab, thread } from "../test/nodePanel";

/** What a node read and wrote, in its panel: outputs, live artifacts, inputs, properties, prompt. */
aroundEachPanel();

const file = (path: string, over: Partial<FileInfo> = {}): FileInfo => ({ path: `impl/iter-1/${path}`, exists: true, size: 1200, frontmatter: null, modified_at: at("09:55"), ...over });
const port = (name: string, port_type: PortIO["port_type"], files: FileInfo[], over: Partial<PortIO> = {}): PortIO => ({ port: name, repeated: false, port_type, files, missing: false, ...over });
const live = (name: string, files: FileInfo[], over: Partial<LiveArtifactIO> = {}): LiveArtifactIO => ({ name, port_type: "markdown", declared: true, path: `impl/iter-1/live/${name}.md`, files, schema_warnings: [], updated_at: null, ...over });
const io = (over: Partial<NodeIO>): NodeIO => ({ inputs: [], outputs: [], live: [], ...over });
/** The addresses `root` leads to, the ones a click saves marked, and its pictures. */
const links = (root: Element) => [
  ...[...root.querySelectorAll("a")].map((a) => `${a.hasAttribute("download") ? "save " : a.target ? `${a.target} ` : ""}${decodeURIComponent(a.getAttribute("href")!)}`),
  ...[...root.querySelectorAll("img")].map((img) => `img ${decodeURIComponent(img.getAttribute("src")!)}${img.dataset.inherited ? " inherited" : ""}`),
];
/** A row or a card: its state, what it says with its tooltips, where it leads. */
const row = (el: HTMLElement) => {
  const { testid, port, live, ...state } = el.dataset;
  void [testid, port, live];
  return [JSON.stringify(state), ...look(el, true), ...links(el)];
};
const rows = (testId = "port-row") => Object.fromEntries(screen.getAllByTestId(testId).map((el) => [`${el.dataset.kind ?? ""} ${el.dataset.port ?? el.dataset.live}`.trim(), row(el)]));
const note = (name: string) => file(`${name}.not-shipped.md`, { size: 90 });

/** The fields of a frontmatter: their tone, and whether each takes a line of its own. */
const tones = (root: Element) =>
  [...root.querySelectorAll<HTMLElement>(".fmv__item")].map((el) => [el.querySelector("dt")!.textContent, el.querySelector("dt")!.dataset.st, el.querySelector("button")?.dataset.st ?? "plain", el.dataset.wide && "wide"].filter(Boolean).join(" "));

it("an output is a card: its type, its size, its date, its verdict, and what is missing", async () => {
  await open({
    io: io({
      outputs: [
        port("report", "markdown", [file("report/output.md", { frontmatter: { author: "impl", verdict: "PASS", score: 3, tags: ["a", { b: [1, null] }], url: "https://example.org/r" } })]),
        port("review", "markdown", [file("review/output.md", { size: 300, frontmatter: { next: "a long sentence of more than thirty-two characters", state: "needs_work" } })]),
        port("old", "markdown", [file("old/output.md", { inherited: true, frontmatter: { verdict: "FAIL" } })]),
        port("folder", "markdown", [file("folder/output.md"), note("folder/big.csv"), file("folder/output.png")]),
        port("absent", "markdown", [], { missing: true }),
        port("too big", "markdown", [note("big/output.md")]),
        port("gone", "markdown", [file("gone/output.md", { exists: false, size: null, modified_at: undefined })]),
        port("page", "html", [file("page/output.html", { size: 3 * 1024 * 1024, modified_at: undefined })]),
        port("shots", "image_list", [1, 2, 3, 4, 5].map((n) => file(`shots/${n}.png`, { inherited: n === 2, modified_at: at(`09:5${n}`) }))),
        port("logo", "image", [file("logo/output.webp", { size: 0 })]),
        port("not an image", "image", [file("x/output.md")], { missing: true }),
        port("film", "image", [note("film/walk.gif")]),
        port("bundle", "files", [file("bundle/a.csv"), file("bundle/README", { inherited: true, size: null }), file("bundle/b.csv", { exists: false })]),
        port("spread", "files", [file("one/a.csv"), file("two/b.csv")]),
        port("empty", "files", [], { missing: true }),
      ],
    }),
  });
  expect(rows()).toEqual({
    "output report": [
      "{\"kind\":\"output\",\"open\":\"true\",\"st\":\"done\"}",
      "<file-text: markdown> [report]‹report› impl/iter-1/report/output.md‹report · markdown · impl/iter-1/report/output.md · 1.2 KB› 1.2 KB written 5 min ago [<copy> Copy raw file] <download> [<arrow-up-right> Open report]",
      "verdict [PASS]",
      "author [impl]",
      "score [3]",
      "tags [a, {b: [1, ]}]",
      "url [https://example.org/r] <arrow-up-right>",
      "save /runs/r1/artifact?path=impl/iter-1/report/output.md&download=true",
      "_blank https://example.org/r",
    ],
    "output review": [
      "{\"kind\":\"output\",\"open\":\"true\",\"st\":\"awaiting\"}",
      "<file-text: markdown> [review]‹review› impl/iter-1/review/output.md‹review · markdown · impl/iter-1/review/output.md · 300 B› 300 B written 5 min ago [<copy> Copy raw file] <download> [<arrow-up-right> Open review]",
      "state [needs_work]",
      "next [a long sentence of more than thirty-two characters]",
      "save /runs/r1/artifact?path=impl/iter-1/review/output.md&download=true",
    ],
    "output old": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-text: markdown> [old]‹old› inherited‹Present before this execution started: a previous execution's output› impl/iter-1/old/output.md‹old · markdown · impl/iter-1/old/output.md · 1.2 KB› 1.2 KB written 5 min ago [<copy> Copy raw file] <download> [<arrow-up-right> Open old]",
      "save /runs/r1/artifact?path=impl/iter-1/old/output.md&download=true",
    ],
    "output folder": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-text: markdown> [folder]‹folder› impl/iter-1/folder/output.md‹folder · markdown · impl/iter-1/folder/output.md · 2.4 KB› 2.4 KB written 5 min ago [<copy> Copy raw file] <download> [<arrow-up-right> Open folder]",
      "Stayed on the Runner MD big.csv.not-shipped.md 90 B‹big.csv.not-shipped.md›",
      "save /runs/r1/artifact?path=impl/iter-1/folder/output.md&download=true",
      "_blank /runs/r1/artifact?path=impl/iter-1/folder/big.csv.not-shipped.md",
    ],
    "output absent": [
      "{\"kind\":\"output\",\"pending\":\"true\"}",
      "<file-text: markdown> absent‹absent› markdown missing ‹absent · markdown · not written›",
    ],
    "output gone": [
      "{\"kind\":\"output\",\"pending\":\"true\"}",
      "<file-text: markdown> gone‹gone› markdown ‹gone · markdown · impl/iter-1/gone/output.md›",
    ],
    "output page": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-code: html> [page]‹page› html impl/iter-1/page/output.html‹page · html · impl/iter-1/page/output.html · 3.0 MB› 3.0 MB [<copy> Copy raw file] <download> [<arrow-up-right> Open page]",
      "save /runs/r1/artifact?path=impl/iter-1/page/output.html&download=true",
    ],
    "output shots": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<images: image_list> [shots]‹shots› image_list 1 inherited‹1 of 5 files present before this execution started› 5 files‹shots · image_list · 5 files · 5.9 KB› 5.9 KB written 5 min ago <download> [<arrow-up-right> Open shots]",
      "[]‹1.png› []‹inherited: present before this execution started› []‹3.png› []‹4.png› +1",
      "save /runs/r1/artifact/zip?path=impl/iter-1/shots",
      "img /runs/r1/artifact?path=impl/iter-1/shots/1.png",
      "img /runs/r1/artifact?path=impl/iter-1/shots/2.png inherited",
      "img /runs/r1/artifact?path=impl/iter-1/shots/3.png",
      "img /runs/r1/artifact?path=impl/iter-1/shots/4.png",
    ],
    "output logo": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-image: image> [logo]‹logo› image impl/iter-1/logo/output.webp‹logo · image · impl/iter-1/logo/output.webp› written 5 min ago <download> [<arrow-up-right> Open logo]",
      "[]‹output.webp›",
      "save /runs/r1/artifact?path=impl/iter-1/logo/output.webp&download=true",
      "img /runs/r1/artifact?path=impl/iter-1/logo/output.webp",
    ],
    "output not an image": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-image: image> [not an image]‹not an image› image missing impl/iter-1/x/output.md‹not an image · image · impl/iter-1/x/output.md · 1.2 KB› 1.2 KB written 5 min ago <download> [<arrow-up-right> Open not an image]",
      "save /runs/r1/artifact?path=impl/iter-1/x/output.md&download=true",
    ],
    "output film": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-image: image> [film]‹film› image impl/iter-1/film/walk.gif.not-shipped.md‹film · image · impl/iter-1/film/walk.gif.not-shipped.md · 90 B› 90 B written 5 min ago <download> [<arrow-up-right> Open film]",
      "Stayed on the Runner MD walk.gif.not-shipped.md 90 B‹walk.gif.not-shipped.md›",
      "save /runs/r1/artifact?path=impl/iter-1/film/walk.gif.not-shipped.md&download=true",
      "_blank /runs/r1/artifact?path=impl/iter-1/film/walk.gif.not-shipped.md",
    ],
    "output bundle": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<files: files> [bundle]‹bundle› files 1 inherited‹1 of 2 files present before this execution started› 2 files · a.csv, README‹bundle · files · 2 files · a.csv, README · 2.3 KB› 2.3 KB written 5 min ago <download>Download all‹Download all› [<arrow-up-right> Open bundle]",
      "CSV a.csv 1.2 KB <download>‹Download a.csv› FILE README <download>‹README — present before this execution started›",
      "save /runs/r1/artifact/zip?path=impl/iter-1/bundle",
      "save /runs/r1/artifact?path=impl/iter-1/bundle/a.csv&download=true",
      "save /runs/r1/artifact?path=impl/iter-1/bundle/README&download=true",
    ],
    // The file stayed on its machine: there is no copy of the note that says so.
    "output too big": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<file-text: markdown> [too big]‹too big› impl/iter-1/big/output.md.not-shipped.md‹too big · markdown · impl/iter-1/big/output.md.not-shipped.md · 90 B› 90 B written 5 min ago <download> [<arrow-up-right> Open too big]",
      "save /runs/r1/artifact?path=impl/iter-1/big/output.md.not-shipped.md&download=true",
    ],
    "output spread": [
      "{\"kind\":\"output\",\"open\":\"true\"}",
      "<files: files> [spread]‹spread› files 2 files · a.csv, b.csv‹spread · files · 2 files · a.csv, b.csv · 2.3 KB› 2.3 KB written 5 min ago [<arrow-up-right> Open spread]",
      "CSV a.csv 1.2 KB <download>‹Download a.csv› CSV b.csv 1.2 KB <download>‹Download b.csv›",
      "save /runs/r1/artifact?path=impl/iter-1/one/a.csv&download=true",
      "save /runs/r1/artifact?path=impl/iter-1/two/b.csv&download=true",
    ],
    "output empty": ["{\"kind\":\"output\",\"pending\":\"true\"}", "<files: files> empty‹empty› files missing ‹empty · files · no file yet›"],
  });
  expect(part("detail-tabs-bar")).toEqual(["[on <arrow-left-right> I/O] [<message-square> Transcript]", "[off <check>Approve]"]);
  expect(screen.getAllByTestId("port-row").flatMap((card) => tones(card))).toEqual([
    "verdict done",
    "author plain",
    "score plain",
    "tags plain",
    "url plain wide",
    "state awaiting",
    "next plain wide",
  ]);
});

it("a port of files that holds one says one file", async () => {
  await open({ io: io({ outputs: [port("bundle", "files", [file("bundle/a.csv")])] }) });
  expect(JSON.stringify(rows())).toContain("1 file · a.csv‹bundle · files · 1 file · a.csv · 1.2 KB›");
});

it("an input is a line: what it pools, the files given at the Start", async () => {
  await open({
    io: io({
      inputs: [
        port("in", "markdown", [file("_input/output.md", { frontmatter: { verdict: "PASS" } }), file("_input/spec.pdf"), file("_input/notes", { size: null }), file("_input/shot.png"), note("_input/film.mp4"), file("_input/lost.txt", { exists: false })]),
        port("many", "markdown", [file("a/output.md"), file("b/output.md", { inherited: true })], { repeated: true }),
        port("nothing", "markdown", [], { missing: true }),
        port("none given", "files", []),
      ],
    }),
  });
  expect(rows()).toEqual({
    "input in": [
      "{\"kind\":\"input\",\"open\":\"true\"}",
      "<file-text: markdown> [in]‹in› impl/iter-1/_input/output.md‹in · markdown · impl/iter-1/_input/output.md · 4.8 KB› 4.8 KB <download> [<arrow-up-right> Open in]",
      "Stayed on the Runner MD film.mp4.not-shipped.md 90 B‹film.mp4.not-shipped.md›",
      "Input files PDF spec.pdf 1.2 KB‹spec.pdf› FILE notes‹notes›",
      "save /runs/r1/artifact?path=impl/iter-1/_input/output.md&download=true",
      "_blank /runs/r1/artifact?path=impl/iter-1/_input/film.mp4.not-shipped.md",
      "_blank /runs/r1/artifact?path=impl/iter-1/_input/spec.pdf",
      "_blank /runs/r1/artifact?path=impl/iter-1/_input/notes",
    ],
    "input many": [
      "{\"kind\":\"input\",\"open\":\"true\"}",
      "<file-text: markdown> [many]‹many› repeated 1 inherited‹1 of 2 files present before this execution started› 2 files‹many · markdown · 2 files · 2.3 KB› 2.3 KB [<arrow-up-right> Open many]",
    ],
    "input nothing": ["{\"kind\":\"input\",\"pending\":\"true\"}", "<file-text: markdown> nothing‹nothing› ‹nothing · markdown · not received›"],
    "input none given": [
      "{\"kind\":\"input\",\"pending\":\"true\"}",
      "<files: files> none given‹none given› files no file yet‹none given · files · no file yet›",
    ],
  });
});

it("a written port opens from anywhere on it; its controls keep their own click", async () => {
  await open({
    io: io({
      outputs: [port("report", "markdown", [file("report/output.md", { frontmatter: { verdict: "PASS", url: "https://example.org/r" } }), note("report/big.csv")]), port("absent", "markdown", [], { missing: true })],
      inputs: [port("in", "markdown", [file("_input/output.md")])],
      live: [live("progress", [file("live/progress.md", { frontmatter: { step: 2 } })]), live("later", []), live("shots", [file("live/shots/a.csv"), note("live/shots/big.png")], { port_type: "files" })],
    }),
  });
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => `# Read ${query.path}`);
  const modal = () => screen.queryByRole("dialog");
  const opened: Record<string, string> = {};
  const all = () => screen.getAllByTestId("port-row");
  const targets: Record<string, () => Element> = {
    "the card": () => all()[0],
    "its line": () => all()[0].querySelector(".ri-port__where")!,
    "its name": () => screen.getAllByTestId("port-row-open")[0],
    "its arrow": () => screen.getAllByRole("button", { name: "Open report" })[1],
    "its value": () => screen.getAllByTestId("frontmatter-value")[0],
    "its address": () => screen.getByTestId("frontmatter-open"),
    "its download": () => screen.getAllByTestId("port-download")[0],
    "its note": () => screen.getAllByTestId("not-shipped-chip").find((el) => !el.closest("[data-testid=live-row]"))!,
    "the note of a live folder": () => screen.getAllByTestId("live-row")[2].querySelector("[data-testid=not-shipped-chip]")!,
    "an absent one": () => all()[1],
    "an input": () => all()[2],
    "a live artifact": () => screen.getAllByTestId("live-row")[0],
    "its live name": () => screen.getAllByTestId("live-row-open")[0],
    "its live value": () => screen.getByTestId("live-tag").querySelector("button")!,
    "a live artifact not produced": () => screen.getAllByTestId("live-row")[1],
  };
  for (const [name, target] of Object.entries(targets)) {
    const before = panel.asked(/artifact/).length;
    fireEvent.click(target());
    await settled();
    opened[name] = modal() ? `${modal()!.getAttribute("aria-label")}: ${panel.asked(/artifact/).slice(before)}` : "nothing";
    if (modal()) await press(/^Close/);
  }
  expect(opened).toEqual({
    "the card": "report: GET /runs/r1/artifact?path=impl/iter-1/report/output.md",
    "its line": "report: GET /runs/r1/artifact?path=impl/iter-1/report/output.md",
    "its name": "report: GET /runs/r1/artifact?path=impl/iter-1/report/output.md",
    "its arrow": "report: GET /runs/r1/artifact?path=impl/iter-1/report/output.md",
    "its value": "nothing",
    "its address": "nothing",
    "its download": "nothing",
    "its note": "report: GET /runs/r1/artifact?path=impl/iter-1/report/big.csv.not-shipped.md",
    "the note of a live folder": "shots: GET /runs/r1/artifact?path=impl/iter-1/live/shots/big.png.not-shipped.md",
    "an absent one": "nothing",
    "an input": "in: GET /runs/r1/artifact?path=impl/iter-1/_input/output.md",
    "a live artifact": "progress: GET /runs/r1/artifact?path=impl/iter-1/live/progress.md",
    "its live name": "progress: GET /runs/r1/artifact?path=impl/iter-1/live/progress.md",
    "its live value": "nothing",
    "a live artifact not produced": "nothing",
  });
  expect(copied).toEqual(["PASS", "2"]);
  // A selection made on the card is not a click on it; a modified click on a note is the browser's.
  const selection = vi.spyOn(window, "getSelection").mockReturnValue({ toString: () => "report" } as Selection);
  fireEvent.click(all()[0]);
  selection.mockRestore();
  await settled();
  expect(modal()).toBeNull();
  for (const init of [{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }]) expect(fireEvent.click(screen.getAllByTestId("not-shipped-chip")[0], init)).toBe(true);
  expect(modal()).toBeNull();
});

it("an artifact opened goes through the iterations of the node; a note is read alone", async () => {
  const at2 = (n: number) => io({ outputs: [port("report", "markdown", [{ ...file("report/output.md"), path: `impl/iter-${n}/report/output.md` }, { ...note("report/big.csv"), path: `impl/iter-${n}/report/big.csv.not-shipped.md` }])] });
  await open({ node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] }, io: at2 });
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => `Read ${query.path}`);
  await click("port-row-open");
  expect(look(screen.getByRole("dialog"))).toEqual([
    "<file-text> report impl/iter-2/report/output.md [<chevron-left> Previous iteration] iter 2 of 2 [off <chevron-right> Next iteration] [off <chevron-left> Previous file] file 1 of 2 [<chevron-right> Next file] <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Read impl/iter-2/report/output.md",
    "Add a cart · impl · iter 2 · markdown · 1.2 kB",
  ]);
  await key({ key: "ArrowLeft" }, document.body);
  await settled();
  expect(look(screen.getByRole("dialog")).filter((line) => /iter/i.test(line))).toEqual([
    "<file-text> report impl/iter-1/report/output.md [off <chevron-left> Previous iteration] iter 1 of 2 [<chevron-right> Next iteration] [off <chevron-left> Previous file] file 1 of 2 [<chevron-right> Next file] <download> [<copy> Copy raw file]",
    "Read impl/iter-1/report/output.md",
    "Add a cart · impl · iter 1 · markdown · 1.2 kB",
  ]);
  await press(/^Close/);
  await click("not-shipped-chip");
  expect(look(screen.getByRole("dialog"))).toEqual([
    "<file-text> report impl/iter-2/report/big.csv.not-shipped.md <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Read impl/iter-2/report/big.csv.not-shipped.md",
    "Add a cart · markdown · 90 B",
  ]);
});

it("« Copy raw file » copies the main file of the iteration on screen, and says when it could not (#41)", async () => {
  await open({
    node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] },
    io: (iter) => io({ outputs: [port("report", "markdown", [file("report/lost.md", { exists: false }), { ...file(""), path: `impl/iter-${iter}/report/output.md` }])] }),
  });
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => `---\nverdict: PASS\n---\nRead ${query.path}`);
  const button = () => look(screen.getByTestId("port-copy")).join();
  const said = [button()];
  await click("port-copy");
  said.push(button());
  await settle(1500);
  said.push(button());
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  await click("port-copy");
  expect(copied).toEqual(["---\nverdict: PASS\n---\nRead impl/iter-2/report/output.md", "---\nverdict: PASS\n---\nRead impl/iter-1/report/output.md"]);
  panel.on("GET /runs/*/artifact", new Status(404, { error: "gone" }));
  await click("port-copy");
  said.push(button(), ...(await hint(screen.getByTestId("port-copy"))));
  panel.on("GET /runs/*/artifact", "x");
  navigator.clipboard.writeText = async () => Promise.reject(new Error("denied"));
  await click("port-copy");
  said.push(...(await hint(screen.getByTestId("port-copy"))));
  await settle(2600);
  said.push(button());
  await settle(100);
  said.push(button());
  expect(said).toEqual([
    "[<copy> Copy raw file]",
    "[<check> Copied!]",
    "[<copy> Copy raw file]",
    "[<x> Copy failed]",
    "Could not load the file to copy",
    "Clipboard access was refused by the browser",
    "[<x> Copy failed]",
    "[<copy> Copy raw file]",
  ]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("a thumbnail opens its picture in the Visionneuse, among all of the port's", async () => {
  await open({
    io: io({
      outputs: [port("shots", "image_list", [...[1, 2, 3, 4, 5].map((n) => file(`shots/${n}.png`)), file("shots/log.txt")])],
      live: [live("frames", [6, 7].map((n) => file(`live/frames/${n}.jpg`)), { path: "impl/iter-1/live/frames/", port_type: "image_list" })],
    }),
  });
  const viewer = () => {
    const el = screen.queryAllByRole("dialog").at(-1);
    return el ? [...look(el), ...links(el)] : [];
  };
  await click("thumbnail-1");
  expect(viewer()).toEqual([
    "[<x> Close] [<chevron-left> Previous visual] [<chevron-right> Next visual]",
    "[off <zoom-out> Zoom out] 100% [<zoom-in> Zoom in] [off <maximize> Fit] 2 of 5",
    "img /runs/r1/artifact?path=impl/iter-1/shots/2.png",
  ]);
  for (let i = 0; i < 4; i++) await key({ key: "ArrowRight" }, document.body);
  expect(viewer().filter((line) => /of|img/.test(line))).toEqual([
    "[<x> Close] [<chevron-left> Previous visual] [off <chevron-right> Next visual]",
    "[off <zoom-out> Zoom out] 100% [<zoom-in> Zoom in] [off <maximize> Fit] 5 of 5",
    "img /runs/r1/artifact?path=impl/iter-1/shots/5.png",
  ]);
  await key({ key: "Escape" }, document.body);
  expect(viewer()).toEqual([]);
  fireEvent.click(screen.getByTestId("live-thumbnails").querySelectorAll("button")[1]);
  await settled();
  expect(viewer().filter((line) => /of|img/.test(line))).toEqual([
    "[<x> Close] [<chevron-left> Previous visual] [off <chevron-right> Next visual]",
    "[off <zoom-out> Zoom out] 100% [<zoom-in> Zoom in] [off <maximize> Fit] 2 of 2",
    "img /runs/r1/artifact?path=impl/iter-1/live/frames/7.jpg",
  ]);
  await key({ key: "Escape" }, document.body);
  expect(viewer()).toEqual([]);
});

it("the live artifacts follow the agent: declared or free, produced or not, off their schema (ADR-0089)", async () => {
  const published = { updated_at: at("09:58") };
  await open({
    io: io({
      live: [
        live("progress", [file("live/progress.md", { frontmatter: { step: 2, state: "ok" } })], { ...published, schema_warnings: [{ field: "step", reason: "expected one of: a, b" }, { field: "owner", reason: "required" }] }),
        live("plan", [], { updated_at: "not a date" }),
        live("before", [file("live/before.md", { inherited: true })]),
        live("broken", [file("live/broken.md")], { updated_at: at("09:40"), schema_warnings: [{ field: "(frontmatter)", reason: "not YAML" }] }),
        live("frames", [file("live/frames/1.png"), file("live/frames/2.png")], { path: "impl/iter-1/live/frames/", port_type: "image_list" }),
        live("one", [file("live/one/1.png")], { path: "impl/iter-1/live/one/", port_type: "image_list" }),
        live("data", [file("live/data/a.csv"), file("live/data/b.png"), note("live/data/c.bin")], { declared: false, path: "impl/iter-1/live/data/", port_type: "files" }),
        live("page", [file("live/page.html")], { declared: false, path: "page.html", port_type: "html" }),
        live("only a note", [note("live/film.mp4")], { port_type: "image" }),
      ],
    }),
  });
  expect(rows("live-row")).toEqual({
    "progress": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<file-text: markdown> [progress] live/progress.md‹progress · impl/iter-1/live/progress.md› 1.2 KB <download> [<arrow-up-right> Open progress]",
      "<triangle-alert: Schema not respected>step [2]",
      "state [ok]",
      "<triangle-alert: Schema not respected>owner‹Schema: required› missing",
      "save /runs/r1/artifact?path=impl/iter-1/live/progress.md&download=true",
    ],
    "plan": ["{\"produced\":\"false\",\"pending\":\"true\"}", "plan not produced", "‹plan · not produced›"],
    "before": ["{\"produced\":\"false\",\"pending\":\"true\"}", "before not produced", "‹before · not produced›"],
    "broken": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<file-text: markdown> [broken] live/broken.md‹broken · impl/iter-1/live/broken.md› 1.2 KB <download> [<arrow-up-right> Open broken]",
      "<triangle-alert: Schema not respected>frontmatter‹Schema: not YAML› not YAML",
      "save /runs/r1/artifact?path=impl/iter-1/live/broken.md&download=true",
    ],
    "frames": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<images: image_list> [frames] image_list live/frames/ · 2 images‹frames · impl/iter-1/live/frames/› 2.3 KB <download> [<arrow-up-right> Open frames]",
      "[]‹1.png› []‹2.png›",
      "save /runs/r1/artifact/zip?path=impl/iter-1/live/frames",
      "img /runs/r1/artifact?path=impl/iter-1/live/frames/1.png",
      "img /runs/r1/artifact?path=impl/iter-1/live/frames/2.png",
    ],
    "one": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<images: image_list> [one] image_list live/one/ · 1 image‹one · impl/iter-1/live/one/› 1.2 KB <download> [<arrow-up-right> Open one]",
      "[]‹1.png›",
      "save /runs/r1/artifact/zip?path=impl/iter-1/live/one",
      "img /runs/r1/artifact?path=impl/iter-1/live/one/1.png",
    ],
    "data": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<files: files> [data] files free‹Published by the node without being declared› 2 files · a.csv, b.png‹data · impl/iter-1/live/data/› 2.3 KB <download> [<arrow-up-right> Open data]",
      "Stayed on the Runner MD c.bin.not-shipped.md 90 B‹c.bin.not-shipped.md›",
      "[]‹b.png›",
      "save /runs/r1/artifact/zip?path=impl/iter-1/live/data",
      "_blank /runs/r1/artifact?path=impl/iter-1/live/data/c.bin.not-shipped.md",
      "img /runs/r1/artifact?path=impl/iter-1/live/data/b.png",
    ],
    "page": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<file-code: html> [page] html free‹Published by the node without being declared› page.html‹page · page.html› 1.2 KB <download> [<arrow-up-right> Open page]",
      "save /runs/r1/artifact?path=impl/iter-1/live/page.html&download=true",
    ],
    "only a note": [
      "{\"produced\":\"true\",\"open\":\"true\"}",
      "<file-image: image> [only a note] image live/only a note.md‹only a note · impl/iter-1/live/only a note.md› [<arrow-up-right> Open only a note]",
      "Stayed on the Runner MD film.mp4.not-shipped.md 90 B‹film.mp4.not-shipped.md›",
      "_blank /runs/r1/artifact?path=impl/iter-1/live/film.mp4.not-shipped.md",
    ],
  });
  expect(look(screen.getByTestId("live-section")).slice(0, 1)).toEqual(["[<chevron-down> Live artifacts 9] updated 2 min ago"]);
  // Cards, as the outputs are, produced or not: their name on a line, their fields in a band under it.
  const cards = screen.getAllByTestId("live-row");
  expect([cards.every((el) => el.classList.contains("ri-port--card")), cards[0].querySelector(".ri-port__line [data-testid=live-row-open]") !== null, cards[0].querySelector(".ri-port__fm")?.textContent]).toEqual([true, true, "step2stateokownermissing"]);
  panel.state.pages = [{ name: "draft", run_id: "r1", node_id: "impl", created_at: at("09:51"), guide: null, owner: null, project_id: null, directory: "/tmp" }];
  await event("command_issued", { payload: { command: "page_mount.create" } });
  await settle(1000);
  const sections = ["live-section", "node-pages-section", "node-properties", "prompt-section"].map((id) => screen.getByTestId(id));
  expect([...document.querySelectorAll("*")].filter((el) => sections.includes(el as HTMLElement))).toEqual(sections);
  expect(tones(screen.getByTestId("live-section"))).toEqual([
    "step awaiting awaiting",
    "state done",
    "owner awaiting plain",
    "frontmatter awaiting plain",
  ]);
  const owner = screen.getAllByTestId("live-tag-warning");
  expect([await hint(owner[0].querySelector("button")!), owner.map((el) => el.querySelector("dt")!.title)]).toEqual([
    ["Schema: expected one of: a, b"],
    ["", "Schema: required", "Schema: not YAML"],
  ]);
});

it("a long frontmatter unfolds, each value whole", async () => {
  Object.defineProperty(HTMLElement.prototype, "scrollWidth", { configurable: true, get(this: HTMLElement) { return this.classList.contains("fmv__val") ? this.textContent!.length * 6 : 0; } });
  Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get(this: HTMLElement) { return this.classList.contains("fmv__val") ? 60 : 0; } });
  const out = (summary: string) => io({ outputs: [port("report", "markdown", [file("report/output.md", { frontmatter: { summary, state: "ok" } })])] });
  await open({ io: out("ten chars.") });
  const fold = () => [part("frontmatter-toggle").join(), screen.getByTestId("frontmatter-card").dataset.expanded ?? "folded"];
  const said = [fold()];
  panel.on("GET /runs/*/nodes/*/io", out("eleven char"));
  await settle(2000);
  said.push(fold());
  await click("frontmatter-toggle");
  said.push(fold());
  await click("frontmatter-toggle");
  said.push(fold());
  // The viewer's band folds too.
  panel.on("GET /runs/*/artifact", "---\nsummary: eleven char\nstate: ok\n---\nText");
  await click("port-row-open");
  const band = within(screen.getByRole("dialog")).getByTestId("artifact-frontmatter");
  const inBand = () => [look(band).at(-1), band.dataset.expanded ?? "folded"];
  const viewed = [inBand()];
  for (let i = 0; i < 2; i++) {
    fireEvent.click(within(band).getByTestId("frontmatter-toggle"));
    viewed.push(inBand());
  }
  expect(viewed).toEqual([
    ["[<chevron-down> Unfold the frontmatter]", "folded"],
    ["[<chevron-up> Fold the frontmatter]", "true"],
    ["[<chevron-down> Unfold the frontmatter]", "folded"],
  ]);
  await press(/^Close/);
  Reflect.deleteProperty(HTMLElement.prototype, "scrollWidth");
  Reflect.deleteProperty(HTMLElement.prototype, "clientWidth");
  expect(said).toEqual([
    ["(no frontmatter-toggle)", "folded"],
    ["[<chevron-down> Unfold the frontmatter]", "folded"],
    ["[<chevron-up> Fold the frontmatter]", "true"],
    ["[<chevron-down> Unfold the frontmatter]", "folded"],
  ]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("the panel reads the files again as the node works, once for what is over, and keeps the last on a failure", async () => {
  const reads = async (ms: number) => {
    const before = panel.asked(/\/io\?/).length;
    await settle(ms);
    return panel.asked(/\/io\?/).slice(before).map((r) => r.replace("GET /runs/r1/nodes/impl/io?iter=", "")).join();
  };
  const { node, props } = await open({ node: { iter: 2, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] }, io: io({ outputs: [port("a", "markdown", [])] }) });
  const names = () => screen.queryAllByTestId("port-row").map((el) => el.dataset.port);
  const seenReads: Record<string, string> = {};
  // The event stream is open: every 2 s while it works, for its live artifacts, and at each event of its Run.
  seenReads["running, 4 s"] = await reads(4000);
  await event("node_output", { run_id: "other" });
  seenReads["another Run's event"] = await reads(500);
  await settle(300);
  await event("node_output");
  seenReads["an event"] = await reads(600);
  await node({ status: "completed", completed_at: at("10:01") });
  seenReads["completed, 20 s"] = await reads(20_000);
  seenReads["completed, a minute"] = await reads(60_000);
  // Without it, the panel asks at its own pace.
  panel.socket("/ws").end();
  panel.refuses = () => true;
  await settle(100);
  const paces: Record<string, string> = {};
  for (const status of ["running", "awaiting_user", "stale", "completed", "failed", "stopped", "skipped", "interrupted", "pending", "waiting"] as NodeStatus[]) {
    await node({ status });
    paces[status] = await reads(10_000);
  }
  expect([seenReads, paces]).toEqual([
    { "running, 4 s": "2,2", "another Run's event": "", "an event": "2", "completed, 20 s": "", "completed, a minute": "2,2" },
    {
      "running": "2,2,2,2,2,2,2,2,2,2",
      "awaiting_user": "2,2,2,2,2,2,2,2,2,2",
      "stale": "2,2,2,2,2,2,2,2,2,2",
      "completed": "2,2",
      "failed": "2,2",
      "stopped": "2,2",
      "skipped": "2,2",
      "interrupted": "2,2",
      "pending": "",
      "waiting": "",
    },
  ]);

  // A read that fails keeps what is on screen; a late answer of the iteration left is dropped.
  await node({ status: "running" });
  panel.on("GET /runs/*/nodes/*/io", new Status(500, {}));
  await settle(1000);
  expect(names()).toEqual(["a"]);
  const slow = later(io({ outputs: [port("late", "markdown", [])] }));
  panel.on("GET /runs/*/nodes/*/io", ({ query }: Asked) => (query.iter === "2" ? slow.answer() : io({ outputs: [port("first", "markdown", [])] })));
  await settle(1000);
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  expect(names()).toEqual(["first"]);
  slow.release();
  await settled();
  expect(names()).toEqual(["first"]);
  expect(await reads(10_000)).toBe("");
  // Another node chosen, this one is read no more.
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-2");
  expect(await reads(3000)).toContain("2");
  await props({ selectedNodeId: null });
  expect(await reads(10_000)).toBe("");
});

it("one field alone is a frontmatter", async () => {
  await open({ io: io({ outputs: [port("report", "markdown", [file("report/output.md", { frontmatter: { verdict: "PASS" } })])] }) });
  expect(look(screen.getByTestId("port-row")).slice(1)).toEqual(["verdict [PASS]"]);
});

it("an earlier iteration shows what it read and wrote itself", async () => {
  const brief = (iter: number) => port("brief", "markdown", [file("", { path: `plan/iter-${iter}/output.md` })]);
  await open({ node: { iter: 2, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] }, io: (iter) => ({ inputs: [brief(iter)], outputs: [port("report", "markdown", [])] }) });
  const read = () => screen.getAllByTestId("port-row").filter((el) => el.dataset.kind === "input").map((el) => look(el).join().match(/plan\/iter-\d/)?.[0]);
  const now = read();
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  expect([now, read()]).toEqual([["plan/iter-2"], ["plan/iter-1"]]);
});

it("the prompt is the iteration's, folded at first; it waits for the start and does not outlive the Run", async () => {
  const { node, run, reopen } = await open({ node: { status: "pending" } });
  const said: Record<string, string[]> = {};
  const fold = () => press("Prompt");
  said.folded = part("prompt-section");
  await fold();
  said.pending = part("prompt-section");
  expect(panel.asked(/prompt/)).toEqual([]);
  const slow = later("Add a cart to the shop.\n\n- small");
  panel.on("GET /runs/*/nodes/*/prompt", slow.answer);
  await node({ status: "running" });
  said.loading = part("prompt-section");
  slow.release();
  await settled();
  said.running = [screen.getByTestId("prompt-section").querySelector("pre")!.textContent!];
  panel.on("GET /runs/*/nodes/*/prompt", new Status(404, {}));
  await reopen();
  await fold();
  said.unknown = part("prompt-section");
  // PDO writes it just after the start: it is asked for again every two seconds.
  panel.on("GET /runs/*/nodes/*/prompt", "Written since.");
  await settle(1_900);
  said["still unknown"] = part("prompt-section");
  await settle(100);
  said.written = part("prompt-section");
  await run({ status: "archived" });
  await reopen();
  await fold();
  said.archived = part("prompt-section");
  await fold();
  said["folded again"] = part("prompt-section");
  expect(said).toEqual({
    "folded": ["[<chevron-right> Prompt]"],
    "pending": ["[<chevron-down> Prompt]", "After the node starts"],
    "loading": ["[<chevron-down> Prompt]", "Loading…"],
    "running": ["Add a cart to the shop.\n\n- small"],
    "unknown": ["[<chevron-down> Prompt]", "Loading…"],
    "still unknown": ["[<chevron-down> Prompt]", "Loading…"],
    "written": ["[<chevron-down> Prompt]", "Written since."],
    "archived": ["[<chevron-down> Prompt]", "Not preserved"],
    "folded again": ["[<chevron-right> Prompt]"],
  });
  // An older iteration of a node that has not started its next one still has its prompt.
  await run({ status: "running" });
  panel.on("GET /runs/*/nodes/*/prompt", ({ query }: Asked) => `Lap ${query.iter}`);
  await reopen({ status: "pending", iter: 2, iterations: [iteration(1), iteration(2, { status: "pending", started_at: null, completed_at: null })] });
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  await fold();
  expect(part("prompt-section")).toEqual(["[<chevron-down> Prompt]", "Lap 1"]);
});

it("the prompt on screen is the one of its lap and of its start, or none: never the one read before (CORE-684)", async () => {
  const [first, lost] = [iteration(1), { iter: 2, status: "interrupted" as const, started_at: iteration(1).started_at, completed_at: iteration(1).completed_at }];
  const { node, reopen } = await open({ node: { ...lost, iterations: [first] } });
  const absent = new Status(404, { error: "prompt file not found" });
  const answers = (answer: unknown) => panel.on("GET /runs/*/nodes/*/prompt", answer);
  const lap2 = (status: NodeStatus, started = "09:59") => ({ iter: 2, status, started_at: at(started), completed_at: null, iterations: [first, iteration(2, { status, started_at: at(started), completed_at: null })] });
  const said: [string, string, string][] = [];
  let read = 0;
  const now = (what: string) => {
    const asked = panel.asked(/prompt/).map((line) => line.split("?")[1]);
    said.push([what, part("prompt-section").at(-1)!, asked.slice(read).join(" ")]);
    read = asked.length;
  };
  const pick = async (iter: number) => (fireEvent.click(screen.getByRole("button", { name: /^Iteration/ })), await settled(), click(`iter-option-${iter}`));
  await press("Prompt");
  now("its launch failed");
  await pick(1);
  now("the lap before");
  await pick(2);
  now("back on the failed one");
  answers(absent);
  await node(lap2("running"));
  await press("Prompt"); // the panel makes room for the terminal, its sections as at first
  now("started from elsewhere, not written yet");
  answers("Try again.");
  await settle(2_000);
  now("two seconds later");
  answers(absent);
  await node(lap2("completed"));
  now("over, its file gone since");
  const slow = later("From scratch.");
  answers(slow.answer);
  await node(lap2("running", "10:00"));
  now("restarted on the same lap");
  slow.release();
  await settled();
  now("read");
  answers(absent);
  await node({ ...lost, iterations: [first] });
  await node(lap2("running", "10:01"));
  now("started, not written yet");
  answers("Just in time.");
  await node(lap2("completed", "10:01"));
  now("over before it could be read");
  answers(absent);
  await reopen(lap2("stopped", "10:02"));
  await press("Prompt");
  now("over, none was written");
  answers(new Status(500, { error: "disk" }));
  await reopen(lap2("stopped", "10:03"));
  await press("Prompt");
  now("over, it could not be read");
  expect(said).toEqual([
    ["its launch failed", "No prompt", ""],
    ["the lap before", "Add the cart.", "iter=1"],
    ["back on the failed one", "No prompt", ""],
    ["started from elsewhere, not written yet", "Loading…", "iter=2"],
    ["two seconds later", "Try again.", "iter=2"],
    ["over, its file gone since", "Try again.", "iter=2"],
    ["restarted on the same lap", "Loading…", "iter=2"],
    ["read", "From scratch.", ""],
    ["started, not written yet", "Loading…", "iter=2"],
    ["over before it could be read", "Just in time.", "iter=2"],
    ["over, none was written", "No prompt", "iter=2"],
    ["over, it could not be read", "Loading…", "iter=2"],
  ]);
});

it("the properties say what the iteration on screen ran on", async () => {
  const { node } = await open({ node: { harness: "claude", isolated_worktree: false, iter: 2, iterations: [iteration(1, { status: "failed" }), iteration(2, { status: "running", started_at: at("09:50"), completed_at: null })] } });
  const said: Record<string, string[]> = { "the last one": part("node-properties") };
  said.dates = [...(await hint(screen.getByTestId("node-started")))];
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  await click("iter-option-1");
  said["the first one"] = part("node-properties");
  for (const status of ["pending", "waiting", "stopped", "skipped", "stale", "interrupted"] as NodeStatus[]) {
    await node({ status, iter: 1, iterations: [], completed_at: at("09:59") });
    said[status] = part("node-properties");
  }
  await node({ iterations: [iteration(1, { status: "interrupted", started_at: at("09:50"), completed_at: at("09:59") })] });
  said["interrupted at work"] = part("node-properties");
  expect(said).toEqual({
    "the last one": [
      "[<chevron-down> Properties]",
      "Status <loader-circle: Running>Running",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-2",
      "Started 10 min ago",
    ],
    "dates": ["Tue 1 Dec 2026, 09:50:00"],
    "the first one": [
      "[<chevron-down> Properties]",
      "Status <circle-x: Failed>Failed",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-1",
      "Started 9 h ago",
      "Ended 8 h ago",
    ],
    "pending": [
      "[<chevron-down> Properties]",
      "Status <circle: Pending>Pending",
      "Agent claude",
      "Worktree run",
      "Started 10 min ago",
      "Ended 1 min ago",
    ],
    // A lap that never started, waiting for a place or its launch failed: the node's dates are the lap before's (CORE-684).
    "waiting": ["[<chevron-down> Properties]", "Status <hourglass: Waiting>Waiting", "Agent claude", "Worktree run"],
    "stopped": [
      "[<chevron-down> Properties]",
      "Status <circle-stop: Stopped>Stopped",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-1",
      "Started 10 min ago",
      "Ended 1 min ago",
    ],
    "skipped": [
      "[<chevron-down> Properties]",
      "Status <circle-arrow-right: Skipped>Skipped",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-1",
      "Started 10 min ago",
      "Ended 1 min ago",
    ],
    "stale": [
      "[<chevron-down> Properties]",
      "Status <clock: Stale>Stale",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-1",
      "Started 10 min ago",
      "Ended 1 min ago",
    ],
    "interrupted": ["[<chevron-down> Properties]", "Status <circle-slash: Interrupted>Interrupted", "Agent claude", "Worktree run", "Session pdo-r1-impl-iter-1"],
    "interrupted at work": [
      "[<chevron-down> Properties]",
      "Status <circle-slash: Interrupted>Interrupted",
      "Agent claude",
      "Worktree run",
      "Session pdo-r1-impl-iter-1",
      "Started 10 min ago",
      "Ended 1 min ago",
    ],
  });
});

it("what the node's worktree was given is said under its header, frozen at its start (#649)", async () => {
  const { node } = await open({ node: { isolated_worktree: true, provisioning: { copy: [".env"], hardlink: [], symlink: [] }, provisioning_frozen_at: at("09:49:30") } });
  expect(part("provisioning-isolated_node")).toEqual([
    "[Provisioning]",
    "[<chevron-right>] 0 inherited · 1 at this level 🔒 frozen at 09:49:30 · reused on restart",
  ]);
  await press(/^Provisioning/);
  expect(screen.getByRole("textbox", { name: "Copy patterns" })).toHaveAttribute("readonly");
  expect(part("provisioning-isolated_node")).toEqual([
    "[Provisioning]",
    "[<chevron-down>] 0 inherited · 1 at this level 🔒 frozen at 09:49:30 · reused on restart",
    "Instance · 0 Project · 0 Run · 0 Node · 1 [<info> About provisioning levels]",
    "copy[<info> About copy]",
    "No inherited rules",
    "{Copy patterns: .env}",
    "·",
    "hardlink[<info> About hardlink]",
    "No inherited rules",
    "{Hardlink patterns: (one pattern per line",
    "!path excludes)}",
    "symlink[<info> About symlink]",
    "No inherited rules",
    "{Symlink patterns: (one pattern per line",
    "!path excludes)}",
    "Resolved plan · frozen",
    "0 paths added · 0 Git paths skipped",
  ]);
  await node({ provisioning: undefined, provisioning_frozen_at: undefined });
  expect(part("provisioning-isolated_node")).toEqual(["(no provisioning-isolated_node)"]);
});

it("an extension adds a tab to the node and marks its ports (ADR-0081)", async () => {
  const seenBy: unknown[] = [];
  setBundleLoader(async () => ({
    Tab: ({ entity }: TabProps) => <p>{`tab of ${entity?.id} ${entity?.name ?? ""}`}</p>,
    Mark: ({ context }: DecorationProps) => (seenBy.push((context as PortItemContext).port), (<i>mark {(context as PortItemContext).entity.id}</i>)),
  }));
  await open({
    io: io({ outputs: [port("report", "markdown", [file("report/output.md")])], inputs: [port("in", "html", [])] }),
    ext: [
      {
        id: "demo", name: "Demo", version: "1.0.0",
        ui: { bundle_url: "/ext/demo/ui.js", react_major: 19, ui_module_major: null, commands: [], locations: [], contributions: [{ location: "node/detail", id: "tab", label: "Demo tab", type: "tab", component: "Tab" }, { location: "port/item", id: "mark", label: "Mark", type: "decoration", component: "Mark" }] },
      },
    ],
  });
  expect([part("detail-tabs-bar"), screen.getAllByTestId("port-row").map((el) => look(el)[0])]).toEqual([
    ["[on <arrow-left-right> I/O] [<message-square> Transcript] [Demo tab]", "[<check>Approve]"],
    [
      "<file-text: markdown> [report] mark impl/report impl/iter-1/report/output.md 1.2 KB written 5 min ago [<copy> Copy raw file] <download> [<arrow-up-right> Open report]",
      "<file-code: html> in html mark impl/in",
    ],
  ]);
  expect(Object.values(Object.fromEntries(seenBy.map((p) => [JSON.stringify(p), p])))).toEqual([
    { run: "r1", node: "impl", name: "report", direction: "output", type: "markdown" },
    { run: "r1", node: "impl", name: "in", direction: "input", type: "html" },
  ]);
  fireEvent.click(screen.getByText("mark impl/report"));
  await settled();
  expect(screen.queryByRole("dialog")).toBeNull();
  await tab("Demo tab");
  expect(part("details-pane")).toEqual([
    "[<arrow-left-right> I/O] [<message-square> Transcript] [on Demo tab]",
    "[<check>Approve]",
    "tab of impl Implement",
  ]);
  await tab("I/O");
  expect(screen.getAllByTestId("port-row")).toHaveLength(2);
});

it("a screen reader hears what each part of the panel is", async () => {
  await open({
    node: { cost: { usd: 1.5, partial: false } as never },
    transcript: thread(says("Go", "prompt"), calls("Bash", "ls"), says("Done.")),
    io: io({
      inputs: [port("brief", "markdown", [file("brief/output.md", { frontmatter: { state: "ok" } })])],
      outputs: [port("report", "markdown", [file("report/output.md")]), port("shots", "image", [file("shots/a.png")]), port("bundle", "files", [file("bundle/a.csv")])],
      live: [live("progress", [file("live/progress.md")], { updated_at: at("09:58") })],
    }),
  });
  const parts = (root: Element = document.body) =>
    [...root.querySelectorAll("[role], [aria-label], [aria-expanded], img")]
      .filter((el) => !el.closest(".xterm"))
      .map((el) => [el.getAttribute("role") ?? el.tagName.toLowerCase(), el.getAttribute("aria-label") ?? el.getAttribute("alt"), el.getAttribute("aria-expanded") && `expanded ${el.getAttribute("aria-expanded")}`].filter(Boolean).join(" "));
  // An output is drawn as a card, an input as a line; a dated one lets its path give way to the date.
  expect(screen.getAllByTestId("port-row").map((el) => [el.dataset.kind, el.classList.contains("ri-port--card"), el.querySelector(".ri-port__where--yield") !== null])).toEqual([["output", true, true], ["output", true, true], ["output", true, true], ["input", false, false]]);
  expect(document.querySelector(".ri-dur")!.textContent).toBe("10m 0s total");
  expect(document.querySelector(".ri-dur__unit")?.textContent).toBe("total");
  // Side by side in one line: the word, a space, the date.
  expect(screen.getAllByTestId("port-written")[0].closest(".ri-port__date")!.textContent).toMatch(/^written \d/);
  expect(await hint(screen.getAllByTestId("port-written")[0])).toEqual(["WrittenTue 1 Dec 2026, 09:55:00"]);
  expect(parts()).toEqual([
    "img Running",
    "button 10m 0s total. Click to show active time",
    "button Copy node id",
    "toolbar Node actions",
    "button Retry",
    "button Stop",
    "tablist Session view",
    "tab Terminal",
    "tab Conversation",
    "button Import files into this node",
    "button Copy selection",
    "button Expand terminal",
    "button Detach to OS terminal",
    "img Running",
    "button tmux session: pdo-r1-impl-iter-1 (click to copy, for tmux attach -t)",
    "separator",
    "tablist Node details",
    "tab",
    "tab",
    "tabpanel",
    "button expanded true",
    "img markdown",
    "button Open report",
    "button Copy raw file",
    "a Download",
    "button Open report",
    "img image",
    "button Open shots",
    "a Download",
    "button Open shots",
    "img a.png",
    "img files",
    "button Open bundle",
    "button Open bundle",
    "button expanded true",
    "img live",
    "img markdown",
    "button Open progress",
    "a Download progress",
    "button Open progress",
    "button expanded true",
    "img markdown",
    "button Open brief",
    "a Download",
    "button Open brief",
    "button expanded true",
    "img Running",
    "button expanded false",
  ]);
  await tab("Transcript");
  const calls_ = parts(screen.getByTestId("transcript-tool"));
  expect(calls_).toEqual(["button expanded false"]);
});
