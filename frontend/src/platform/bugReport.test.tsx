/** « Report a bug »: what is joined, what is previewed, where it goes. */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { type FakeDaemon, fakeDaemon, later, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import { choose, give, look, press, type, why } from "../test/steps";
import { table } from "../test/table";
import BugReportHost from "./components/bugReport/BugReportHost";
import { GITHUB_DESTINATION, parseReport, reportFields, reportMarkdown, SECTIONS, type BugReportFields } from "./model/bugReport";
import type { PipelineFacts, RunFacts } from "./model/bugReportDetails";
import { BUG_REPORT_TEMPLATE, githubIssueUrl, MAX_URL_LENGTH, TEMPLATE_FIELDS } from "./model/bugReportGithub";
import { openBugReport, useBugReport } from "./store/bugReport";

const RUN = {
  run_id: "r1", name: "nightly", pipeline_name: "ship", status: "failed", started_at: "2026-11-20T10:00:00Z", left_queue_at: null, never_had_a_runner: false, completed_at: "2026-11-20T10:30:00Z", failure_reason: "node build failed", awaiting_reason: null,
  nodes: { build: { node_id: "build", status: "failed", iter: 1, started_at: "2026-11-20T10:00:00Z", completed_at: "2026-11-20T10:04:00Z", failure_reason: "exit | code 2\nsee the log", iterations: [], frontmatter_retries: 0 } },
  node_defs: [{ id: "start", name: "Start", node_type: "start" }, { id: "build", name: "Build", node_type: "agent" }, { id: "check", name: null, node_type: "agent" }, { id: "end", name: "End", node_type: "end" }],
};
const PIPELINE = {
  id: "ship", scope: "instance", path: "", yaml: "", diagnostics: [], prompts: { build: " SECRET PROMPT ", check: "  " },
  pipeline: { name: "ship", variables: {}, nodes: [{ id: "build", name: "Build", type: "agent", inputs: [], outputs: [], interactive: false }, { id: "check", name: null, type: "agent" }], edges: [{ source: { node: "build", port: "out" }, target: { node: "check", port: "in" } }] },
};
const OFFERED = [
  { id: "test/inbox", label: "Test inbox", accepts_prompts: true, icon: null, extension: "test", extension_name: "Test extension" },
  { id: "test/board", label: "Test board", accepts_prompts: false, icon: null, extension: "test", extension_name: "Test extension" },
];

let daemon: FakeDaemon;
let opened: string[];
beforeEach(() => {
  daemon = fakeDaemon({
    "GET /runs": [{ run_id: "r1", pipeline_name: "ship", status: "failed" }, { run_id: "r2", pipeline_name: "other", status: "completed" }],
    "GET /runs/r1": RUN,
    "GET /runs/r2": { ...RUN, run_id: "r2", name: null, status: "running", completed_at: null, failure_reason: null, nodes: {} },
    "GET /pipelines": [{ id: "ship", name: "ship" }, { id: "p-2", name: "other" }],
    "GET /pipelines/ship": PIPELINE,
    "GET /pipelines/p-2": { ...PIPELINE, id: "p-2", pipeline: { name: "other", variables: {}, nodes: [], edges: [] }, prompts: {} },
    "GET /sessions": { live: 0, cap: 0, version: "2.81.0" },
    "GET /update": new Status(500),
    "GET /settings": { host_os: "Linux 6.8.0 (x86_64)", harness_descriptors: { harnesses: [{ name: "claude", installed: true, version: "2.1.322" }, { name: "codex", installed: true }, { name: "opencode", installed: false }] } },
    "GET /bug-report/destinations": { destinations: [], last: null },
    "PUT /bug-report/last": {},
  });
  vi.setSystemTime(new Date("2026-11-20T12:00:00Z"));
  opened = [];
  vi.spyOn(window, "open").mockImplementation((url) => (opened.push(String(url)), null));
  useBugReport.setState({ opened: null, selection: { runId: "r1", pipeline: "ship" } });
});
afterEach(() => {
  cleanup();
  resetToasts();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

async function open(prefill?: Parameters<typeof openBugReport>[0]) {
  cleanup();
  render(<BugReportHost />);
  openBugReport(prefill);
  await settle(100);
}
const click = async (el: Element) => {
  fireEvent.click(el);
  await settle();
};
const box = (name: string) => screen.getByRole<HTMLInputElement>("checkbox", { name });
const tab = (name: string) => click(screen.getByRole("tab", { name: new RegExp(name) }));
const send = () => screen.getByTestId("bug-report-send");
const describeIt = (text: string) => type("bug-report-description", text);
const preview = () => screen.getByTestId<HTMLTextAreaElement>("bug-report-preview").value;
const shown = () => (look("bug-report") ?? []).filter((line) => !/Zoom|Expand/.test(line));
const refusal = () => [send().getAttribute("aria-disabled"), screen.queryByTestId("bug-report-run-error")?.textContent ?? null, screen.queryByTestId("bug-report-pipeline-error")?.textContent ?? null];
const toasts = () => useToasts.getState().toasts.map((t) => `${t.kind}: ${String(t.message)}${t.action ? ` [${t.action.label}]` : ""}`);
/** The page the browser opened, its fields read back. */
const issue = () => Object.fromEntries(new URL(opened.at(-1)!).searchParams);
const picture = (size = 4, kind = "image/png") => Object.defineProperty(new File(["pixl"], "shot.png", { type: kind }), "size", { value: size });

it("opens on the Run and the pipeline one stands on, both joined, and previews what will be sent", async () => {
  await open();
  expect([document.activeElement === screen.getByTestId("bug-report-description"), shown()]).toEqual([
    true,
    [
      "<bug>",
      "Report a bug‹Report a bug›",
      "[on Report] [Preview]",
      "{Description: (Describe the bug encountered, add a screenshot if possible)}",
      "<image> Paste a screenshot (Ctrl+V) or [choose a file]",
      "{on }Include run details‹Include run details›",
      "[<play> r1 · ship <chevron-down>]‹r1 · ship›",
      "{on }Include pipeline details‹Include pipeline details›",
      "[<workflow> ship <chevron-down>]‹ship›",
      "{off }Include prompts‹Include prompts›",
      "Not sent to a public tracker",
      "Send to[<icon> PDO issues (GitHub) <chevron-down>]‹PDO issues (GitHub)›",
      "[Cancel] [off <external-link>Open GitHub issue]",
    ],
  ]);
  await describeIt("The canvas is blank\nafter a reload");
  await tab("Preview");
  expect([preview(), screen.getByTestId<HTMLButtonElement>("bug-report-reset").disabled]).toEqual([
    "### Description\nThe canvas is blank\nafter a reload\n\n### Version\nPDO 2.81.0\n\n### OS\nLinux 6.8.0 (x86_64)\n\n### Harnesses\nclaude 2.1.322 · codex\n\n### Run details\nRun r1 · nightly · failed · 30m 0s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 4m 0s | exit \\| code 2 see the log |\n| check | agent | pending |  |  |\n\n### Pipeline details\nPipeline ship · 2 nodes · 1 edge\n\n| Node | Type | Harness | Isolation |\n| --- | --- | --- | --- |\n| Build | agent | default | default |\n| check | agent | default | default |\n\nEdges:\n- Build.out -> check.in",
    true,
  ]);
  // Another Run, still going: the preview follows, up to now.
  await tab("Report");
  await choose("Run", /^r2/);
  await tab("Preview");
  expect(preview().split("\n").find((line) => line.startsWith("Run "))).toEqual("Run r2 · running · 2h 0m");
  await press("Escape", {}, screen.getByTestId("bug-report"));
  expect(screen.queryByTestId("bug-report")).toBeNull();
  cleanup();
  // A Run alone gives its pipeline; a pipeline that is gone gives none; nothing selected joins nothing.
  const starts = [];
  for (const prefill of [{ runId: "r2", pipeline: null }, { runId: null, pipeline: "gone" }, { runId: null, pipeline: null }]) {
    useBugReport.setState({ opened: null });
    await open(prefill);
    starts.push([look("bug-report-run"), look("bug-report-pipeline")]);
    cleanup();
  }
  expect(starts).toEqual([
    [["[<play> r2 · other <chevron-down>]‹r2 · other›"], ["[<workflow> other <chevron-down>]‹other›"]],
    [
      ["[bad <play> Pick a run <chevron-down>]‹Run› <circle-alert>Pick a run, or uncheck Include run details"],
      ["[bad <workflow> Pick a pipeline <chevron-down>]‹Pipeline› <circle-alert>Pick a pipeline, or uncheck Include pipeline details"],
    ],
    [
      ["[bad <play> Pick a run <chevron-down>]‹Run› <circle-alert>Pick a run, or uncheck Include run details"],
      ["[bad <workflow> Pick a pipeline <chevron-down>]‹Pipeline› <circle-alert>Pick a pipeline, or uncheck Include pipeline details"],
    ],
  ]);
});

it("nothing leaves while a ticked box has no choice, the Run cannot be read, or nothing is described", async () => {
  await open();
  const steps: [string, () => unknown, unknown][] = [
    ["nothing described", () => {}, ["true", null, null]],
    ["spaces alone", () => describeIt(" \n"), ["true", null, null]],
    ["described", () => describeIt("It broke"), [null, null, null]],
    ["without the Run", () => click(box("Include run details")), [null, null, null]],
    ["ticked again: none is chosen", () => click(box("Include run details")), ["true", "Pick a run, or uncheck Include run details", null]],
    ["another Run", () => choose("Run", /^r2/), [null, null, null]],
    ["without the pipeline", () => click(box("Include pipeline details")), [null, null, null]],
    ["ticked again", () => click(box("Include pipeline details")), ["true", null, "Pick a pipeline, or uncheck Include pipeline details"]],
    ["one that cannot be read", async () => (daemon.on("GET /pipelines/p-2", new Status(500)), await choose("Pipeline", "other")), ["true", null, "This pipeline could not be read: pick another, or uncheck Include pipeline details"]],
    ["the first one", () => choose("Pipeline", "ship"), [null, null, null]],
    ["a Run that cannot be read", async () => (daemon.on("GET /runs/r1", new Status(404)), await choose("Run", /^r1/)), ["true", "This run could not be read: pick another, or uncheck Include run details", null]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, refusal()]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  await press("Enter", { ctrlKey: true }, screen.getByTestId("bug-report-description"));
  expect([opened, screen.queryByTestId("bug-report") !== null]).toEqual([[], true]);
  // While the details are read, and when the lists cannot be.
  const slow = later(RUN);
  daemon.on("GET /runs/r1", slow.answer);
  useBugReport.setState({ opened: null });
  await open();
  await describeIt("It broke");
  const reading = [refusal(), await why(send())];
  await tab("Preview");
  const early = preview().includes("### Run details");
  slow.release();
  await settle();
  expect([early, preview().includes("### Run details")]).toEqual([false, true]);
  await tab("Report");
  expect([reading, refusal()]).toEqual([[["true", null, null], "Reading the details to join…"], [null, null, null]]);
  daemon.on("GET /runs", new Status(500));
  daemon.on("GET /pipelines", new Status(500));
  useBugReport.setState({ opened: null });
  await open();
  await describeIt("It broke");
  expect([refusal(), look("bug-report-run")]).toEqual([["true", null, "Pick a pipeline, or uncheck Include pipeline details"], ["[<play> r1 <chevron-down>]‹r1›"]]);
});

it("toward the public tracker it opens the form filled in, without the prompts, and remembers the choice", async () => {
  await open();
  await describeIt("The canvas is blank\nafter a reload");
  const prompts = [box("Include prompts").disabled, screen.getByTestId("bug-report-prompts").nextElementSibling!.textContent];
  await press("Enter", { ctrlKey: true }, screen.getByTestId("bug-report-description"));
  expect([prompts, opened.length, issue(), screen.queryByTestId("bug-report"), daemon.asked(/^PUT/), toasts()]).toEqual([
    [true, "Not sent to a public tracker"],
    1,
    {
      template: "bug_report.yml",
      title: "The canvas is blank",
      description: "The canvas is blank\nafter a reload",
      version: "PDO 2.81.0",
      os: "Linux 6.8.0 (x86_64)",
      harnesses: "claude 2.1.322 · codex",
      run: "Run r1 · nightly · failed · 30m 0s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 4m 0s | exit \\| code 2 see the log |\n| check | agent | pending |  |  |",
      pipeline: "Pipeline ship · 2 nodes · 1 edge\n\n| Node | Type | Harness | Isolation |\n| --- | --- | --- | --- |\n| Build | agent | default | default |\n| check | agent | default | default |\n\nEdges:\n- Build.out -> check.in",
    },
    null,
    ["PUT /bug-report/last {\"destination\":\"github\"}"],
    [],
  ]);
});

it("an edited preview is sent as it is, and a change of the form asks before it is lost", async () => {
  await open();
  await describeIt("Before");
  await tab("Preview");
  await type("bug-report-preview", "It breaks\n\n### Version\n9.9.9\n\n### Unknown\nkept");
  const marked = screen.getAllByRole("tab").map((el) => el.textContent);
  await tab("Report");
  await describeIt("After");
  const asked = seen(screen.getByRole("dialog", { name: "Overwrite the edited preview?" })).filter((line) => !/Zoom|Expand/.test(line));
  await click(screen.getByRole("button", { name: "Keep my edits" }));
  const kept = screen.getByTestId<HTMLTextAreaElement>("bug-report-description").value;
  await press("Enter", { metaKey: true }, screen.getByTestId("bug-report-description"));
  expect([marked, asked, kept, issue()]).toEqual([
    ["Report", "Previewedited"],
    ["Overwrite the edited preview?", "Your edits to the preview are lost", "[Keep my edits] [Overwrite]"],
    "Before",
    { template: "bug_report.yml", title: "It breaks", description: "It breaks", version: "9.9.9\n\n### Unknown\nkept" },
  ]);

  await open();
  await describeIt("Before");
  await tab("Preview");
  await type("bug-report-preview", "### Description\n\n### Version\n1");
  const empty = send().getAttribute("aria-disabled");
  await click(screen.getByTestId("bug-report-reset"));
  const reset = [preview().split("\n").slice(0, 2), send().getAttribute("aria-disabled")];
  await type("bug-report-preview", "Mine");
  await tab("Report");
  await click(box("Include pipeline details"));
  await click(screen.getByRole("button", { name: "Overwrite" }));
  await tab("Preview");
  expect([empty, reset, preview().includes("Pipeline details"), preview().split("\n")[1]]).toEqual(["true", [["### Description", "Before"], null], false, "Before"]);
});

it("a preview edited before the destinations are read keeps the one it was written for", async () => {
  const slow = later({ destinations: OFFERED, last: "test/inbox" });
  daemon.on("GET /bug-report/destinations", slow.answer);
  await open();
  expect(await choose("Send to")).toEqual(["Core", "[on <check> <icon> PDO issues (GitHub) public]"]);
  await describeIt("It broke");
  const before = seen(send());
  await tab("Preview");
  await type("bug-report-preview", "Mine");
  slow.release();
  await settle();
  expect([before, seen(send())]).toEqual([["[<external-link>Open GitHub issue]"], ["[<external-link>Open GitHub issue]"]]);
});

it("a screenshot is pasted anywhere, dropped or picked, shown, and copied for the public form", async () => {
  let n = 0;
  const freed: string[] = [];
  vi.stubGlobal("URL", class extends URL { static createObjectURL = () => `blob:${(n += 1)}`; static revokeObjectURL = (url: string) => void freed.push(url); });
  await open();
  await describeIt("Look");
  const capture = () => look("bug-report-capture");
  const src = () => screen.queryByRole("img", { name: "Screenshot" })?.getAttribute("src") ?? null;
  const paste = async (data: object) => {
    const event = Object.assign(new Event("paste", { cancelable: true, bubbles: true }), { clipboardData: data });
    const went = fireEvent(document.body, event);
    await settle();
    return went;
  };
  const steps: [string, () => unknown, unknown][] = [
    ["a text is pasted", () => paste({ files: [], items: [{ kind: "string", type: "text/plain" }] }), [true, null, null]],
    ["an image", () => paste({ files: [picture()], items: [] }), [false, ["[<x> Remove the screenshot]"], "blob:1"]],
    ["another, as a browser that lists items gives it", () => paste({ files: [], items: [{ kind: "file", type: "image/png", getAsFile: () => picture() }] }), [false, ["[<x> Remove the screenshot]"], "blob:2"]],
    ["taken away", async () => void (await click(screen.getByRole("button", { name: "Remove the screenshot" }))), [null, null, null]],
    ["a file dropped", async () => { const zone = screen.getByText(/Paste a screenshot/).parentElement!; const went = fireEvent.drop(zone, { dataTransfer: { files: [picture(4, "text/plain")] } }); await settle(); return went; }, [true, null, null]],
    ["an image dropped", async () => { const zone = screen.getByText(/Paste a screenshot/).parentElement!; const went = [fireEvent.dragOver(zone), fireEvent.drop(zone, { dataTransfer: { files: [picture()] } })].join(); await settle(); return went; }, ["false,false", ["[<x> Remove the screenshot]"], "blob:3"]],
    ["a file picked", async () => void (await give("bug-report-capture-file", picture(4, "image/jpeg"))), [null, ["[<x> Remove the screenshot]"], "blob:4"]],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    const went = await gesture();
    got.push([name, [went ?? null, capture(), src()]]);
  }
  expect(got).toEqual(steps.map(([name, , is]) => [name, is]));
  expect(freed).toEqual(["blob:1", "blob:2", "blob:3"]);

  const written: string[] = [];
  vi.stubGlobal("ClipboardItem", class { parts: Record<string, unknown>; constructor(parts: Record<string, unknown>) { this.parts = parts; } });
  vi.stubGlobal("navigator", { ...navigator, clipboard: { write: async ([item]: { parts: Record<string, Promise<Blob>> }[]) => { for (const [kind, png] of Object.entries(item.parts)) written.push(`${kind}: ${await (await png).text()}`); } } });
  // The browser turns another kind into a PNG of the same size.
  vi.stubGlobal("createImageBitmap", async () => ({ width: 30, height: 20 }));
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: () => {} } as never);
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (this: HTMLCanvasElement, done) { done(new Blob([`${this.width}x${this.height}`], { type: "image/png" })); });
  await click(send());
  await settle(100);
  const copied = toasts();
  resetToasts();
  vi.stubGlobal("navigator", { ...navigator, clipboard: { write: () => Promise.reject(new Error("denied")) } });
  await open();
  await describeIt("Look");
  await give("bug-report-capture-file", picture(4, "image/jpeg"));
  await click(send());
  await settle(100);
  const saved: string[] = [];
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) { saved.push(this.download); });
  const refusedToast = toasts();
  useToasts.getState().toasts[0].action!.run();
  expect([copied, written, refusedToast, saved]).toEqual([["success: Screenshot copied: paste it in the issue"], ["image/png: 30x20"], ["error: The screenshot could not be copied: attach it to the issue by hand [Download it]"], ["screenshot.jpg"]]);
});

it("toward an extension it goes with its prompts and its screenshot, locked while it leaves, and says where it landed", async () => {
  const icons = new Set<string>();
  vi.stubGlobal("Image", class { set src(url: string) { icons.add(url); } });
  daemon.on("GET /bug-report/destinations", { destinations: OFFERED.map((d) => ({ ...d, icon: `/ext/${d.id}.svg` })), last: "test/inbox" });
  await open();
  const offered = await choose("Send to");
  expect([...icons]).toEqual(["/ext/test/inbox.svg", "/ext/test/board.svg"]);
  const first = seen(send());
  await describeIt("It broke");
  await tab("Preview");
  const without = preview().includes("SECRET PROMPT");
  await tab("Report");
  expect([box("Include prompts").disabled, screen.getByTestId("bug-report-prompts").nextElementSibling!.textContent]).toEqual([false, "Node prompts of the run and pipeline"]);
  await click(box("Include prompts"));
  await tab("Preview");
  expect([without, preview().includes("SECRET PROMPT")]).toEqual([false, true]);
  await tab("Report");
  await choose("Send to", "Test board");
  const board = [seen(send()), box("Include prompts").checked, box("Include prompts").disabled, screen.getByTestId("bug-report-prompts").nextElementSibling!.textContent];
  await choose("Send to", /^Test inbox/);
  await tab("Preview");
  const text = preview();
  await tab("Report");
  await give("bug-report-capture-file", picture());
  const slow = later({ reference: "BUG-1", link: "#/ext/test/bug/1" });
  daemon.on("POST /bug-report", slow.answer);
  await click(send());
  await settle(50);
  expect(send()).toHaveAttribute("data-pending"); // it looks at work, not refused
  const locked = [seen(send()), screen.queryByRole("button", { name: "Close" }), (screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement).disabled];
  await press("Enter", { ctrlKey: true }, screen.getByTestId("bug-report-description"));
  slow.release();
  await settle(50);
  const sent = JSON.parse(daemon.asked(/^POST .bug-report /)[0].replace("POST /bug-report ", ""));
  expect([offered, first, board, locked]).toEqual([
    ["Core", "[<icon> PDO issues (GitHub) public]", "Test extension", "[on <check> T Test inbox last used]", "[T Test board]"],
    ["[off <send>Send to Test inbox]"],
    [["[<send>Send to Test board]"], false, true, "This destination does not accept prompts"],
    [["[off <loader-circle>Sending…]"], null, true],
  ]);
  expect([daemon.asked(/^POST .bug-report /).length, sent.text === text, { ...sent, text: "…" }, screen.queryByTestId("bug-report"), toasts()]).toEqual([
    1,
    true,
    {
      destination: "test/inbox",
      text: "…",
      fields: {
        description: "It broke",
        version: "PDO 2.81.0",
        os: "Linux 6.8.0 (x86_64)",
        harnesses: "claude 2.1.322 · codex",
        run: "Run r1 · nightly · failed · 30m 0s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 4m 0s | exit \\| code 2 see the log |\n| check | agent | pending |  |  |",
        pipeline: "Pipeline ship · 2 nodes · 1 edge\n\n| Node | Type | Harness | Isolation |\n| --- | --- | --- | --- |\n| Build | agent | default | default |\n| check | agent | default | default |\n\nEdges:\n- Build.out -> check.in",
        prompts: "#### Build\nSECRET PROMPT",
      },
      screenshot: { media_type: "image/png", data: "cGl4bA==" },
    },
    null,
    ["success: Bug report sent: BUG-1 [Open]"],
  ]);
  useToasts.getState().toasts[0].action!.run();
  expect(window.location.hash).toBe("#/ext/test/bug/1");
  window.location.hash = "";
});

it("a refusal keeps the window and what was typed, and says why", async () => {
  daemon.on("GET /bug-report/destinations", { destinations: OFFERED, last: "gone" });
  await open({ runId: null, pipeline: null });
  const start = seen(send());
  await describeIt("It broke");
  await click(box("Include run details"));
  await click(box("Include pipeline details"));
  await choose("Send to", "Test board");
  await give("bug-report-capture-file", picture(10 * 1024 * 1024 + 1));
  await click(send());
  await settle(50);
  const banner = () => screen.getAllByRole("alert").flatMap((el) => seen(el));
  const heavy = [banner(), daemon.asked(/^POST .bug-report /).length];
  await click(screen.getByRole("button", { name: "Remove the screenshot" }));
  daemon.on("POST /bug-report", new Status(502, { error: "the board is closed" }));
  await click(send());
  await settle(50);
  const closed = [banner(), seen(send()), screen.getByTestId<HTMLTextAreaElement>("bug-report-description").value];
  await choose("Send to", /issues/);
  const other = screen.queryAllByRole("alert").length;
  await choose("Send to", "Test board");
  daemon.on("POST /bug-report", { reference: "42", link: "https://board.example.net/42" });
  await click(send());
  await settle(50);
  useToasts.getState().toasts.at(-1)!.action!.run();
  expect([start, heavy, closed, other, toasts().at(-1), opened]).toEqual([
    ["[off <external-link>Open GitHub issue]"],
    [["<circle-x> The bug report was not sent The screenshot is over 10 MB: crop it, or remove it"], 0],
    [["<circle-x> The bug report was not sent the board is closed"], ["[<send>Send to Test board]"], "It broke"],
    0,
    "success: Bug report sent: 42 [Open]",
    ["https://board.example.net/42"],
  ]);
});

const facts = { version: "PDO 2.81.0", os: "Linux", harnesses: [{ name: "claude", version: "2.1" }, { name: "codex", version: null }] };
const report = (over: Partial<Parameters<typeof reportFields>[0]> = {}) => reportFields({ description: " It broke ", facts, run: null, pipeline: null, includePrompts: false, destination: GITHUB_DESTINATION, now: Date.parse("2026-11-20T12:00:00Z"), ...over });

it("what is joined of a Run and of a pipeline: states, times, reasons and shape, each in a few words", () => {
  const now = Date.parse("2026-11-20T12:00:00Z");
  const run = (over: object) => report({ now, run: { ...RUN, ...over } as unknown as RunFacts }).run;
  table<object, string | undefined>(
    {
      "failed": [{}, "Run r1 · nightly · failed · 30m 0s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 4m 0s | exit \\| code 2 see the log |\n| check | agent | pending |  |  |"],
      "live, up to now": [{ status: "running", completed_at: null, failure_reason: null, awaiting_reason: "a question", nodes: {} }, "Run r1 · nightly · running · 2h 0m\nWaiting: a question\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | pending |  |  |\n| check | agent | pending |  |  |"],
      "of one node": [{ node_defs: RUN.node_defs.slice(1, 2) }, "Run r1 · nightly · failed · 30m 0s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 4m 0s | exit \\| code 2 see the log |"],
      "timed to the nearest second": [{ started_at: "2026-11-20T10:00:00.000Z", completed_at: "2026-11-20T10:02:50.599Z", nodes: { build: { ...RUN.nodes.build, completed_at: "2026-11-20T10:00:30.673Z" } }, node_defs: RUN.node_defs.slice(1, 2) }, "Run r1 · nightly · failed · 2m 51s\nFailure: node build failed\n\n| Node | Type | Status | Duration | Failure |\n| --- | --- | --- | --- | --- |\n| Build | agent | failed | 31s | exit \\| code 2 see the log |"],
      "it waited for a Runner": [{ left_queue_at: "2026-11-20T10:20:00Z", nodes: {}, node_defs: [] }, "Run r1 · nightly · failed · 10m 0s\nFailure: node build failed"],
      "it never had one": [{ never_had_a_runner: true, nodes: {}, node_defs: [], failure_reason: "x".repeat(400) }, "Run r1 · nightly · failed\nFailure: xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx…"],
    },
    run,
  );
  const pipeline: PipelineFacts = {
    name: "ship", prompts: { a: " do it ", b: " ", gone: "orphan" },
    nodes: [
      { id: "a", name: "Build | test", type: "agent", pin_harness: "codex", isolated_worktree: true }, { id: "b", name: null, type: "agent", agent_choice: { mode: "custom", harness: "claude", model: "opus" } as never, isolated_worktree: false },
      { id: "c", name: "C", type: "agent", agent_choice: { mode: "profile", profile_id: "p1" } as never }, { id: "d", name: "D", type: "agent", agent_choice: { mode: "custom", harness: "claude" } as never }, { id: "e", name: "E", type: "agent" }, { id: "end", name: "End", type: "end" },
    ],
    edges: [
      { source: { node: "a", port: "out" }, target: { node: "b", port: "in" } }, { source: { node: "b", ports: ["x", "y"] }, target: { node: "c", port: "in" }, when: { verdict: { eq: "PASS" } } }, { source: { node: "b" }, target: { node: "end", port: "in" }, else: true },
    ] as unknown as PipelineFacts["edges"],
  };
  const accepts = { ...GITHUB_DESTINATION, id: "test/inbox", acceptsPrompts: true };
  expect(report({ pipeline }).pipeline).toEqual("Pipeline ship · 6 nodes · 3 edges\n\n| Node | Type | Harness | Isolation |\n| --- | --- | --- | --- |\n| Build \\| test | agent | codex | isolated |\n| b | agent | claude opus | shared |\n| C | agent | profile p1 | default |\n| D | agent | claude | default |\n| E | agent | default | default |\n| End | end |  |  |\n\nEdges:\n- Build | test.out -> b.in\n- b.x,y -> C.in (conditional)\n- b -> End.in (else)");
  expect([report({ pipeline: { name: "one", nodes: [], edges: [], prompts: {} } }).pipeline, report({ pipeline, includePrompts: true, destination: accepts }).prompts, "prompts" in report({ pipeline, includePrompts: true }), "prompts" in report({ pipeline, destination: accepts }), "prompts" in report({ pipeline: { ...pipeline, prompts: {} }, includePrompts: true, destination: accepts })]).toEqual(["Pipeline one · 0 nodes · 0 edges", "#### Build | test\ndo it\n\n#### gone\norphan", false, false, false]);
  expect(report({ facts: { ...facts, harnesses: facts.harnesses.slice(0, 1) } }).harnesses).toBe("claude 2.1");
  expect(report({ pipeline: { ...pipeline, nodes: pipeline.nodes.slice(0, 1), edges: pipeline.edges.slice(0, 1) } }).pipeline).toBe("Pipeline ship · 1 node · 1 edge\n\n| Node | Type | Harness | Isolation |\n| --- | --- | --- | --- |\n| Build \\| test | agent | codex | isolated |\n\nEdges:\n- Build | test.out -> b.in");
  expect([report(), report({ facts: null }), report({ facts: { version: null, os: null, harnesses: [] } }).harnesses]).toEqual([{ description: "It broke", version: "PDO 2.81.0", os: "Linux", harnesses: "claude 2.1 · codex" }, { description: "It broke", version: "unknown", os: "unknown", harnesses: "unknown" }, "unknown"]);
});

it("the text of a report reads back into its sections, whatever a person did to it", () => {
  const all = Object.fromEntries(SECTIONS.map(({ key }) => [key, `the ${key}`])) as BugReportFields;
  expect([parseReport(reportMarkdown(all)), reportMarkdown({ description: "a", os: "" })]).toEqual([all, "### Description\na\n\n### OS\n"]);
  table<string, unknown>(
    {
      "no heading": ["It broke\ntwice", { description: "It broke\ntwice" }],
      "a text before the first one": ["First\n### Description\nThen", { description: "First\n\nThen" }],
      "a heading in other letters": ["###  RUN details  \nr1", { run: "r1" }],
      "one nobody knows": ["### Run details\nr1\n### Notes\nmine", { run: "r1\n### Notes\nmine" }],
      "one twice": ["### OS\nLinux\n### OS\n\nor not", { os: "Linux\n\nor not" }],
      "an empty one": ["### Description\n\n### OS\nLinux", { os: "Linux" }],
      "nothing": ["", {}],
    },
    parseReport,
  );
});

it("the address of the public form never grows past what a browser takes: rows first, then the longest text", () => {
  const rows = (n: number) => ["Run r1", "", "| Node | Type |", "| --- | --- |", ...Array.from({ length: n }, (_, i) => `| node-${i} | agent |`), "", "after"].join("\n");
  const read = (fields: BugReportFields, max?: number) => {
    const url = githubIssueUrl(fields, max);
    return { fits: url.length <= (max ?? MAX_URL_LENGTH), ...Object.fromEntries(new URL(url).searchParams) } as Record<string, unknown>;
  };
  expect(read({ description: `\n${"word ".repeat(20)}\nmore`, prompts: "SECRET", os: "" })).toEqual({
    fits: true,
    template: "bug_report.yml",
    title: "word word word word word word word word word word word word word word word word…",
    description: "\nword word word word word word word word word word word word word word word word word word word word \nmore",
  });
  expect(read({ description: "\n  It broke  \nmore" }).title).toBe("It broke");
  const many = read({ description: "d", run: rows(400), pipeline: rows(3) });
  expect([many.fits, /\(truncated, \d+ nodes omitted\)\n\nafter$/.test(String(many.run)), many.pipeline === rows(3)]).toEqual([true, true, true]);
  const last = rows(400).replace("\n\nafter", ""); // the table ends the text
  expect(read({ description: "d", run: last }).fits).toBe(true);
  const both = read({ description: "d", run: rows(1), pipeline: rows(300) }, 900);
  expect([both.fits, both.run]).toEqual([true, "Run r1\n\n| Node | Type |\n| --- | --- |\n(truncated, 1 node omitted)\n\nafter"]);
  const long = read({ description: "é".repeat(5000), os: "Linux" });
  expect([long.fits, String(long.description).endsWith("(truncated)"), long.os]).toEqual([true, true, "Linux"]);
  expect(read({ description: "x".repeat(300), run: "y".repeat(300) }, 150)).toEqual({ fits: true, template: "bug_report.yml", title: "(truncated)", description: "(truncated)", run: "(truncated)" });
});

it("the public form has a field for each part the address fills in, none for the prompts, and is sorted for triage", () => {
  const template = readFileSync(join(import.meta.dirname, "../../../.github/ISSUE_TEMPLATE", BUG_REPORT_TEMPLATE), "utf8");
  const ids = [...template.matchAll(/^\s+id:\s*(\w+)\s*$/gm)].map((m) => m[1]);
  expect([TEMPLATE_FIELDS.filter((key) => !ids.includes(key)), ids.includes("prompts"), /^labels: (.*)$/m.exec(template)![1]]).toEqual([[], false, '["needs-triage"]']);
});
