import { act, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { daemon, effect, openEditor, pane, startEditor, stopEditor, store, tab, toasts } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { at, click, control, look, press, settle, shown, type, write } from "../test/steps";
import { held, Refusal, refuse } from "../test/workspaceDaemon";
import { useWiringStore } from "../stores/wiringStore";

/** Pipeline info, on a pipeline: its settings, its versions and its document. */

beforeEach(startEditor);
afterEach(stopEditor);

type Seed = Parameters<typeof openEditor>[0];
type Options = Parameters<typeof openEditor>[1];
/** The editor with Pipeline info open. */
async function open(seed: Seed, options?: Options) {
  const page = await openEditor(seed, options);
  await act(() => store().loadPipelines());
  await click("toolbar-info");
  effect();
  return page;
}
const seen: unknown[] = [];
beforeEach(() => void (seen.length = 0));
const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
/** What happens elsewhere than in the panel; `act` gives no promise to chain on. */
const change = async (edit: () => unknown, ms = 0) => {
  await act(async () => void edit());
  await settle(ms);
};
const doc = (over = {}) => flow([node("a"), node("b")], ["a.out>b.in"], over);

it("shows the settings of a pipeline, and writes each one", async () => {
  await open({ flow: doc() });
  seen.push(pane());
  await step("named", type("pipeline-name-input", "ship"));
  await step("no prompt asked", click("prompt-required-checkbox"));
  await step("a prompt again", click("prompt-required-checkbox"));
  await step("waits for its nodes", click("wait-for-started-nodes-checkbox"));
  await step("no longer", click("wait-for-started-nodes-checkbox"));
  await settle(1000);
  await step("named again", type("pipeline-name-input", "sail"));
  await step("undone", act(async () => store().undo()));
  expect([seen, tab().dirty]).toEqual([
    [
      [
        "(Pipeline info) [on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
        "[<x> Close pipeline info]",
        "<file-code> flow‹flow› template",
        "<history> v1‹v1›",
        "[open <chevron-down> Identity]",
        "Name‹Name›",
        "{: flow}",
        "Prompt‹Prompt required›",
        "{on }",
        "Wait started‹Wait for started nodes›",
        "{}",
        "[open <chevron-down> Variables 0] [<plus> Add variable]",
        "status! <variable> None",
        "[open <chevron-down> Canvas]",
        "Wiring grid‹Existing routes keep their points›",
        "(Wiring grid size) [on Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
        "M · 30px‹Draws on›",
        "[open <chevron-down> Graph]",
        "Nodes‹Nodes› 2",
        "Edges‹Edges› 1",
      ],
      [
        "named",
        `- name: "flow"`,
        `+ name: "ship"`,
        "in the pane",
        "- <file-code> flow‹flow› template",
        "- {: flow}",
        "+ <file-code> ship‹ship› template",
        "+ {: ship}",
      ],
      ["no prompt asked", "+ prompt_required: false", "in the pane", "- {on }", "+ {}"],
      ["a prompt again", "- prompt_required: false", "+ prompt_required: true", "in the pane", "- {}", "+ {on }"],
      ["waits for its nodes", "+ wait_for_started_nodes: true", "in the pane", "- {}", "+ {on }"],
      ["no longer", "- wait_for_started_nodes: true", "in the pane", "- {on }", "+ {}"],
      [
        "named again",
        `- name: "ship"`,
        `+ name: "sail"`,
        "in the pane",
        "- <file-code> ship‹ship› template",
        "- {: ship}",
        "+ <file-code> sail‹sail› template",
        "+ {: sail}",
      ],
      [
        "undone",
        `- name: "sail"`,
        `+ name: "ship"`,
        "in the pane",
        "- <file-code> sail‹sail› template",
        "- {: sail}",
        "+ <file-code> ship‹ship› template",
        "+ {: ship}",
      ],
    ],
    true,
  ]);
});

it("draws on a grid of its own, or on the reader's", async () => {
  await open({ flow: doc({ edges: [{ source: { node: "a", port: "out" }, target: { node: "b", port: "in" }, mode: "manual", waypoints: [{ x: 13, y: 27 }] }] }) });
  const size = (id: string) => at(`pipeline-grid-size-${id}`);
  await step("L", click(size("L")));
  await step("the reader's own does not count then", act(async () => useWiringStore.getState().setDefaultGridSize("S")));
  await step("the next one with an arrow", press("ArrowRight", {}, size("L")));
  await step("the one before", press("ArrowUp", {}, size("global")));
  await step("another key does nothing", press("a", {}, size("L")));
  await step("the reader's", click(size("global")));
  seen.push([...at("pipeline-grid-size").querySelectorAll("button")].map((b) => b.tabIndex));
  expect(seen).toEqual([
    [
      "L",
      `+ grid_size: "L"`,
      "in the pane",
      "- (Wiring grid size) [on Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "- M · 30px‹Draws on›",
      "+ (Wiring grid size) [Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
      "+ L · 40px‹Draws on›",
    ],
    [
      "the reader's own does not count then",
      "in the pane",
      "- (Wiring grid size) [Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
      "+ (Wiring grid size) [Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
    ],
    [
      "the next one with an arrow",
      `- grid_size: "L"`,
      "in the pane",
      "- (Wiring grid size) [Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
      "- L · 40px‹Draws on›",
      "+ (Wiring grid size) [on Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "+ S · 20px‹Draws on›",
    ],
    [
      "the one before",
      `+ grid_size: "L"`,
      "in the pane",
      "- (Wiring grid size) [on Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "- S · 20px‹Draws on›",
      "+ (Wiring grid size) [Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
      "+ L · 40px‹Draws on›",
    ],
    ["another key does nothing"],
    [
      "the reader's",
      `- grid_size: "L"`,
      "in the pane",
      "- (Wiring grid size) [Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [on L 40px]‹L — 40px›",
      "- L · 40px‹Draws on›",
      "+ (Wiring grid size) [on Global (S)]‹Follow the global default — S, 20px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "+ S · 20px‹Draws on›",
    ],
    [0, -1, -1, -1],
  ]);
});

it("declares variables, and never loses one to a name already taken", async () => {
  await open({ flow: doc({ variables: { first: { type: "string", default: "x" } } }) });
  const name = (row: number) => screen.getAllByTestId("pipeline-variable-name")[row];
  const kind = (row: number) => screen.getAllByTestId("pipeline-variable-type")[row];
  const value = (row: number) => screen.getAllByTestId("pipeline-variable-default")[row];
  await step("one more", click(control("button", "Add variable")));
  await step("another", click(control("button", "Add variable")));
  name(1).focus();
  await step("named", type(name(1), "budget"));
  // The row keeps its place, and the keyboard.
  seen.push(document.activeElement === name(1), Object.keys(tab().pipeline.variables));
  await step("a name taken", type(name(1), "first"));
  await step("no name", type(name(1), ""));
  await step("left", write(name(1), " "));
  await step("a whole number", type(value(1), "12.7"));
  await step("a word is no number", type(value(1), "many"));
  await step("any number", type(kind(1), "float").then(() => type(value(1), "2.5")));
  await step("yes or no", type(kind(1), "bool").then(() => type(value(1), "true")));
  await step("a list", type(kind(1), "list").then(() => type(value(1), "a, b,,c")));
  await step("a list in brackets", type(value(1), "[d, e]"));
  await step("deleted", click(control("button", "Delete variable budget")));
  expect(seen).toEqual([
    [
      "one more",
      `- variables: {"first":{"default":"x","type":"string"}}`,
      `+ variables: {"first":{"default":"x","type":"string"},"new_var":{"default":0,"type":"int"}}`,
      "in the pane",
      "- [open <chevron-down> Variables 1] [<plus> Add variable]",
      "+ [open <chevron-down> Variables 2] [<plus> Add variable]",
      "+ {Variable name: new_var}‹new_var› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable new_var]",
    ],
    [
      "another",
      `- variables: {"first":{"default":"x","type":"string"},"new_var":{"default":0,"type":"int"}}`,
      `+ variables: {"first":{"default":"x","type":"string"},"new_var":{"default":0,"type":"int"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- [open <chevron-down> Variables 2] [<plus> Add variable]",
      "+ [open <chevron-down> Variables 3] [<plus> Add variable]",
      "+ {Variable name: new_var_2}‹new_var_2› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable new_var_2]",
    ],
    [
      "named",
      `- variables: {"first":{"default":"x","type":"string"},"new_var":{"default":0,"type":"int"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":0,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: new_var}‹new_var› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable new_var]",
      "+ {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
    ],
    true,
    ["first", "budget", "new_var_2"],
    [
      "a name taken",
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
      "+ {bad Variable name: first}‹Another variable already has this name› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
    ],
    [
      "no name",
      "in the pane",
      "- {bad Variable name: first}‹Another variable already has this name› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
      "+ {bad Variable name: ()}‹A variable needs a name› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
    ],
    [
      "left",
      "in the pane",
      "- {bad Variable name: ()}‹A variable needs a name› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
    ],
    [
      "a whole number",
      `- variables: {"budget":{"default":0,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":12,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 12} [<x> Delete variable budget]",
    ],
    [
      "a word is no number",
      `- variables: {"budget":{"default":12,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":0,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 12} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
    ],
    [
      "any number",
      `- variables: {"budget":{"default":0,"type":"int"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":2.5,"type":"float"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: (int) | float | string | bool | list} {Variable default: 0} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: int | (float) | string | bool | list} {Variable default: 2.5} [<x> Delete variable budget]",
    ],
    [
      "yes or no",
      `- variables: {"budget":{"default":2.5,"type":"float"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":true,"type":"bool"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: int | (float) | string | bool | list} {Variable default: 2.5} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: int | float | string | (bool) | list} {Variable default: true} [<x> Delete variable budget]",
    ],
    [
      "a list",
      `- variables: {"budget":{"default":true,"type":"bool"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":["a","b","c"],"type":"list"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: int | float | string | (bool) | list} {Variable default: true} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: int | float | string | bool | (list)} {Variable default: [a, b, c]} [<x> Delete variable budget]",
    ],
    [
      "a list in brackets",
      `- variables: {"budget":{"default":["a","b","c"],"type":"list"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"budget":{"default":["d","e"],"type":"list"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- {Variable name: budget}‹budget› {Variable type: int | float | string | bool | (list)} {Variable default: [a, b, c]} [<x> Delete variable budget]",
      "+ {Variable name: budget}‹budget› {Variable type: int | float | string | bool | (list)} {Variable default: [d, e]} [<x> Delete variable budget]",
    ],
    [
      "deleted",
      `- variables: {"budget":{"default":["d","e"],"type":"list"},"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      `+ variables: {"first":{"default":"x","type":"string"},"new_var_2":{"default":0,"type":"int"}}`,
      "in the pane",
      "- [open <chevron-down> Variables 3] [<plus> Add variable]",
      "- {Variable name: budget}‹budget› {Variable type: int | float | string | bool | (list)} {Variable default: [d, e]} [<x> Delete variable budget]",
      "+ [open <chevron-down> Variables 2] [<plus> Add variable]",
    ],
  ]);
});

const saved = (number: number, title: string, over: object = {}) => ({ number, title, saved_at: `2026-12-${10 + number}T10:00:00Z`, pipeline: doc({ name: `flow of v${number}`, prompt_required: false, wait_for_started_nodes: true, grid_size: "L", variables: { n: { type: "int", default: 1 }, l: { type: "list", default: ["a", "b"] } } }), prompts: {}, ...over });
const versions = () => [saved(3, "external edit", { external: true, pipeline: doc({ variables: { only: { type: "string", default: "x" } } }) }), saved(2, "Add a loop", { runs: 4 }), saved(1, "v1", { runs: 1 })];

it("lists the draft and the versions, shows one read only and restores one", async () => {
  /** The daemon answers when the scenario says so. */
  let answer: () => void = () => {};
  const late = (value: unknown) => daemon.on("GET /pipelines/flow/versions", () => new Promise((done) => (answer = () => done(value))));
  // Another pipeline, first in the list: its people and its changes are not this one's.
  const elsewhere = { connection: "9", display: { name: "Theo", avatar_url: null }, can_write: true };
  await open({ flow: { pipeline: doc(), prompts: {}, versions: versions() as never }, first: { pipeline: { ...doc(), name: "a first one" }, prompts: {}, entry: { draft: { changes: 7, nodes: 1, participants: [elsewhere] } } as never } });
  late(refuse("the disk is full", 500));
  await step("being read", click("info-tab-versions"));
  await step("refused", change(() => answer(), 50));
  const author = { kind: "identified", namespace: "t", id: "theo" };
  const list = versions().map(({ number, title, saved_at, external = false, runs = 0 }: { number: number; title: string; saved_at: string; external?: boolean; runs?: number }) => ({ number, title, saved_at: number === 3 ? "2026-12-23T09:58:00Z" : saved_at, external, runs, author: number === 2 ? author : null }));
  late({ versions: list });
  await step("again", click(control("button", "Retry")));
  await step("read", change(() => answer(), 50));
  // When each was saved, on the right of its line.
  expect([...document.querySelectorAll(".pi-vrow__ago")].map((ago) => ago.textContent)).toEqual(["2m", "12 Dec", "11 Dec"]);
  // What came from outside PDO is set apart by its colour.
  seen.push([...document.querySelectorAll(".pi-vrow__title[data-ext]")].map((title) => title.textContent));
  daemon.on("GET /pipelines/flow/versions", { versions: list });
  await step("a change in the draft", change(() => store().updateNode("a", { name: "Again" }), 500));
  await step("a minute later", settle(60_000));
  await step("shown", click(control("button", "View v2")).then(() => settle(300)));
  seen.push([tab().id, screen.getByTestId("version-row-2").getAttribute("aria-current"), screen.getByTestId("version-row-3").getAttribute("aria-current")]);
  await step("its settings", click("info-tab-info"));
  expect(document.querySelector(".pi-head > .pi-head__name")!.textContent).toBe("flow of v2");
  await click("info-tab-versions");
  effect();
  await step("restored", click(control("button", "Restore v1 into the draft")).then(() => settle(500)));
  seen.push([tab().id, toasts()]);
  // The daemon gives the shared draft up: the list stays, with what the list of the pipelines says.
  await act(async () => daemon.draft("flow").tell({ type: "unavailable", message: "the file no longer reads" }));
  await step("no shared draft any more", settle(200));
  seen.push([tab().draft, shown("versions-tab")]);
  await act(() => store().openPipelineVersion("flow", 3));
  await settle(300);
  await click("info-tab-info");
  seen.push(pane()!.filter((l) => /only‹|ariables|Wiring/.test(l)));
  // The version's tab outlives the pipeline's.
  await act(async () => store().closeTab("flow"));
  await click("info-tab-versions");
  await settle(200);
  seen.push([store().openTabs.map((t) => t.id), pane()!.length]);
  expect(seen).toEqual([
    [
      "being read",
      "in the pane",
      "- (Pipeline info) [on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "- <file-code> flow‹flow› template",
      "- <history> v3 · external edit‹v3 · external edit›",
      "- [open <chevron-down> Identity]",
      "- Name‹Name›",
      "- {: flow}",
      "- Prompt‹Prompt required›",
      "- {on }",
      "- Wait started‹Wait for started nodes›",
      "- {}",
      "- [open <chevron-down> Variables 0] [<plus> Add variable]",
      "- status! <variable> None",
      "- [open <chevron-down> Canvas]",
      "- Wiring grid‹Existing routes keep their points›",
      "- (Wiring grid size) [on Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "- M · 30px‹Draws on›",
      "- [open <chevron-down> Graph]",
      "- Nodes‹Nodes› 2",
      "- Edges‹Edges› 1",
      "+ (Pipeline info) [<info>Info]‹Info› [on <history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "+ <circle-dashed> Draft same as v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
      "+ status! <loader> Loading versions",
    ],
    ["refused", "in the pane", "- status! <loader> Loading versions", "+ status! <circle-alert> Versions unavailable‹the disk is full› [Retry]"],
    ["again", "in the pane", "- status! <circle-alert> Versions unavailable‹the disk is full› [Retry]", "+ status! <loader> Loading versions"],
    [
      "read",
      "in the pane",
      "- status! <loader> Loading versions",
      "+ v3 external edit last file‹Written outside› 2m ‹Never launched› [<eye> View v3] [<rotate-ccw> Restore v3 into the draft]‹v3 · external edit · Dec 23, 09:58 AM›",
      "+ v2 Add a loop (theo (t)) T(‹theo (t)›‹theo (t)› 12 Dec <play>4‹4 runs› [<eye> View v2] [<rotate-ccw> Restore v2 into the draft]‹v2 · Add a loop · Dec 12, 10:00 AM›",
      "+ v1 v1 file‹The file the versions started from› 11 Dec <play>1‹1 run› [<eye> View v1] [<rotate-ccw> Restore v1 into the draft]‹v1 · Dec 11, 10:00 AM›",
    ],
    ["external edit"],
    [
      "a change in the draft",
      "- a agent A @0,0 out out",
      "+ a agent Again @0,0 out out",
      "in the pane",
      "- <circle-dashed> Draft same as v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
      "+ <circle-dashed> Draft 1 change since v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
    ],
    [
      "a minute later",
      "in the pane",
      "- v3 external edit last file‹Written outside› 2m ‹Never launched› [<eye> View v3] [<rotate-ccw> Restore v3 into the draft]‹v3 · external edit · Dec 23, 09:58 AM›",
      "+ v3 external edit last file‹Written outside› 3m ‹Never launched› [<eye> View v3] [<rotate-ccw> Restore v3 into the draft]‹v3 · external edit · Dec 23, 09:58 AM›",
    ],
    ["shown"],
    ["__version__flow@2", "true", null],
    [
      "its settings",
      "in the pane",
      "- (Pipeline info) [<info>Info]‹Info› [on <history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "- <circle-dashed> Draft 1 change since v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
      "- v3 external edit last file‹Written outside› 3m ‹Never launched› [<eye> View v3] [<rotate-ccw> Restore v3 into the draft]‹v3 · external edit · Dec 23, 09:58 AM›",
      "- v2 Add a loop (theo (t)) T(‹theo (t)›‹theo (t)› 12 Dec <play>4‹4 runs› [<eye> View v2] [<rotate-ccw> Restore v2 into the draft]‹v2 · Add a loop · Dec 12, 10:00 AM›",
      "- v1 v1 file‹The file the versions started from› 11 Dec <play>1‹1 run› [<eye> View v1] [<rotate-ccw> Restore v1 into the draft]‹v1 · Dec 11, 10:00 AM›",
      "+ (Pipeline info) [on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "+ <file-code> flow of v2‹flow of v2› template",
      "+ <history> v2 · Add a loop · read only‹v2 · Add a loop · read only›",
      "+ [open <chevron-down> Pipeline]",
      "+ Name‹Name› flow of v2‹flow of v2›",
      "+ Version‹Version› v2 · Add a loop‹v2 · Add a loop›",
      "+ Prompt‹Prompt› No‹Prompt required›",
      "+ Wait started‹Wait started› Yes‹Wait for started nodes›",
      "+ Wiring grid‹Wiring grid› L",
      "+ Nodes‹Nodes› 2",
      "+ Edges‹Edges› 1",
      "+ [open <chevron-down> Variables 2]",
      "+ n‹n› int = 1‹int = 1›",
      "+ l‹l› list = [a, b]‹list = [a, b]›",
    ],
    [
      "restored",
      "- variables: {}",
      "- a agent Again @0,0 out out",
      `+ variables: {"l":{"default":["a","b"],"type":"list"},"n":{"default":1,"type":"int"}}`,
      "+ prompt_required: false",
      "+ wait_for_started_nodes: true",
      `+ grid_size: "L"`,
      "+ a agent A @0,0 out out",
      "in the pane",
      "- <circle-dashed> Draft 1 change since v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
      "+ <circle-dashed> Draft 4 changes since v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
    ],
    ["flow", ["<circle-check> v1 restored into the draft‹v1 restored into the draft› [<x> Dismiss]‹Dismiss›"]],
    [
      "no shared draft any more",
      "in the pane",
      "- <circle-dashed> Draft 4 changes since v3 (Local operator) LO‹Local operator›‹New Run and Triggers launch the last version›",
      "+ <circle-dashed> Draft same as v3 ‹New Run and Triggers launch the last version›",
    ],
    [undefined, true],
    ["<history> v3 · external edit · read only‹v3 · external edit · read only›", "Wiring grid‹Wiring grid› Global (M)", "[open <chevron-down> Variables 1]", "only‹only› string = \"x\"‹string = \"x\"›"],
    [["__version__flow@2", "__version__flow@3"], 6],
  ]);
});

it("reads the history again after a Replace, which keeps the number and the title", async () => {
  await open({ flow: { pipeline: doc(), prompts: {}, versions: versions() as never } });
  await click("info-tab-versions");
  await settle(200);
  const read = () => daemon.sent(/GET .*versions$/).length;
  read();
  await change(() => store().save("flow", { title: "external edit", new_version: false, keep_old: false }), 500);
  expect(read()).toBeGreaterThan(0);
  // Somebody else's: only the time of the file moves in the list.
  daemon.pipelines.get("flow")!.entry = { modified: "2026-12-23T11:00:00Z" };
  await change(() => store().loadPipelines(), 200);
  expect(read()).toBe(1);
});

/** What the page hands to the clipboard and to the browser as files. */
function carried() {
  const taken: string[] = [];
  const texts = new Map<string, Blob>();
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (text: string) => void taken.push(`copied ${text}`) } });
  URL.createObjectURL = (blob) => (texts.set(`blob:${texts.size}`, blob as Blob), `blob:${texts.size - 1}`);
  URL.revokeObjectURL = () => {};
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    taken.push(`${this.download} ${texts.get(this.getAttribute("href")!)!.type} ${texts.get(this.getAttribute("href")!)!.size}`);
  });
  return () => taken.splice(0);
}

it("gives the document as the daemon saved it, and shows the edits before they are", async () => {
  const taken = carried();
  let document = "pdo_pipeline: 1\n# saved\n";
  await open({ flow: doc() }, { before: (d) => d.on("GET /pipelines/flow/document", () => new Response(document)) });
  await step("the document", click("info-tab-yaml"));
  await click(control("button", "Copy"));
  seen.push([taken(), look("portable-document-bar")]);
  await settle(2000);
  await click(control("button", "Download"));
  seen.push([taken(), look("portable-document-bar")]);
  await step("what is left out", click("yaml-not-included"));
  await step("an edit", change(() => store().updatePipelineMeta({ prompt_required: false })));
  await click(control("button", "Copy"));
  seen.push(["the last save goes out", taken()]);
  document = "pdo_pipeline: 1\n# saved again\n";
  await settle(2000);
  await step("saved", change(() => store().save("flow"), 500));
  expect(seen).toEqual([
    [
      "the document",
      "in the pane",
      "- (Pipeline info) [on <info>Info]‹Info› [<history>Versions]‹Versions› [<file-code>YAML]‹YAML›",
      "- <file-code> flow‹flow› template",
      "- <history> v1‹v1›",
      "- [open <chevron-down> Identity]",
      "- Name‹Name›",
      "- {: flow}",
      "- Prompt‹Prompt required›",
      "- {on }",
      "- Wait started‹Wait for started nodes›",
      "- {}",
      "- [open <chevron-down> Variables 0] [<plus> Add variable]",
      "- status! <variable> None",
      "- [open <chevron-down> Canvas]",
      "- Wiring grid‹Existing routes keep their points›",
      "- (Wiring grid size) [on Global (M)]‹Follow the global default — M, 30px› [S 20px]‹S — 20px› [M 30px]‹M — 30px› [L 40px]‹L — 40px›",
      "- M · 30px‹Draws on›",
      "- [open <chevron-down> Graph]",
      "- Nodes‹Nodes› 2",
      "- Edges‹Edges› 1",
      "+ (Pipeline info) [<info>Info]‹Info› [<history>Versions]‹Versions› [on <file-code>YAML]‹YAML›",
      "+ Portable document · v1‹The document as Save writes it, portable to another instance› [<copy> Copy] [<download> Download] [<eye-off> Not included]",
      "+ pdo_pipeline : 1",
      "+ # saved",
    ],
    [
      ["copied pdo_pipeline: 1\n# saved\n"],
      [
        "Portable document · v1‹The document as Save writes it, portable to another instance› [<check> Copied] [<download> Download] [<eye-off> Not included]",
      ],
    ],
    [
      ["flow.pdo.yaml application/yaml 24"],
      ["Portable document · v1‹The document as Save writes it, portable to another instance› [<copy> Copy] [<download> Download] [<eye-off> Not included]"],
    ],
    [
      "what is left out",
      "in the pane",
      "- Portable document · v1‹The document as Save writes it, portable to another instance› [<copy> Copy] [<download> Download] [<eye-off> Not included]",
      "+ Portable document · v1‹The document as Save writes it, portable to another instance› [<copy> Copy] [<download> Download] [on <eye-off> Not included]",
      "+ Not included: secrets, environment, runtime values, instance configuration‹Named agent profiles become Inherit; shared nodes become ordinary nodes; skills travel in the sidecar›",
    ],
    [
      "an edit",
      "+ prompt_required: false",
      "in the pane",
      "- pdo_pipeline : 1",
      "- # saved",
      "+ Unsaved edits shown · exports the last save‹Copy and Download export the last saved document until you Save›",
      "+ name : flow",
      `+ version : "1.0"`,
      "+ prompt_required : false",
      "+ nodes :",
      "+ - id : a",
      "+ name : A",
      "+ type : agent",
      "+ isolated_worktree : false",
      "+ outputs :",
      "+ - { name: out }",
      "+ view : { x: 0, y: 0 }",
      "+ - id : b",
      "+ name : B",
      "+ type : agent",
      "+ isolated_worktree : false",
      "+ outputs :",
      "+ - { name: out }",
      "+ view : { x: 0, y: 0 }",
      "+ edges :",
      "+ - source : { node: a, port: out }",
      "+ target : { node: b, port: in }",
    ],
    ["the last save goes out", ["copied pdo_pipeline: 1\n# saved\n"]],
    [
      "saved",
      "in the pane",
      "- Unsaved edits shown · exports the last save‹Copy and Download export the last saved document until you Save›",
      "- name : flow",
      `- version : "1.0"`,
      "- prompt_required : false",
      "- nodes :",
      "- - id : a",
      "- name : A",
      "- type : agent",
      "- isolated_worktree : false",
      "- outputs :",
      "- - { name: out }",
      "- view : { x: 0, y: 0 }",
      "- - id : b",
      "- name : B",
      "- type : agent",
      "- isolated_worktree : false",
      "- outputs :",
      "- - { name: out }",
      "- view : { x: 0, y: 0 }",
      "- edges :",
      "- - source : { node: a, port: out }",
      "- target : { node: b, port: in }",
      "+ pdo_pipeline : 1",
      "+ # saved again",
    ],
  ]);
});

it("exports the last save when it opens on unsaved edits, or what it shows when there is none", async () => {
  const taken = carried();
  const answer = held(new Response("# saved\n"));
  await open({ flow: doc() }, { before: (d) => d.on("GET /pipelines/flow/document", answer.answer) });
  await act(async () => store().updatePipelineMeta({ name: "ship" }));
  await click("info-tab-yaml");
  seen.push(look("portable-document-bar"));
  await act(async () => answer.release());
  await settle();
  await click(control("button", "Copy"));
  seen.push(look("portable-document-bar"), taken());
  await stopEditor();
  startEditor();
  await open({ flow: doc() }, { before: (d) => d.on("GET /pipelines/flow/document", refuse("gone", 404)) });
  await click("info-tab-yaml");
  const kept = carried();
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.reject(new Error("denied")) } });
  effect();
  await step("a clipboard that refuses", click(control("button", "Copy")));
  await click(control("button", "Download"));
  seen.push(kept());
  expect(seen).toEqual([
    [
      "Portable document · v1‹The document as Save writes it, portable to another instance› [off <copy> Copy] [off <download> Download] [<eye-off> Not included]",
    ],
    [
      "Portable document · v1‹The document as Save writes it, portable to another instance› [<check> Copied] [<download> Download] [<eye-off> Not included]",
    ],
    ["copied # saved\n"],
    ["a clipboard that refuses", "in the pane", "+ alert! <circle-x> Clipboard denied Use Download‹Use Download›"],
    ["flow.pdo.yaml application/yaml 362"],
  ]);
});

it("gives the skills of its nodes beside the document", async () => {
  const taken = carried();
  const skill = (id: string) => ({ id, name: id });
  await open({ flow: flow([node("a", { skills: [skill("tdd"), skill("grill")] }), node("b", { skills: [skill("tdd")] })]) });
  await click("info-tab-yaml");
  seen.push(pane()!.filter((l) => /[sS]kill/.test(l) && !/skills: /.test(l)));
  daemon.on("GET /pipelines/flow/document/skills", new Response("PK", { headers: { "Content-Type": "application/zip" } }));
  effect();
  await step("handed over", click("download-skills-sidecar"));
  seen.push(taken());
  daemon.on("GET /pipelines/flow/document/skills", new Response(null, { status: 204 }));
  await step("none of them in the bank", click("download-skills-sidecar"));
  daemon.on("GET /pipelines/flow/document/skills", refuse("the bank is closed", 503));
  await step("refused", click("download-skills-sidecar"));
  await act(() => store().updateNode("a", { skills: [skill("tdd")] }));
  seen.push(pane()!.filter((l) => /Skills \(/.test(l)));
  expect([seen, taken()]).toEqual([
    [
      [
        "Portable document · v1‹The document as Save writes it, portable to another instance› [<copy> Copy] [<download> Download] [<download>Skills (2)]‹The 2 skills this pipeline selects, as flow.skills/<id>/… to unpack next to the YAML› [<eye-off> Not included]",
        "2 skills by id · sidecar flow.skills/‹Skills are content: import the sidecar with the YAML so the bank recreates them›",
        "skills :",
        "skills :",
      ],
      ["handed over"],
      ["flow.skills.zip application/zip 2"],
      [
        "none of them in the bank",
        "in the pane",
        "+ alert! <circle-x> Skills No skill of this pipeline is in the bank: nothing to export.‹No skill of this pipeline is in the bank: nothing to export.›",
      ],
      [
        "refused",
        "in the pane",
        "- alert! <circle-x> Skills No skill of this pipeline is in the bank: nothing to export.‹No skill of this pipeline is in the bank: nothing to export.›",
        "+ alert! <circle-x> Skills the bank is closed‹the bank is closed›",
      ],
      ["Portable document · v1‹The document as Save writes it, portable to another instance› [off <copy> Copy] [off <download> Download] [<download>Skills (1)]‹The 1 skill this pipeline selects, as flow.skills/<id>/… to unpack next to the YAML› [<eye-off> Not included]"],
    ],
    [],
  ]);
});

it("shows the line of the document a refused save names", async () => {
  await open({ flow: flow(Array.from({ length: 12 }, (_, i) => node(`n${i}`))) });
  await click("info-panel-close");
  daemon.on("PUT /pipelines/flow", new Refusal(422, { message: "bad indentation", line: 30 }));
  await act(async () => void (await store().save("flow")));
  await settle(300);
  seen.push(look(screen.getByRole("dialog")));
  await click(control("button", /YAML/, screen.getByRole("dialog")));
  await settle(300);
  const text = at("info-yaml-content");
  seen.push([text.scrollTop, [...text.querySelectorAll<HTMLElement>("[class*=bg-st-failed]")].map((l) => `${l.dataset.line}: ${l.textContent}`), look("info-tab-yaml"), tab().saveError]);
  expect(seen).toEqual([
    ["<circle-x>", "Save failed‹Save failed›", "[100%] [<maximize2> Expand] [<x> Close]", "line 30: bad indentation", "[Close] [View YAML]"],
    [475.20000000000005, ["30:       - { name: out }\n"], ["[on <file-code>YAML]‹YAML›"], undefined],
  ]);
});

it("goes through its tabs with the arrows", async () => {
  await open({ flow: doc() });
  const strip = () => screen.getAllByRole("tab").map((t) => `${t.textContent}${t.getAttribute("aria-selected") === "true" ? "*" : ""}${t.tabIndex === 0 ? " stop" : ""}`);
  seen.push(strip());
  at("info-tab-info").focus();
  for (const key of ["ArrowRight", "ArrowRight", "ArrowRight", "ArrowLeft", "Home"]) {
    await press(key);
    seen.push([key, strip(), (document.activeElement as HTMLElement).dataset.testid]);
  }
  await click("info-panel-close");
  seen.push(shown("pipeline-info-panel"));
  await click("toolbar-info");
  seen.push(strip());
  expect(seen).toEqual([
    ["flow.yaml* stop", "Info* stop", "Versions", "YAML"],
    ["ArrowRight", ["flow.yaml* stop", "Info", "Versions* stop", "YAML"], "info-tab-versions"],
    ["ArrowRight", ["flow.yaml* stop", "Info", "Versions", "YAML* stop"], "info-tab-yaml"],
    ["ArrowRight", ["flow.yaml* stop", "Info* stop", "Versions", "YAML"], "info-tab-info"],
    ["ArrowLeft", ["flow.yaml* stop", "Info", "Versions", "YAML* stop"], "info-tab-yaml"],
    ["Home", ["flow.yaml* stop", "Info", "Versions", "YAML* stop"], "info-tab-yaml"],
    false,
    ["flow.yaml* stop", "Info* stop", "Versions", "YAML"],
  ]);
});

it("adds the sections of the extensions to the settings of a pipeline, not to a version", async () => {
  setBundleLoader(async () => ({ Cfg: ({ entity }: { entity?: { id: string; name?: string } }) => <p>{`config of ${entity?.id} ${entity?.name}`}</p> }));
  await open({ flow: { pipeline: doc(), prompts: {}, versions: versions() as never } }, {
    before: (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "pipeline/config", id: "cfg", label: "Rules", type: "section", component: "Cfg" }] } }]),
  });
  await settle(100);
  seen.push(pane()!.slice(-5));
  await act(() => store().openPipelineVersion("flow", 2));
  await settle(300);
  seen.push(pane()!.filter((l) => /config of|Rules/.test(l)));
  expect(seen).toEqual([
    ["[open <chevron-down> Graph]", "Nodes‹Nodes› 2", "Edges‹Edges› 1", "[open <chevron-down> Rules] <puzzle>Demo‹Extension Demo›", "config of flow flow"],
    [],
  ]);
});
