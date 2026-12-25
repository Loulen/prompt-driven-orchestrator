import { act, createEvent, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { hit, middle } from "../test/canvasPage";
import { changed, daemon, openEditor, picked, startEditor, stopEditor, tab, toasts } from "../test/editor";
import { expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { flow, node, outputs } from "../test/pipelineDoc";
import { at, click, look, pick, press, settle, type } from "../test/steps";
import { forbid, refuse } from "../test/workspaceDaemon";
import type { LibraryEntry } from "./model/library";

forgetModalFrames();
beforeEach(startEditor);
afterEach(stopEditor);

const saved = (name: string, over: Partial<LibraryEntry> = {}): LibraryEntry => ({ name, type: "agent", inputs: [], outputs: outputs("review"), interactive: false, prompt: "Read it.", ...over });
const shelf = [
  saved("Reviewer", { inputs: outputs("code"), outputs: [{ name: "verdict", port_type: "html", instructions: "Short." }, { name: "raw", instructions: " " }], interactive: true, model: "opus", effort: "high", prompt: `Read it\n${"very ".repeat(20)}`, isolated_worktree: true, on_demand: true, live_artifacts: [{ name: "log", port_type: "markdown", instructions: "Say all." }] as never, free_live_artifacts: true }),
  saved("Implementer", { prompt: "" }),
  saved("Linter", { type: "script", isolated_worktree: false }),
];
const filled = (d: typeof daemon) => shelf.forEach((e) => d.library.set(e.name, e));
const open = async () => (await click("toolbar-add"), await press("ArrowRight", {}, at("add-menu-library")), settle(300));
const list = () => look("library-submenu");
const field = () => screen.getByRole("textbox", { name: "Search nodes" });
const prompts = () => Object.values(tab().prompts);
/** Types where the focus is, as a keyboard does: a key that is taken writes nothing. */
async function keys(text: string) {
  for (const key of text) {
    const on = document.activeElement as HTMLInputElement;
    if (fireEvent.keyDown(on, { key }) && document.activeElement instanceof HTMLInputElement) await type(on, on.value + key);
    await settle();
  }
}

it("lists the saved nodes, and puts one on the canvas with all it says", async () => {
  await openEditor({ p: flow([node("a")]) }, { before: filled });
  await open();
  const shown = list();
  await click("library-entry-Reviewer");
  await settle(300);
  const first = [changed(), prompts(), list(), picked(), daemon.sent()];
  await open();
  await click("library-entry-Linter");
  await settle(300);
  const second = [changed(), prompts()];
  daemon.library.delete("Implementer");
  await open();
  await click("library-entry-Implementer");
  await settle(300);
  expect([shown, first, second, "gone meanwhile", changed(), toasts()]).toEqual([
    [
      "Library 3",
      "{Search nodes: (Search nodes)}",
      "[<bot: Agent> Reviewer‹Reviewer› Isolated worktree Read it very very very very very very very very very very ve [<trash2> Remove from library]‹Remove from library›]‹Add to canvas · Delete removes it from the library›",
      "[<bot: Agent> Implementer‹Implementer› Run worktree No prompt [<trash2> Remove from library]‹Remove from library›]‹Add to canvas · Delete removes it from the library›",
      "[<square-terminal: Script> Linter‹Linter› Run worktree Read it. [<trash2> Remove from library]‹Remove from library›]‹Add to canvas · Delete removes it from the library›",
    ],
    [
      [
        `+ new1 agent Reviewer @248,-7 in code out verdict {"instructions":"Short.","port_type":"html"}+raw interactive {"effort":"high","free_live_artifacts":true,"isolated_worktree":true,"live_artifacts":[{"instructions":"Say all.","name":"log","port_type":"markdown"}],"model":"opus","on_demand":true}`,
      ],
      ["Read it\nvery very very very very very very very very very very very very very very very very very very very "],
      null,
      "none",
      ["POST /library/Reviewer/instantiate"],
    ],
    [
      [`+ new2 script Linter @0,-127 out review {"free_live_artifacts":false,"isolated_worktree":false,"live_artifacts":[],"on_demand":false}`],
      ["Read it\nvery very very very very very very very very very very very very very very very very very very very ", "Read it."],
    ],
    "gone meanwhile",
    [],
    [
      "<circle-alert> Adding library node failed: no library node 'Implementer'‹Adding library node failed: no library node 'Implementer'› [<x> Dismiss]‹Dismiss›",
    ],
  ]);
});

it("finds a saved node from the keyboard alone", async () => {
  await openEditor({ p: flow([node("a")]) }, { before: filled });
  await open();
  const seen: unknown[] = [];
  const show = (what: string) => seen.push([what, (field() as HTMLInputElement).value, document.activeElement === field() ? "in the field" : document.activeElement?.getAttribute("data-testid"), list()!.slice(2).map((l) => l.match(/> (\w+)‹/)?.[1] ?? l).join(), at("library-submenu").style.minHeight && "as high as it opened"]);
  act(() => field().focus());
  await keys("ER");
  show("two letters");
  // At rest, the list moved under it: neither the row that comes nor the one that goes takes the keyboard.
  const entry = at("library-entry-Linter");
  const holds: boolean[] = [];
  const pointer = async (event: () => unknown) => (event(), await settle(100), holds.push(document.activeElement === field()));
  fireEvent.pointerMove(at("library-submenu"));
  await pointer(() => fireEvent.mouseMove(entry));
  await pointer(() => fireEvent.pointerLeave(entry));
  // It moved for good: the row under it takes over.
  await pointer(() => fireEvent(entry, Object.defineProperty(createEvent.mouseMove(entry), "movementX", { value: 4 })));
  expect(holds).toEqual([true, true, false]);
  await keys("z");
  show("the list moved under a resting pointer, then a letter");
  await press("Escape", {}, field());
  show("Escape");
  act(() => at("library-entry-Reviewer").focus());
  await keys("l");
  show("a letter from a row");
  act(() => at("library-submenu").focus());
  await keys("i");
  show("a letter from the menu itself");
  act(() => at("library-entry-Linter").focus());
  await press("ArrowUp", {}, at("library-entry-Linter"));
  show("up from the first row");
  await press("Enter", {}, field());
  await settle(300);
  expect([seen, changed(), list()]).toEqual([
    [
      ["two letters", "ER", "in the field", "Reviewer,Implementer,Linter", "as high as it opened"],
      ["the list moved under a resting pointer, then a letter", "ERz", "in the field", "<search> No match", "as high as it opened"],
      ["Escape", "", "in the field", "Reviewer,Implementer,Linter", "as high as it opened"],
      ["a letter from a row", "l", "in the field", "Implementer,Linter", "as high as it opened"],
      ["a letter from the menu itself", "li", "in the field", "Linter", "as high as it opened"],
      ["up from the first row", "li", "in the field", "Linter", "as high as it opened"],
    ],
    [`+ new1 script Linter @248,-7 out review {"free_live_artifacts":false,"isolated_worktree":false,"live_artifacts":[],"on_demand":false}`],
    null,
  ]);
});

it("removes a saved node, from its bin or with Delete", async () => {
  await openEditor({ p: flow([node("a")]) }, { before: filled });
  await open();
  await click("library-delete-Implementer");
  const one = [daemon.sent(), list()];
  act(() => at("library-entry-Linter").focus());
  await press("Delete", {}, at("library-entry-Linter"));
  await click("library-delete-Reviewer");
  expect([one, daemon.sent(), list(), changed()]).toEqual([
    [
      ["DELETE /library/Implementer"],
      [
        "Library 2",
        "{Search nodes: (Search nodes)}",
        "[<bot: Agent> Reviewer‹Reviewer› Isolated worktree Read it very very very very very very very very very very ve [<trash2> Remove from library]‹Remove from library›]‹Add to canvas · Delete removes it from the library›",
        "[<square-terminal: Script> Linter‹Linter› Run worktree Read it. [<trash2> Remove from library]‹Remove from library›]‹Add to canvas · Delete removes it from the library›",
      ],
    ],
    ["DELETE /library/Linter", "DELETE /library/Reviewer"],
    ["Library 0", "{Search nodes: (Search nodes)}", "<book-open> No saved node"],
    [],
  ]);
});

it("says why the saved nodes cannot be read", async () => {
  await openEditor({ p: flow([node("a")]) }, { before: (d) => (filled(d), d.on("GET /library", forbid("You can't see this instance's library."))) });
  await open();
  expect(list()).toEqual(["Library", "<library> You can't see this instance's library."]);
  await stopEditor();
  startEditor();
  // Read before, refused since: what was read goes.
  await openEditor({ p: flow([node("a")]) }, { before: filled });
  await open();
  daemon.on("GET /library", forbid("You can't see this instance's library."));
  await press("Delete", {}, document.querySelector(".cv-menu--library__list [role=menuitem]")!);
  await settle(300);
  if (!list()) await open();
  expect(list()).toEqual(["Library", "<library> You can't see this instance's library."]);
});

const yaml = "name: Writer\ntype: agent\n";
const parsed = (over: object = {}, warnings: string[] = []) => ({
  spec: { name: "Writer", type: "agent", inputs: [{ name: "in" }], outputs: outputs("adr"), interactive: true, model: "sonnet", effort: "low", pin_harness: "opencode", harnesses: { claude: { model: "opus" }, opencode: { model: "gpt-5", effort: "high" } }, isolated_worktree: true, on_demand: true, live_artifacts: [], free_live_artifacts: true, max_iter: null, branches: null, ...over },
  prompt: "Write.",
  warnings,
});

it("adds a node from its YAML, pasted or from a file", async () => {
  await openEditor({ p: flow([node("a")]) }, { before: (d) => d.on("POST /nodes/parse", parsed()) });
  const seen: unknown[] = [];
  const paste = async () => {
    await pick("toolbar-add", "add-menu-node-from-yaml");
    seen.push(look("add-node-yaml-modal"));
    await type("add-node-yaml-textarea", yaml);
    await click("add-node-yaml-submit");
    await settle(300);
  };
  await paste();
  seen.push(["pasted", daemon.sent(), ...changed(), ...prompts(), picked(), look("add-node-yaml-modal")]);
  await click("toolbar-undo");
  seen.push(["one Undo", ...changed()]);
  daemon.on("POST /nodes/parse", refuse("this is a whole pipeline, not a node", 400));
  await paste();
  seen.push(["refused", ...changed(), look("add-node-yaml-modal"), toasts()]);
  daemon.on("POST /nodes/parse", parsed({ isolated_worktree: null, on_demand: undefined, live_artifacts: null, free_live_artifacts: null, pin_harness: null, harnesses: null }, ["unknown node type 'bogus', defaulting to 'agent'"]));
  fireEvent.change(at("add-node-yaml-file"), { target: { files: [new File(["name: FromFile\n"], "node.yaml")] } });
  await settle(100);
  seen.push(["a file", look("add-node-yaml-modal")]);
  daemon.sent();
  await click("add-node-yaml-submit");
  await settle(300);
  seen.push(["with a warning", daemon.sent(), ...changed(), look("add-node-yaml-modal")]);
  expectRememberedAs(at("add-node-yaml-modal"), "add-node-yaml");
  expect(seen).toEqual([
    [
      "Add node from YAML‹Add node from YAML›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Paste a node definition or load a .yaml file. It is validated by the daemon, then added to the canvas with a fresh id and no edges — like a duplicate.",
      "Node YAML",
      "{name: My node",
      "type: agent",
      "isolated_worktree: false",
      "prompt: |",
      "...: (name: My node",
      "type: agent",
      "isolated_worktree: false",
      "prompt: |",
      "...)} {: ()}",
      "[Cancel] [off Add node]",
    ],
    [
      "pasted",
      ["POST /nodes/parse {\"yaml\":\"name: Writer\\ntype: agent\\n\"}"],
      `+ new1 agent Writer @248,-7 in in out adr interactive {"effort":"high","free_live_artifacts":true,"harnesses":{"claude":{"model":"opus"},"opencode":{"effort":"high","model":"gpt-5"}},"isolated_worktree":true,"live_artifacts":[],"model":"gpt-5","on_demand":true,"pin_harness":"opencode"}`,
      "Write.",
      "node new1",
      null,
    ],
    [
      "one Undo",
      `- new1 agent Writer @248,-7 in in out adr interactive {"effort":"high","free_live_artifacts":true,"harnesses":{"claude":{"model":"opus"},"opencode":{"effort":"high","model":"gpt-5"}},"isolated_worktree":true,"live_artifacts":[],"model":"gpt-5","on_demand":true,"pin_harness":"opencode"}`,
    ],
    [
      "Add node from YAML‹Add node from YAML›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Paste a node definition or load a .yaml file. It is validated by the daemon, then added to the canvas with a fresh id and no edges — like a duplicate.",
      "Node YAML",
      "{name: My node",
      "type: agent",
      "isolated_worktree: false",
      "prompt: |",
      "...: (name: My node",
      "type: agent",
      "isolated_worktree: false",
      "prompt: |",
      "...)} {: ()}",
      "[Cancel] [off Add node]",
    ],
    [
      "refused",
      [
        "Add node from YAML‹Add node from YAML›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Paste a node definition or load a .yaml file. It is validated by the daemon, then added to the canvas with a fresh id and no edges — like a duplicate.",
        "Node YAML",
        "{name: My node",
        "type: agent",
        "isolated_worktree: false",
        "prompt: |",
        "...: name: Writer⏎type: agent⏎} {: ()}",
        "this is a whole pipeline, not a node",
        "[Cancel] [Add node]",
      ],
      [],
    ],
    [
      "a file",
      [
        "Add node from YAML‹Add node from YAML›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Paste a node definition or load a .yaml file. It is validated by the daemon, then added to the canvas with a fresh id and no edges — like a duplicate.",
        "Node YAML",
        "{name: My node",
        "type: agent",
        "isolated_worktree: false",
        "prompt: |",
        "...: name: FromFile⏎} {: ()}",
        "[Cancel] [Add node]",
      ],
    ],
    [
      "with a warning",
      ["POST /nodes/parse {\"yaml\":\"name: FromFile\\n\"}"],
      `+ new2 agent Writer @248,-7 in in out adr interactive {"free_live_artifacts":false,"live_artifacts":[],"on_demand":false}`,
      [
        "Add node from YAML‹Add node from YAML›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Paste a node definition or load a .yaml file. It is validated by the daemon, then added to the canvas with a fresh id and no edges — like a duplicate.",
        "Node YAML",
        "{off name: My node",
        "type: agent",
        "isolated_worktree: false",
        "prompt: |",
        "...: name: FromFile⏎} {off : ()}",
        "Node added with 1 warning:",
        "unknown node type 'bogus', defaulting to 'agent'",
        "[Done]",
      ],
    ],
  ]);
});

it("gives a node as YAML, to copy or to keep", async () => {
  const copied = vi.fn(async () => {});
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: copied } });
  const files: string[] = [];
  URL.createObjectURL = () => "blob:1";
  URL.revokeObjectURL = () => {};
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    files.push(`${this.download} ${this.href}`);
  });
  await openEditor({ p: { pipeline: flow([node("n1", { name: "My Writer", harnesses: { claude: { model: "opus", effort: "high" } }, on_demand: true, outputs: outputs("adr") })]), prompts: { n1: "Do the thing.\nCarefully." } } });
  const export_ = async () => (await hit(middle("n1"), { button: 2 }), await click("ctx-export-node"), settle(300));
  await export_();
  const shown = look("export-node-modal");
  const text = at("export-node-yaml").textContent;
  await click("export-node-copy");
  const after = look("export-node-modal")!.at(-1);
  await settle(3000);
  const later = look("export-node-modal")!.at(-1);
  await click("export-node-download");
  expectRememberedAs(at("export-node-modal"), "export-node-yaml");
  await click("export-node-close");
  const closed = look("export-node-modal");
  await export_();
  await press("Escape");
  await settle(300);
  expect([shown, text, copied.mock.calls, after, later, files, closed, look("export-node-modal"), changed()]).toEqual([
    [
      "Export as YAML‹Export as YAML›",
      "My Writer‹My Writer›",
      "[<minus> Zoom out] [100%] [<plus> Zoom in]",
      "[<maximize2> Expand] [<x> Close]",
      "name : My Writer",
      "type : agent",
      "isolated_worktree : false",
      "on_demand : true",
      "harnesses :",
      "claude : { model: opus, effort: high }",
      "outputs :",
      "- { name: adr }",
      "prompt : |2-",
      "Do the thing.",
      "Carefully.",
      "[<copy>Copy] [<download>Download .yaml] [Close]",
    ],
    "name: My Writer\ntype: agent\nisolated_worktree: false\non_demand: true\nharnesses:\n  claude: { model: opus, effort: high }\noutputs:\n  - { name: adr }\nprompt: |2-\n  Do the thing.\n  Carefully.",
    [
      [
        "name: My Writer\ntype: agent\nisolated_worktree: false\non_demand: true\nharnesses:\n  claude: { model: opus, effort: high }\noutputs:\n  - { name: adr }\nprompt: |2-\n  Do the thing.\n  Carefully.",
      ],
    ],
    "[<check>Copied!] [<download>Download .yaml] [Close]",
    "[<copy>Copy] [<download>Download .yaml] [Close]",
    ["my-writer.yaml blob:1"],
    null,
    null,
    [],
  ]);
});
