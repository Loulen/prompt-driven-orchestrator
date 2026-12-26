import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import { daemon, effect, openEditor, pane, select, startEditor, stopEditor, store, tab } from "../test/editor";
import { end, flow, node, outputs, start } from "../test/pipelineDoc";
import { clock, runOf, step } from "../test/runs";
import { at, click, control, look, press, settle, shown, type } from "../test/steps";
import { held, refuse } from "../test/workspaceDaemon";
// Loaded with this file: a held clock does not wait for a window that loads when it opens.
import "../run/components/MarkdownArtifactModal";

/** The panels of Start, of End and of a note. Start and End off a Run are with the other nodes (`nodeInspector`). */

beforeEach(startEditor);
afterEach(stopEditor);

const doc = () => flow([start({ name: "Go" }), node("a"), end({ inputs: outputs("result", "notes") })], ["start.prompt>a.in", "a.out>end.result"], { notes: [{ id: "n1", content: "Ask first.\nThen write.", view: { x: 0, y: 200 } }] });
const begun = (over: object = {}) => ({ input_path: "_input/output.md", started_at: clock("09:45"), target_node_ids: ["a"], input_images: [], input_files: [], ...over });
/** What a link or a picture points to. */
const targets = (area: string) => [...at(area).querySelectorAll("a, img")].map((el) => decodeURIComponent(el.getAttribute("href") ?? el.getAttribute("src")!));

it("shows what a Run was given: its text, its pictures and its files", async () => {
  const text = held(new Response("Fix the menu.\n\nIt flickers."));
  const input_images = ["bug.png", "after it.png", "old.png"];
  const run = runOf({ a: step("running") }, { name: "Menu", start_node: begun({ input_images, input_files: ["SPEC-7.md", "data.json", "Makefile", ".env", "long.markdown", "end."] }) as never });
  await openEditor({}, { runs: { r1: { pipeline: doc(), prompts: {}, run } }, run, before: (d) => d.on("GET /runs/r1/artifact", text.answer) });
  await select("start");
  const reading = pane();
  text.release();
  await settle();
  const seen: unknown[] = [reading, effect(), targets("start-inspector-images"), targets("start-inspector-files")];
  // A picture opens large, among the others.
  await click(control("button", "after it.png", "start-inspector-images"));
  const large = () => [look("viewer"), decodeURIComponent(at("viewer-image").getAttribute("src")!)];
  seen.push(large());
  await press("ArrowRight");
  seen.push(large()[1]);
  await press("Escape");
  seen.push(shown("viewer"));
  await click(control("button", "View as markdown"));
  await settle(300);
  seen.push(look(screen.getByRole("dialog")));
  await press("Escape");
  await settle(300);
  seen.push(screen.queryByRole("dialog"));
  expect(seen).toEqual([
    [
      "<play> Run start start runtime‹Filled in by the runtime› [<external-link> View as markdown]",
      "[open <chevron-down> Input]",
      "Loading input…",
      "[open <chevron-down> Images 3]",
      "[]‹bug.png› []‹after it.png› []‹old.png›",
      "[open <chevron-down> Files 6]",
      "MD SPEC-7.md‹SPEC-7.md› JSON data.json‹data.json› FILE Makefile‹Makefile› FILE .env‹.env› MARK long.markdown‹long.markdown› FILE end.‹end.›",
    ],
    ["in the pane", "- Loading input…", "+ Fix the menu.", "+ It flickers."],
    ["/runs/r1/artifact?path=_input/bug.png", "/runs/r1/artifact?path=_input/after it.png", "/runs/r1/artifact?path=_input/old.png"],
    [
      "/runs/r1/artifact?path=_input/SPEC-7.md",
      "/runs/r1/artifact?path=_input/data.json",
      "/runs/r1/artifact?path=_input/Makefile",
      "/runs/r1/artifact?path=_input/.env",
      "/runs/r1/artifact?path=_input/long.markdown",
      "/runs/r1/artifact?path=_input/end.",
    ],
    [
      [
        "[<x> Close] [<chevron-left> Previous visual] [<chevron-right> Next visual]",
        "[off <zoom-out> Zoom out] 100% [<zoom-in> Zoom in] [off <maximize> Fit] 2 of 3",
      ],
      "/runs/r1/artifact?path=_input/after it.png",
    ],
    "/runs/r1/artifact?path=_input/old.png",
    false,
    [
      "<file-text> _input‹_input› _input/output.md‹_input/output.md› <download> [<copy> Copy raw file]",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "Fix the menu.",
      "It flickers.",
      "Menu · markdown · 27 B‹_input/output.md›",
    ],
    null,
  ]);
});

it("says nothing of pictures or files a Run was not given, nor of a text it cannot read", async () => {
  const run = runOf({}, { start_node: { ...begun(), input_files: undefined } as never });
  const one = await openEditor({}, { runs: { r1: { pipeline: doc(), prompts: {}, run } }, run, before: (d) => d.on("GET /runs/r1/artifact", refuse("gone", 404)) });
  await select("start");
  const sections = () => pane()!.filter((l) => l.startsWith("[open"));
  expect(sections()).toEqual(["[open <chevron-down> Input]"]);
  await one.run(runOf({}, { start_node: begun({ input_images: ["bug.png"], input_files: ["data.json"] }) as never }));
  await settle(50);
  expect(sections()).toEqual(["[open <chevron-down> Input]", "[open <chevron-down> Images 1]", "[open <chevron-down> Files 1]"]);
});

it("says what End received, and why the Run ended", async () => {
  const run = (ports: object[], over = {}) => runOf({ a: step("completed") }, { end_node: { id: "end", ports } as never, ...over });
  const waiting = run([{ port_name: "result", status: "pending", reason: null }, { port_name: "notes", status: "pending", reason: null }]);
  const page = await openEditor({}, { runs: { r1: { pipeline: doc(), prompts: {}, run: waiting } }, run: waiting });
  await select("end");
  const seen: unknown[] = [pane()];
  await page.run(run([{ port_name: "result", status: "received", reason: "every check passed" }, { port_name: "notes", status: "pending", reason: null }], { status: "completed" }));
  seen.push(effect());
  await page.run(run([], { status: "completed" }));
  seen.push(effect());
  expect(seen).toEqual([
    [
      "<square> Run end end runtime‹Filled in by the runtime›",
      "[open <chevron-down> Termination reasons 2]",
      "<circle> result pending‹result›",
      "<circle> notes pending‹notes›",
    ],
    ["in the pane", "- <circle> result pending‹result›", "+ <circle-check> result <circle-check> received‹every check passed›", "+ every check passed"],
    [
      "in the pane",
      "- [open <chevron-down> Termination reasons 2]",
      "- <circle-check> result <circle-check> received‹every check passed›",
      "- every check passed",
      "- <circle> notes pending‹notes›",
      "+ [open <chevron-down> Termination reasons 0]",
      "+ status! <circle> None",
    ],
  ]);
});

it("writes a note, and only reads it on a Run that is followed", async () => {
  await openEditor({ p: doc() });
  await select("n1");
  const seen: unknown[] = [pane()];
  await type("note-content", "Ask first.");
  seen.push(effect());
  await type("note-content", "");
  seen.push(effect());
  await select("gone");
  seen.push(pane());
  await select("n1");
  seen.push(pane()!.length);
  // Someone else deletes it while its panel is open.
  await act(async () => daemon.draft("p").change((pipeline) => (pipeline.get("notes") as { delete: (at: number) => void }).delete(0)));
  await settle();
  seen.push(["deleted elsewhere", tab().pipeline.notes, pane()]);
  // Another one does not take its place.
  await act(async () => (store().addNote({ id: "n2", content: "Mine.", view: { x: 0, y: 0 } }), store().setSelection({ kind: "note", id: null, noteId: "n1" })));
  expect(pane()).toEqual([]);
  expect(seen).toEqual([
    ["<sticky-note> Note n1‹Canvas note: never runs, no port, not in the diff›", "{Note: Ask first.⏎Then write.}"],
    [
      "- note n1 @0,200 \"Ask first.\\nThen write.\"",
      `+ note n1 @0,200 "Ask first."`,
      "in the pane",
      "- {Note: Ask first.⏎Then write.}",
      "+ {Note: Ask first.}",
    ],
    [`- note n1 @0,200 "Ask first."`, `+ note n1 @0,200 ""`, "in the pane", "- {Note: Ask first.}", "+ {Note: (Note)}"],
    [],
    2,
    ["deleted elsewhere", [], []],
  ]);
});

it("locks a note and a loop on a Run that is followed", async () => {
  const run = runOf({ a: step("running") });
  await openEditor({}, { runs: { r1: { pipeline: doc(), prompts: {}, run } }, run });
  await select("n1");
  const box = () => at("note-content") as HTMLTextAreaElement;
  const seen: unknown[] = [box().matches(":disabled")];
  fireEvent.change(box(), { target: { value: "Changed." } });
  seen.push(tab().pipeline.notes![0].content);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  seen.push(box().matches(":disabled"));
  await type("note-content", "Changed.");
  seen.push(effect());
  expect(seen).toEqual([
    true,
    "Ask first.\nThen write.",
    false,
    [
      "- note n1 @0,200 \"Ask first.\\nThen write.\"",
      `+ note n1 @0,200 "Changed."`,
      "in the pane",
      "- {Note: Ask first.⏎Then write.}",
      "+ {Note: Changed.}",
    ],
  ]);
});
