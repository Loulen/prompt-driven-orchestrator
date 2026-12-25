import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import type { FileInfo, NodeIO, PortIO } from "./api/nodes";
import MarkdownArtifactModal from "./components/MarkdownArtifactModal";
import { ARROW_KEY_OWNERS } from "./components/artifacts/useArtifactFrame";
import { dismissTransientOverlays } from "../lib/overlays";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { clickBackdrop } from "../test/clickBackdrop";
import { type Asked, later, settle, Status } from "../test/daemon";
import { aroundEachPanel, at, click, copied, hint, iteration, key, look, open, panel, press, settled } from "../test/nodePanel";

/** An artifact opened from its node: what each kind of file shows, its pages, its copy, its frame. */
aroundEachPanel();
beforeEach(resetModalFrameMemory);

const file = (path: string, over: Partial<FileInfo> = {}): FileInfo => ({ path: `impl/iter-1/${path}`, exists: true, size: 1200, frontmatter: null, ...over });
const port = (name: string, port_type: PortIO["port_type"], files: FileInfo[]): PortIO => ({ port: name, repeated: false, port_type, files, missing: false });
const viewer = () => screen.getByRole("dialog");
const body = () => viewer().querySelector<HTMLElement>(".art__body")!;
/** The title bar, without the zoom and Expand every modal has; then the body. */
const page = () => look(viewer()).filter((line) => !/Zoom in|Zoom out|^100%$|Expand/.test(line));
const links = (root: Element) => [...root.querySelectorAll("a")].map((a) => [a.hasAttribute("download") && "save", a.target, a.rel, decodeURIComponent(a.getAttribute("href")!)].filter(Boolean).join(" "));
const text = ({ query }: Asked) => `Read ${query.path}`;
const openPort = async (name: string) => (fireEvent.click(screen.getAllByTestId("port-row-open").find((el) => el.textContent === name)!), settled());

it("a markdown artifact is a document: its fields in the file's order, then its text and its links", async () => {
  const frontmatter = { url: "https://example.org/r", reviewers: ["alice", "bob"], late: "not in the file", verdict: "PASS" };
  await open({ io: { outputs: [port("review", "markdown", [file("review/output.md", { frontmatter })])] } });
  const raw = "---\nverdict: PASS\nreviewers:\n  - alice\n  - bob\n\"url\": https://example.org/r\n---\n\n# Review\n\n| a | b |\n|---|---|\n| 1 | ~~2~~ |\n\n[out](https://example.org) [page](#/ext/pm/board) [near](other.md)\n\n```ts\nconst x = 1;\n```\n";
  panel.on("GET /runs/*/artifact", raw);
  await openPort("review");
  expect(page()).toEqual([
    "<file-text> review impl/iter-1/review/output.md <download> [<copy> Copy raw file]",
    "verdict [PASS]",
    "reviewers [alice, bob]",
    "url [https://example.org/r] <arrow-up-right>",
    "late [not in the file]",
    "Review",
    "a b",
    "1 2",
    "out page near",
    "const x = 1;",
    "Add a cart · markdown · 1.2 kB",
  ]);
  expect(within(viewer()).getByRole("link", { name: "Open url" })).toHaveAttribute("href", "https://example.org/r");
  expect(links(viewer())).toEqual([
    "save /runs/r1/artifact?path=impl/iter-1/review/output.md&download=true",
    "_blank noopener noreferrer https://example.org/r",
    "_blank noreferrer https://example.org",
    "#/ext/pm/board",
    "other.md",
  ]);
  expect([body().querySelector("pre")!.innerHTML, body().querySelector("del")!.textContent, body().querySelectorAll("td").length]).toEqual([
    "<code class=\"language-ts\">const x = 1;\n</code>",
    "2",
    2,
  ]);
  expect(Object.fromEntries([...body().querySelectorAll<HTMLElement>(".fmv__item")].map((el) => [el.querySelector("dt")!.textContent, `${el.querySelector("button")!.dataset.st ?? "plain"}${el.dataset.wide ? ", wide" : ""}`]))).toEqual({
    "verdict": "done",
    "reviewers": "plain",
    "url": "plain",
    "late": "plain",
  });
  // A value is copied by a click, and the file is copied as it is written, its fields included.
  const values = screen.getAllByTestId("frontmatter-value").filter((el) => body().contains(el));
  fireEvent.click(values[1]);
  await settled();
  expect(look(body()).slice(0, 5)).toEqual([
    "verdict [PASS]",
    "reviewers [alice, bob] ✓ Copied",
    "url [https://example.org/r] <arrow-up-right>",
    "late [not in the file]",
    "Review",
  ]);
  expect(screen.getByRole("status")).toHaveTextContent("Copied");
  await click("artifact-copy");
  expect(look(screen.getByTestId("artifact-copy"))).toEqual(["[<check> Copied!]"]);
  expect(copied).toEqual(["alice, bob", raw]);
  await settle(1500);
  expect(look(screen.getByTestId("artifact-copy"))).toEqual(["[<copy> Copy raw file]"]);
  navigator.clipboard.writeText = async () => Promise.reject(new Error("denied"));
  fireEvent.click(values[0]);
  await click("artifact-copy");
  expect([look(screen.getByTestId("artifact-copy")), await hint(screen.getByTestId("artifact-copy")), look(body())[0]]).toEqual([
    ["[<x> Copy failed]"],
    ["Clipboard access was refused by the browser"],
    "verdict [PASS] Copy failed",
  ]);
  expect(screen.getByRole("alert")).toHaveTextContent("Copy failed");
});

it("each kind of file has its own page, from the wait to what is missing", async () => {
  const kinds: Record<string, [PortIO["port_type"], string]> = {
    markdown: ["markdown", "output.md"], html: ["html", "output.html"], image: ["image", "output.png"], image_list: ["image_list", "1.png"],
    "files, a picture": ["files", "a.PNG"], "files, a table": ["files", "rows.csv"], "files, a note": ["files", "notes.MD"], "files, anything else": ["files", "report.pdf"],
  };
  const outputs = Object.entries(kinds).map(([name, [type, path]]) => port(name, type, [file(path)]));
  await open({ node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] }, io: { outputs } });
  /** The page, what it draws and where it leads. */
  const shown = () => [...look(body()), ...[...body().querySelectorAll("img")].map((img) => `img ${img.getAttribute("src")} (${img.alt})`), ...[...body().querySelectorAll("iframe")].map((frame) => `page of ${frame.title}`), ...links(body())].join(" | ");
  const said: Record<string, unknown> = {};
  for (const [name, [type]] of Object.entries(kinds)) {
    const [io, content] = [later({ inputs: [], live: [], outputs } satisfies NodeIO), later("# Plan\n\n<b>a</b>,b")];
    panel.on("GET /runs/*/nodes/*/io", io.answer);
    panel.on("GET /runs/*/artifact", content.answer);
    const before = panel.asked(/artifact/).length;
    await openPort(name);
    const steps = [shown()];
    io.release();
    await settled();
    if (type === "files") steps.push(shown());
    content.release();
    await settled();
    steps.push(shown());
    const bar = page()[0].replace(/^.*Next iteration\] ?/, "");
    const reads = panel.asked(/artifact/).slice(before);
    panel.on("GET /runs/*/artifact", new Status(500, { error: "disk" }));
    panel.on("GET /runs/*/nodes/*/io", { inputs: [], live: [], outputs: [port(name, type, [file("gone", { path: `gone/${kinds[name][1]}`, exists: false, size: null })])] });
    await press("Previous iteration");
    steps.push(shown());
    const missing = page()[0].replace(/^.*Next iteration\] ?/, "");
    panel.on("GET /runs/*/nodes/*/io", { inputs: [], live: [], outputs });
    await press("Next iteration");
    if (type !== "html") steps.push(shown());
    // What could not be read cannot be copied either.
    if (type === "markdown") expect(page()[0]).toContain("[off <copy> Copy raw file]");
    panel.on("GET /runs/*/nodes/*/io", new Status(500));
    await press("Previous iteration");
    steps.push(shown());
    said[name] = { steps, bar, missing, reads };
    await press(/^Close/);
  }
  expect(panel.asked(/artifact.*gone/)).toEqual([]);
  expect(said).toEqual({
    "markdown": {
      "steps": ["Loading...", "Plan | <b>a</b>,b", "File does not exist yet.", "Could not load content.", "File does not exist yet."],
      "bar": "<download> [<copy> Copy raw file]",
      "missing": "[off <copy> Copy raw file]",
      "reads": ["GET /runs/r1/artifact?path=impl/iter-1/output.md"],
    },
    "html": {
      "steps": ["Loading...", "page of html", "File does not exist yet.", "File does not exist yet."],
      "bar": "<download> [<copy> Copy raw file]",
      "missing": "[off <copy> Copy raw file]",
      "reads": ["GET /runs/r1/artifact?path=impl/iter-1/output.html"],
    },
    "image": {
      "steps": [
        "Loading...",
        "[ Open output.png] output.png | img /runs/r1/artifact?path=impl%2Fiter-1%2Foutput.png (output.png)",
        "No image files yet.",
        "[ Open output.png] output.png | img /runs/r1/artifact?path=impl%2Fiter-1%2Foutput.png (output.png)",
        "No image files yet.",
      ],
      "bar": "<download>",
      "missing": "",
      "reads": [],
    },
    "image_list": {
      "steps": [
        "Loading...",
        "[ Open 1.png] 1.png | img /runs/r1/artifact?path=impl%2Fiter-1%2F1.png (1.png)",
        "No image files yet.",
        "[ Open 1.png] 1.png | img /runs/r1/artifact?path=impl%2Fiter-1%2F1.png (1.png)",
        "No image files yet.",
      ],
      "bar": "<download>",
      "missing": "",
      "reads": [],
    },
    "files, a picture": {
      "steps": [
        "Loading...",
        "img /runs/r1/artifact?path=impl%2Fiter-1%2Fa.PNG (a.PNG)",
        "img /runs/r1/artifact?path=impl%2Fiter-1%2Fa.PNG (a.PNG)",
        "No file yet.",
        "img /runs/r1/artifact?path=impl%2Fiter-1%2Fa.PNG (a.PNG)",
        "No file yet.",
      ],
      "bar": "<download>",
      "missing": "",
      "reads": [],
    },
    "files, a table": {
      "steps": ["Loading...", "Loading...", "# Plan | <b>a</b>,b", "No file yet.", "Could not load content.", "No file yet."],
      "bar": "<download> [<copy> Copy raw file]",
      "missing": "[off <copy> Copy raw file]",
      "reads": ["GET /runs/r1/artifact?path=impl/iter-1/rows.csv"],
    },
    "files, a note": {
      "steps": ["Loading...", "Loading...", "Plan | <b>a</b>,b", "File does not exist yet.", "Could not load content.", "No file yet."],
      "bar": "<download> [<copy> Copy raw file]",
      "missing": "[off <copy> Copy raw file]",
      "reads": ["GET /runs/r1/artifact?path=impl/iter-1/notes.MD"],
    },
    "files, anything else": {
      "steps": [
        "Loading...",
        "No preview for this format. Download report.pdf | save /runs/r1/artifact?path=impl/iter-1/report.pdf&download=true",
        "No preview for this format. Download report.pdf | save /runs/r1/artifact?path=impl/iter-1/report.pdf&download=true",
        "No file yet.",
        "No preview for this format. Download report.pdf | save /runs/r1/artifact?path=impl/iter-1/report.pdf&download=true",
        "No file yet.",
      ],
      "bar": "<download>",
      "missing": "",
      "reads": [],
    },
  });
});

it("the html of an agent runs nothing in PDO (#333, ADR-0028)", async () => {
  await open({ io: { outputs: [port("report", "html", [file("report/output.html")])] } });
  const html = '---\n<h1>Report</h1><script>window.pwned = 1</script><img src=x onerror="window.pwned = 1">';
  panel.on("GET /runs/*/artifact", html);
  await openPort("report");
  const frame = viewer().querySelector("iframe")!;
  expect([frame.getAttribute("sandbox"), frame.getAttribute("srcdoc"), frame.title, frame.hasAttribute("src")]).toEqual(["", html, "report", false]);
  expect([viewer().querySelector("h1, script"), "pwned" in window]).toEqual([null, false]);
  await click("artifact-copy");
  expect(copied).toEqual([html]);
});

it("the arrows go through the files, then the iterations, whatever the order the answers come in", async () => {
  const files = (iter: number) => ["a.csv", "b.csv"].map((name) => file("", { path: `impl/iter-${iter}/out/${name}` }));
  await open({
    node: { iter: 3, status: "completed", completed_at: at("03:02:05"), iterations: [iteration(3), iteration(1), iteration(2)] },
    io: (iter) => ({ outputs: [port("other", "files", [file("other.csv")]), port("out", "files", files(iter))] }),
  });
  panel.on("GET /runs/*/artifact", text);
  await openPort("out");
  const said: string[] = [];
  const say = (what: string) => said.push(`${what}: ${page()[0].match(/iter \d of \d|file \d of \d/g)?.join(", ")}: ${look(body())}${(screen.getByTestId("artifact-copy") as HTMLButtonElement).disabled ? ", no copy" : ""}`);
  const arrow = async (name: "ArrowLeft" | "ArrowRight") => (await key({ key: name }, document.body), settled());
  say("opened");
  for (const name of ["ArrowRight", "ArrowRight", "ArrowLeft", "ArrowLeft", "ArrowRight", "ArrowRight", "ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowLeft"] as const) {
    await arrow(name);
    say(name);
  }
  // The text of a file left behind comes last: the file on screen keeps its own.
  const slow = later("Read too late");
  panel.on("GET /runs/*/artifact", (asked: Asked) => (asked.query.path.endsWith("b.csv") ? slow.answer() : text(asked)));
  await press("Next file");
  say("b.csv is slow");
  await press("Previous file");
  say("back to a.csv");
  slow.release();
  await settled();
  say("b.csv came");
  // The files of an iteration left behind come last: the iteration on screen keeps its own.
  const late = later({ inputs: [], live: [], outputs: [port("out", "files", files(2))] } satisfies NodeIO);
  const io = (iter: number) => ({ inputs: [], live: [], outputs: [port("out", "files", files(iter))] });
  panel.on("GET /runs/*/nodes/*/io", ({ query }: Asked) => (query.iter === "2" ? late.answer() : io(Number(query.iter))));
  await press("Next iteration");
  say("iteration 2 is slow");
  await press("Next iteration");
  say("iteration 3");
  late.release();
  await settled();
  say("iteration 2 came");
  expect(said).toEqual([
    "opened: iter 3 of 3, file 1 of 2: Read impl/iter-3/out/a.csv",
    "ArrowRight: iter 3 of 3, file 2 of 2: Read impl/iter-3/out/b.csv",
    "ArrowRight: iter 3 of 3, file 2 of 2: Read impl/iter-3/out/b.csv",
    "ArrowLeft: iter 3 of 3, file 1 of 2: Read impl/iter-3/out/a.csv",
    "ArrowLeft: iter 2 of 3, file 1 of 2: Read impl/iter-2/out/a.csv",
    "ArrowRight: iter 2 of 3, file 2 of 2: Read impl/iter-2/out/b.csv",
    "ArrowRight: iter 3 of 3, file 1 of 2: Read impl/iter-3/out/a.csv",
    "ArrowLeft: iter 2 of 3, file 1 of 2: Read impl/iter-2/out/a.csv",
    "ArrowLeft: iter 1 of 3, file 1 of 2: Read impl/iter-1/out/a.csv",
    "ArrowLeft: iter 1 of 3, file 1 of 2: Read impl/iter-1/out/a.csv",
    "ArrowLeft: iter 1 of 3, file 1 of 2: Read impl/iter-1/out/a.csv",
    "b.csv is slow: iter 1 of 3, file 2 of 2: Loading..., no copy",
    "back to a.csv: iter 1 of 3, file 1 of 2: Read impl/iter-1/out/a.csv",
    "b.csv came: iter 1 of 3, file 1 of 2: Read impl/iter-1/out/a.csv",
    "iteration 2 is slow: iter 2 of 3, file 1 of 2: Loading..., no copy",
    "iteration 3: iter 3 of 3, file 1 of 2: Read impl/iter-3/out/a.csv",
    "iteration 2 came: iter 3 of 3, file 1 of 2: Read impl/iter-3/out/a.csv",
  ]);
  // The keys of a control are its own.
  const owners = ['<input>', "<textarea></textarea>", "<select></select>", '<p contenteditable="true"></p>', ...["radio", "radiogroup", "slider", "listbox", "option", "menu", "menuitem"].map((role) => `<i role="${role}"></i>`)];
  const before = page()[0];
  for (const html of owners) {
    const holder = body().appendChild(document.createElement("div"));
    holder.innerHTML = html;
    expect(holder.firstElementChild!.matches(ARROW_KEY_OWNERS)).toBe(true);
    await key({ key: "ArrowRight" }, holder.firstElementChild!);
    await settled();
    expect(page()[0], html).toBe(before);
    holder.remove();
  }
});

it("an artifact being read stays on screen while its node goes on", async () => {
  const running = { status: "running", completed_at: null } as const;
  const ui = await open({ node: { iter: 2, iterations: [iteration(1), iteration(2, running)] }, io: (iter) => ({ outputs: [port("out", "markdown", [file("", { path: `impl/iter-${iter}/out.md` })])] }) });
  panel.on("GET /runs/*/artifact", text);
  await openPort("out");
  await press("Previous iteration");
  const said = [page()];
  const [reads, artifacts] = [panel.asked(/io\?iter=1/).length, panel.asked(/artifact/).length];
  await ui.node({ iter: 3, iterations: [iteration(1), iteration(2), iteration(3, running)] });
  await settle(5000);
  said.push(page());
  expect([panel.asked(/io\?iter=1/).length - reads, panel.asked(/artifact/).length - artifacts]).toEqual([0, 0]);
  await press("Next iteration");
  await press("Next iteration");
  said.push(page());
  expect(said).toEqual([
    [
      "<file-text> out impl/iter-1/out.md [off <chevron-left> Previous iteration] iter 1 of 2 [<chevron-right> Next iteration] <download> [<copy> Copy raw file]",
      "Read impl/iter-1/out.md",
      "Add a cart · impl · iter 1 · markdown · 1.2 kB",
    ],
    [
      "<file-text> out impl/iter-1/out.md [off <chevron-left> Previous iteration] iter 1 of 3 [<chevron-right> Next iteration] <download> [<copy> Copy raw file]",
      "Read impl/iter-1/out.md",
      "Add a cart · impl · iter 1 · markdown · 1.2 kB",
    ],
    [
      "<file-text> out impl/iter-3/out.md [<chevron-left> Previous iteration] iter 3 of 3 [off <chevron-right> Next iteration] <download> [<copy> Copy raw file]",
      "Read impl/iter-3/out.md",
      "Add a cart · impl · iter 3 · markdown · 1.2 kB",
    ],
  ]);
});

it("an artifact is copied only once its own text is there", async () => {
  await open({ io: { outputs: [port("out", "markdown", [file("a.md"), file("b.md")])] } });
  const slow = later("The second.");
  panel.on("GET /runs/*/artifact", ({ query }: Asked) => (query.path.endsWith("b.md") ? slow.answer() : "The first."));
  await openPort("out");
  const said = [page()];
  await press("Next file");
  said.push(page());
  await click("artifact-copy");
  slow.release();
  await settled();
  said.push(page());
  await click("artifact-copy");
  expect(said).toEqual([
    [
      "<file-text> out impl/iter-1/a.md [off <chevron-left> Previous file] file 1 of 2 [<chevron-right> Next file] <download> [<copy> Copy raw file]",
      "The first.",
      "Add a cart · markdown · 1.2 kB",
    ],
    [
      "<file-text> out impl/iter-1/b.md [<chevron-left> Previous file] file 2 of 2 [off <chevron-right> Next file] <download> [off <copy> Copy raw file]",
      "The first.",
      "Add a cart · markdown · 1.2 kB",
    ],
    [
      "<file-text> out impl/iter-1/b.md [<chevron-left> Previous file] file 2 of 2 [off <chevron-right> Next file] <download> [<copy> Copy raw file]",
      "The second.",
      "Add a cart · markdown · 1.2 kB",
    ],
  ]);
  expect(copied).toEqual(["The second."]);
  // « Copied! » waits for the clipboard, and is said again for a second copy.
  const button = () => look(screen.getByTestId("artifact-copy")).join();
  const wrote = later(undefined);
  navigator.clipboard.writeText = wrote.answer;
  await settle(1500);
  await click("artifact-copy");
  const steps = [button()];
  wrote.release();
  await settled();
  steps.push(button());
  await settle(1000);
  await click("artifact-copy");
  await settle(1000);
  steps.push(button());
  await settle(500);
  steps.push(button());
  expect(steps).toEqual(["[<copy> Copy raw file]", "[<check> Copied!]", "[<check> Copied!]", "[<copy> Copy raw file]"]);
  // Over plain http there is no Clipboard API: the older command copies what is selected.
  Object.defineProperty(navigator, "clipboard", { value: undefined, configurable: true });
  document.execCommand = (command) => {
    const field = document.activeElement as HTMLTextAreaElement;
    copied.push(`${command}: ${field.value.slice(field.selectionStart, field.selectionEnd)}`);
    return true;
  };
  await click("artifact-copy");
  Reflect.deleteProperty(document, "execCommand");
  expect([button(), copied]).toEqual(["[<check> Copied!]", ["The second.", "copy: The second."]]);
});

it("a live artifact of a component is drawn by the catalogue, its table sorted by its headers (CORE-467)", async () => {
  await open({ io: { live: [{ name: "results", port_type: "markdown", declared: true, path: "impl/iter-1/live/results.md", files: [file("live/results.md")], schema_warnings: [], updated_at: null }] } });
  panel.on("GET /runs/*/artifact", 'Before.\n\n```openui\nroot = Table(["Name", "Score"], [["n10", 9], ["", 1], ["N2", 10], ["n2", ""], ["b"]], "Results")\n```\n');
  await click("live-row-open");
  expect(look(body())).toEqual(["Before.", "Results", "[Name] [Score]", "n10 9", "1", "N2 10", "n2", "b"]);
  const table = () => [...body().querySelectorAll("tr")].map((tr) => [...tr.children].map((cell) => `${cell.textContent}${{ ascending: " up", descending: " down" }[cell.getAttribute("aria-sort") ?? ""] ?? ""}`).join(" | "));
  const said = [table()];
  for (const header of ["Name", "Name", "Name", "Score", "Score", "Name"]) {
    await press(new RegExp(`^${header}`));
    said.push(table());
  }
  expect(said).toEqual([
    ["Name | Score", "n10 | 9", " | 1", "N2 | 10", "n2 | ", "b | "],
    ["Name up | Score", "b | ", "N2 | 10", "n2 | ", "n10 | 9", " | 1"],
    ["Name down | Score", "n10 | 9", "N2 | 10", "n2 | ", "b | ", " | 1"],
    ["Name | Score", "n10 | 9", " | 1", "N2 | 10", "n2 | ", "b | "],
    ["Name | Score up", " | 1", "n10 | 9", "N2 | 10", "n2 | ", "b | "],
    ["Name | Score down", "N2 | 10", "n10 | 9", " | 1", "n2 | ", "b | "],
    ["Name up | Score", "b | ", "N2 | 10", "n2 | ", "n10 | 9", " | 1"],
  ]);
});

it("a form read in the viewer stays blank and open, and cannot be sent from there: nobody would hear it", async () => {
  await open({ io: { live: [{ name: "ask", port_type: "markdown", declared: true, path: "impl/iter-1/live/ask.md", files: [file("live/ask.md")], schema_warnings: [], updated_at: null }] } });
  panel.on("GET /runs/*/artifact", '```openui\nroot = Form([{name: "env", label: "Environment", type: "choice", options: ["staging", "prod"]}], "Deploy")\n```\n');
  await click("live-row-open");
  expect([look(body()), screen.getByTestId("injected-form").dataset.state]).toEqual([["Deploy", "Environment", "{Environment: (Choose…) | staging | prod}", "[<chevron-right>Comment] [off Submit]"], undefined]);
  expect(screen.getByRole("combobox")).toBeEnabled();
});

it("the viewer keeps its zoom and its size from an artifact to the next, « What's new » its own (CORE-418)", async () => {
  await open({
    node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] },
    io: (iter) => ({ outputs: [port("out", "markdown", [file("", { path: `${iter}/out.md` })]), port("page", "html", [file("page.html")])] }),
  });
  panel.on("GET /runs/*/artifact", text);
  const opener = screen.getAllByTestId("port-row-open")[0];
  act(() => opener.focus());
  await openPort("out");
  const said: Record<string, unknown> = {};
  const say = (what: string, el = viewer()) =>
    (said[what] = [
      el.classList.value.split(" ").filter((c) => /^(art|d-framed)/.test(c)).join(" "),
      ...[".art__head", ".art__body", ".art__foot"].map((part) => el.querySelector<HTMLElement>(part)?.style.getPropertyValue("zoom") || "-"),
      "maximised" in el.dataset ? "enlarged" : `${el.querySelectorAll("[data-grip]").length} grips`,
      document.activeElement === el ? "focused" : document.activeElement!.tagName,
    ].join(" "));
  say("opened");
  const bars = [look(viewer())];
  await key({ key: "=", ctrlKey: true });
  say("zoomed");
  fireEvent.doubleClick(screen.getByTestId("artifact-copy"));
  say("a button of the title bar double-clicked");
  fireEvent.doubleClick(viewer().querySelector(".art__head")!);
  say("the title bar double-clicked");
  bars.push(look(viewer()));
  // The arrow clicked turns disabled under the focus: the viewer takes it back, and its shortcuts with it.
  const previous = screen.getByRole("button", { name: "Previous iteration" });
  act(() => previous.focus());
  await press("Previous iteration");
  say("the first iteration");
  await key({ key: "=", ctrlKey: true });
  say("zoomed again");
  act(() => (document.activeElement as HTMLElement).blur());
  await press("Next iteration");
  say("the focus was nowhere");
  await press(/^Close/);
  expect(document.activeElement).toBe(opener);
  resetModalFrameMemory(); // another session of the browser: only what it stored is left
  await openPort("page");
  say("another artifact");
  await press(/^Close/);
  const news = render(<MarkdownArtifactModal runId="" portName="What's new" size="m" testId="news" frameKey="whats-new" source={{ kind: "inline", content: "notes" }} onClose={vi.fn()} />);
  say("What's new", screen.getByTestId("news"));
  news.unmount();
  expect(bars).toEqual([
    [
      "<file-text> out 2/out.md [<chevron-left> Previous iteration] iter 2 of 2 [off <chevron-right> Next iteration] <download> [<copy> Copy raw file]",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "Read 2/out.md",
      "Add a cart · impl · iter 2 · markdown · 1.2 kB",
    ],
    [
      "<file-text> out 2/out.md [<chevron-left> Previous iteration] iter 2 of 2 [off <chevron-right> Next iteration] <download> [<copy> Copy raw file]",
      "[<minus> Zoom out] [110%] [<plus> Zoom in]",
      "[on <minimize2> Expand] [<x> Close]",
      "Read 2/out.md",
      "Add a cart · impl · iter 2 · markdown · 1.2 kB",
    ],
  ]);
  // The text follows the width of the viewer, which jsdom does not lay out.
  expect(readFileSync(join(import.meta.dirname, "components/artifacts/artifact.css"), "utf8")).not.toMatch(/max-width:\s*76ch|width:\s*900px/);
  expect(said).toEqual({
    "opened": "art d-framed d-framed--l - - - 8 grips focused",
    "zoomed": "art d-framed d-framed--l - 1.1 - 8 grips focused",
    "a button of the title bar double-clicked": "art d-framed d-framed--l - 1.1 - 8 grips focused",
    "the title bar double-clicked": "art d-framed d-framed--l d-framed--max - 1.1 - enlarged focused",
    "the first iteration": "art d-framed d-framed--l d-framed--max - 1.1 - enlarged focused",
    "zoomed again": "art d-framed d-framed--l d-framed--max - 1.2 - enlarged focused",
    "the focus was nowhere": "art d-framed d-framed--l d-framed--max - 1.2 - enlarged focused",
    "another artifact": "art d-framed d-framed--l d-framed--max - 1.2 - enlarged focused",
    "What's new": "art art--m d-framed d-framed--m - - - 8 grips focused",
  });
});

it("an inline document is shown as given: nothing is asked, nothing to copy nor to save (#698)", async () => {
  await open();
  const before = panel.asked().length;
  const onClose = vi.fn();
  const show = (over: Partial<Parameters<typeof MarkdownArtifactModal>[0]>) => <MarkdownArtifactModal runId="" portName="Notes" source={{ kind: "inline", content: "---\n\n# 2.0" }} onClose={onClose} {...over} />;
  const view = render(show({}));
  const pages = { bare: page(), loading: [] as string[], empty: [] as string[], dressed: [] as string[], component: [] as string[] };
  const again = async (over: Parameters<typeof show>[0]) => (view.rerender(show(over)), await settled(), page());
  pages.loading = await again({ source: { kind: "inline", content: null, loading: true } });
  pages.empty = await again({ source: { kind: "inline", content: null } });
  pages.dressed = await again({ header: <b>v1</b>, banner: <p>Up to date</p>, footer: <button>Update</button> });
  pages.component = await again({ component: true, runName: "Add a cart" });
  expect(pages).toEqual({
    "bare": ["<file-text> Notes", "2.0", "markdown"],
    "loading": ["<file-text> Notes", "Loading...", "markdown"],
    "empty": ["<file-text> Notes", "markdown"],
    "dressed": ["v1", "Up to date", "2.0", "[Update]"],
    "component": ["<file-text> Notes", "2.0", "markdown"],
  });
  expect(panel.asked().length).toBe(before);
  view.unmount();
  dismissTransientOverlays();
  expect(onClose).not.toHaveBeenCalled();
});

it("the viewer closes by ✕, Escape, its backdrop or a tour that needs the app, not by a selection let go outside", async () => {
  await open({ io: { outputs: [port("out", "markdown", [file("a.md")])] } });
  panel.on("GET /runs/*/artifact", text);
  const scrim = () => viewer().parentElement!;
  const ways: Record<string, () => unknown> = {
    "✕": () => press(/^Close/),
    Escape: () => key({ key: "Escape" }, document.body),
    "the backdrop": () => clickBackdrop(scrim()),
    "a tour": () => act(dismissTransientOverlays),
    "a selection let go on the backdrop": () => (fireEvent.pointerDown(body()), fireEvent.pointerUp(scrim()), fireEvent.click(scrim())),
    "a grip let go on the backdrop": () => (fireEvent.pointerDown(viewer().querySelector('[data-grip="e"]')!), fireEvent.pointerUp(scrim()), fireEvent.click(scrim())),
    "a click inside": () => clickBackdrop(body()),
    "Escape on a control": () => key({ key: "Escape" }, screen.getByTestId("artifact-copy")),
  };
  const said: Record<string, string> = {};
  for (const [way, gesture] of Object.entries(ways)) {
    if (!screen.queryByRole("dialog")) await openPort("out");
    await gesture();
    await settled();
    said[way] = screen.queryByRole("dialog") ? "open" : "closed";
  }
  act(dismissTransientOverlays);
  expect(said).toEqual({
    "\u2715": "closed",
    "Escape": "closed",
    "the backdrop": "closed",
    "a tour": "closed",
    "a selection let go on the backdrop": "open",
    "a grip let go on the backdrop": "open",
    "a click inside": "open",
    "Escape on a control": "closed",
  });
});

it("opened on a file that is gone, or that cannot be read, it says so and does not wait for ever", async () => {
  const outputs = (exists: boolean) => ({ inputs: [], live: [], outputs: [port("doc", "markdown", [file("output.md", { exists })]), port("page", "html", [file("output.html", { exists })])] });
  await open({ node: { iter: 2, status: "completed", completed_at: at("02:02:05"), iterations: [iteration(1), iteration(2)] }, io: outputs(true) });
  // The panel still lists them; the viewer asks again.
  panel.on("GET /runs/*/nodes/*/io", outputs(false));
  const said: Record<string, unknown> = {};
  for (const name of ["doc", "page"]) {
    await openPort(name);
    said[`${name}, gone`] = look(body());
    await press(/^Close/);
  }
  panel.on("GET /runs/*/nodes/*/io", outputs(true));
  panel.on("GET /runs/*/artifact", new Status(500, { error: "disk" }));
  await openPort("doc");
  said["doc, unreadable"] = look(body());
  expect(said).toEqual({
    "doc, gone": ["File does not exist yet."],
    "page, gone": ["File does not exist yet."],
    "doc, unreadable": ["Could not load content."],
  });
});

it("a file that cannot be read says so on a node of a single iteration too, whose files are not asked again", async () => {
  await open({ io: { inputs: [], live: [], outputs: [port("doc", "markdown", [file("output.md")])] } });
  const before = panel.asked(/\/io/).length;
  panel.on("GET /runs/*/artifact", new Status(500, { error: "disk" }));
  await openPort("doc");
  expect([look(body()), panel.asked(/\/io/).length - before]).toEqual([["Could not load content."], 0]);
});
