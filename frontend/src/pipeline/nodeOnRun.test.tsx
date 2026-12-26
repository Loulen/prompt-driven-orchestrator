import { act } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import type { NodeState } from "../shared/generated/NodeState";
import { daemon, openEditor, pane, select, startEditor, stopEditor, store } from "../test/editor";
import { flow, node } from "../test/pipelineDoc";
import { runOf, step as ran } from "../test/runs";
import { at, click, control, look, settle, shown, write } from "../test/steps";
import { held } from "../test/workspaceDaemon";

/** A node of a Run in the pane on the right: its « Run » and « Config » tabs, read only until the Run is edited for itself. */

/** The panel of a node that ran has its own scenarios. */
const NodePanel = vi.hoisted(() => ({ default: ({ node }: { node: { node_id: string } }) => `the panel of ${node.node_id}` }));
vi.mock("../run/components/NodeDetailPanel", () => NodePanel);

const seen: unknown[] = [];
beforeEach(() => (startEditor(), void (seen.length = 0)));
afterEach(stopEditor);

const skill = (id: string) => ({ id, name: id });
const profile = (id: string, name: string) => ({ id, name, harness: "claude", created_at: "", updated_at: "" });
const doc = () => flow([
  node("a", { name: "Reviewer", interactive: true, orchestrator: true, on_demand: true, skills: [skill("tdd")] }),
  node("sh", { type: "script", name: undefined, outputs: [] }),
  node("bare"),
  node("plain", { interactive: true }),
]);
type Before = NonNullable<NonNullable<Parameters<typeof openEditor>[1]>["before"]>;
const open = (nodes: Record<string, Partial<NodeState>>, over: object = {}, before?: Before) => {
  const run = runOf(Object.fromEntries(Object.entries(nodes).map(([id, state]) => [id, ran("running", state)])), over);
  return openEditor({}, {
    runs: { r1: { pipeline: doc(), prompts: { a: "Review it.", sh: "echo hi" }, run: {} } }, run,
    before: (d) => {
      d.on("GET /settings/agent-profiles", { profiles: [profile("cheap", "Cheap")] });
      d.on("GET /settings/skills", { skills: ["tdd", "house"].map((id) => ({ ...skill(id), description: "", folder_id: null, files: [] })), folders: [], root_path: "/skills" });
      before?.(d);
    },
  });
};

it("shows what ran on one tab, and what it runs with on the other", async () => {
  await open({ a: {
    harness: "claude",
    agent: { tier: "actor", profile_id: "cheap", model: "haiku", effort: "high" },
    skills: [{ ...skill("pdo-interactive"), tiers: ["instance"] }, { ...skill("tdd"), tiers: ["node"] }],
    declared_env: [
      { name: "GREETING", value: "hello", layer: "node", secret: false },
      { name: "TARGET", value: "/runs/r1/target", layer: "project", secret: false },
      { name: "TOKEN", value: null, layer: "project", secret: true },
    ],
  } as never, plain: { declared_env: [] } as never }, { skills: [skill("house")] });
  await select("a");
  seen.push(pane());
  await click("inspector-tab-config");
  seen.push(pane(), [shown("node-name-input"), shown("node-prompt-input"), at("inspector-pane-run").hidden]);
  await click("inspector-tab-run");
  seen.push(pane()!.at(-1));
  await select("sh");
  await click("inspector-tab-config");
  seen.push(["a script that did not run", pane()]);
  await select("bare");
  seen.push(["an agent that did not run", pane()]);
  await select("plain");
  seen.push(["given no variable, talked with", pane()!.filter((line) => /nvironment|variable|at spawn/.test(line))]);
  expect(seen).toEqual([
    ["(Inspector) [on <play> Run]‹Run› [<lock> Config]‹Config›", "[<panel-right-close> Collapse the node panel]", "the panel of a"],
    [
      "(Inspector) [<play> Run]‹Run› [on <lock> Config]‹Config›",
      "[<panel-right-close> Collapse the node panel]",
      "<bot: Agent> Reviewer‹Reviewer› a <lock> read only‹Following this run: change it with Edit for this run, in the canvas toolbar.›",
      "On demand‹The runtime never launches it; the ▶ on its card does›",
      "[open <chevron-down> Agent]",
      "Profile‹The profile the session was launched on, and the tier that supplied it›",
      "Cheap Actor‹Node > Run > Project > [Actor] > Instance > Default⏎The first tier that names a profile supplies harness, model and effort.›",
      "Resolved‹Harness · model · effort, frozen at spawn›",
      "claude · haiku · high",
      "[open <chevron-down> Environment 3]",
      "(Environment at spawn)",
      "Name At spawn Layer",
      "GREETING‹GREETING› hello‹hello› node",
      "TARGET‹TARGET› /runs/r1/target‹/runs/r1/target› project",
      "TOKEN‹TOKEN› ••••••••‹Secret: never read back› project · secret",
      "<info> Values at this node's launch, tokens resolved ({run_dir}/target). Declared in the pipeline's env key for the node layer; a later change applies to sessions launched after it.",
      "[open <chevron-down> Skills 1]",
      "Skills‹Skills›",
      "[<sparkles> Skills 2 active skills <chevron-down>]",
      "tdd",
      "At spawn‹At spawn›",
      "pdo-interactive, tdd",
      "[open <chevron-down> Prompt]",
      "Review it.",
      "<lock> /pdo-interactive",
      "/pdo-orchestrate‹Added at spawn›",
    ],
    [false, false, true],
    "the panel of a",
    [
      "a script that did not run",
      [
        "(Inspector) [<play> Run]‹Run› [on <lock> Config]‹Config›",
        "[<panel-right-close> Collapse the node panel]",
        "<square-terminal: Script> sh‹sh› sh <lock> read only‹Following this run: change it with Edit for this run, in the canvas toolbar.›",
        "[open <chevron-down> Script (bash)]",
        "echo hi",
      ],
    ],
    [
      "an agent that did not run",
      [
        "(Inspector) [<play> Run]‹Run› [on <lock> Config]‹Config›",
        "[<panel-right-close> Collapse the node panel]",
        "<bot: Agent> BARE‹BARE› bare <lock> read only‹Following this run: change it with Edit for this run, in the canvas toolbar.›",
        "[open <chevron-down> Skills 0]",
        "Skills‹Skills›",
        "[<sparkles> Skills 1 active skill <chevron-down>]",
        "No skill of its own",
        "[open <chevron-down> Prompt]",
        "No prompt",
      ],
    ],
    ["given no variable, talked with", ["[open <chevron-down> Environment 0]", "No declared variable", "<lock> /pdo-interactive‹Added at spawn›"]],
  ]);

});

it("names the profile a node ran on, and the tier that gave it", async () => {
  const page = await open({ bare: {} });
  await select("bare");
  await click("inspector-tab-config");
  for (const state of [
    { harness: "opencode" },
    { harness: "opencode", agent: { tier: "run", custom: true } },
    { harness: "opencode", agent: { tier: "project" } },
    { agent: { tier: "node", profile_id: "gone", model: "opus" } },
    { agent: { tier: "default", profile_id: "cheap" } },
    {},
  ]) {
    await page.run(runOf({ bare: ran("running", state as never) }));
    seen.push([look("node-config-agent-profile", { roles: true }), look("node-config-agent-resolved")]);
  }
  expect(seen).toEqual([
    [["—"], ["opencode"]],
    [
      ["Custom Run‹Node > [Run] > Project > Actor > Instance > Default⏎The first tier that names a profile supplies harness, model and effort.›"],
      ["opencode"],
    ],
    [
      ["— Project‹Node > Run > [Project] > Actor > Instance > Default⏎The first tier that names a profile supplies harness, model and effort.›"],
      ["opencode"],
    ],
    [
      [
        "gone‹deleted since› Node‹[Node] > Run > Project > Actor > Instance > Default⏎The first tier that names a profile supplies harness, model and effort.›",
      ],
      ["claude · opus"],
    ],
    [
      ["Cheap Default‹Node > Run > Project > Actor > Instance > [Default]⏎The first tier that names a profile supplies harness, model and effort.›"],
      ["claude"],
    ],
    [null, null],
  ]);
});

it("changes the node once the Run is edited for itself, and never once it is archived", async () => {
  const page = await open({ a: {} });
  await select("a");
  await click("inspector-tab-config");
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  await select("a");
  seen.push([look("inspector-tab-edit"), shown("node-config-view"), shown("node-prompt-input")]);
  await act(async () => void store().finishRunEditing?.("__run__r1"));
  await page.run(runOf({ a: ran("completed") }, { status: "archived" }));
  await settle(100);
  await select("a");
  seen.push(look("node-config-hint", { sr: true }), shown("node-prompt-input"));
  expect(seen).toEqual([
    [["[on <sliders-horizontal> Edit]‹Edit›"], false, true],
    ["<lock> read only · This run is archived and read-only.‹This run is archived and read-only.›"],
    false,
  ]);
});

it("keeps what a node started with, while the Run is edited for itself", async () => {
  const own = { interactive: true, isolated_worktree: true, provisioning: { copy: ["now"], hardlink: [], symlink: [] }, interface_template: { file: "page.html", sha256: "b".repeat(64), size: 2048, prompt: "Start from it." } };
  const p = flow([node("a", { ...own, name: "Reviewer", skills: [skill("tdd")] } as never), node("alone", own as never), node("later", own as never), node("blank", { interactive: true }), node("own", { agent_choice: { mode: "custom", harness: "claude", model: "opus", effort: "high" } } as never), node("led", { agent_choice: { mode: "profile", profile_id: "cheap" } } as never)], ["a.out>later.in"]);
  const recipe = { provisioning: { copy: ["then"], hardlink: [], symlink: [] }, provisioning_frozen_at: "2026-12-23T09:50:00Z" };
  const page = await openEditor({}, { runs: { r1: { pipeline: p, prompts: { a: "Review it." }, run: {} } }, run: runOf({
    a: ran("running", { isolated_worktree: false, skills: [{ ...skill("house"), tiers: ["node"] }], missing_skills: [{ id: "s9", name: "Drawing" }, { id: "s10" }], ...recipe } as never),
    alone: ran("completed", { isolated_worktree: true, ...recipe } as never),
  }), before: (d) => d.on("GET /settings/agent-profiles", { profiles: [profile("cheap", "Cheap")] }) });
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  for (const id of ["a", "alone", "later"]) {
    await select(id);
    await click("inspector-tab-edit");
    if (id !== "a") {
      await click(control("button", /^Provisioning/));
      const field = control("textbox", "Copy patterns") as HTMLTextAreaElement;
      expect([id, field.readOnly || field.disabled]).toEqual([id, id === "alone"]);
    }
    await settle(300);
    // From its name to its prompt: what it is, where it works, what is put there, its page.
    // When it was frozen is written as the daemon sent it, not as the panel of the Run writes it, and
    // the page of a node that did not start says it is frozen at spawn too: both are left out.
    const lines = pane()!.map((l) => l.replace(/frozen at \d\S+/g, "frozen at <when>")).filter((l) => id !== "later" || !l.includes("Interface template"));
    seen.push([id, lines.slice(lines.findIndex((l) => l.startsWith("Worktree")), lines.findIndex((l) => l.includes("Model‹") || l.includes("Harness‹")))]);
  }
  await select("a");
  await click("inspector-tab-edit");
  expect(pane()!.filter((l) => /missing/.test(l))).toEqual(["house · missing: Drawing, s10‹Frozen at spawn: house›"]);
  // What goes with its page is shown, not written.
  await click(control("button", "Show template usage prompt"));
  expect((control("textbox", "Template usage prompt") as HTMLTextAreaElement).readOnly).toBe(true);
  // Nothing is attached to a node of a Run.
  await select("blank");
  await click("inspector-tab-edit");
  expect(pane()!.filter((l) => /Template/.test(l))).toEqual(["[on Interactive]‹Interactive› [off <upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›"]);
  // The same model typed again is no change: Undo has nothing to take back.
  await select("own");
  await click("inspector-tab-edit");
  await write(control("textbox", "Model"), "opus ");
  expect(at("toolbar-undo")).toBeDisabled();
  // Archived with an edit not saved, until its own drawing is read again: an agent is named there, and nothing changes it.
  await act(async () => store().updateNode("blank", { name: "Later" }));
  daemon.on("GET /runs/r1/pipeline", held(null).answer);
  await page.run(runOf({}, { status: "archived" }));
  const agent = [];
  for (const id of ["own", "led"]) {
    await select(id);
    await click("inspector-tab-edit");
    const lines = pane()!;
    agent.push(lines.slice(lines.findIndex((l) => l.startsWith("(Agent)")), lines.findIndex((l) => l.startsWith("Skills"))));
  }
  expect(agent).toEqual([
    ["(Agent) [off Inherit] [off Profile] [off on Custom]", "claude · opus · high‹Resolved agent · claude · opus · high›"],
    ["(Agent) [off Inherit] [off on Profile] [off Custom]", "[off Cheap <chevron-down> =Profile]‹Cheap›", "claude · — · —‹Resolved agent · claude · — · —›"],
  ]);
  expect(seen).toEqual([
    [
      "a",
      [
        "Worktree (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
        "(Worktree) [off Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [off on Shared]‹Run worktree: shared with the whole Run›",
        "Path‹The node's working directory›",
        ".pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
        "On demand (Already launched in this run) <lock>‹Already launched in this run›‹Never launched by the runtime: it waits for your ▶ in the Run›",
        "[off On demand]‹On demand›",
        "Interactive‹A human talks to this node · adds the pdo-interactive skill›",
        "[on Interactive]‹Interactive› <panels-top-left> page.html 2 KB‹Interface template: page.html, 2 KB› (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›",
        "[<panels-top-left> Template usage prompt Start from it. <chevron-right> =Show template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
        "<triangle-alert> pdo-interactive skill was removed [Re-add it]",
        "Orchestrator (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›‹Any node can create child runs (pdo run create). This toggle adds the pdo-orchestrate skill and shows the Orchestration tab from the start. Frozen once the node starts.›",
        "[off Orchestrator]‹Orchestrator›",
        "[open <chevron-down> Agent]",
      ],
    ],
    [
      "alone",
      [
        "Worktree (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
        "(Worktree) [off on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [off Shared]‹Run worktree: shared with the whole Run›",
        "Path‹The node's working directory›",
        ".pdo/runs/<run>/nodes/alone/iter-<n>‹.pdo/runs/<run>/nodes/alone/iter-<n>›",
        "[open Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
        "[<chevron-down>] 0 inherited · 1 at this level 🔒 frozen at <when> · reused on restart‹🔒 frozen at <when> · reused on restart›",
        "Resolve against‹Resolve against›",
        "{/absolute/path/to/repository: (/absolute/path/to/repository)}",
        "Instance · 0 Project · 0 Run · 0 Node · 1 [<info> About provisioning levels]",
        "copy[<info> About copy]",
        "No inherited rules",
        "{Copy patterns: then}",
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
        "On demand (Already launched in this run) <lock>‹Already launched in this run›‹Never launched by the runtime: it waits for your ▶ in the Run›",
        "[off On demand]‹On demand›",
        "Interactive‹A human talks to this node · adds the pdo-interactive skill›",
        "[on Interactive]‹Interactive› <panels-top-left> page.html 2 KB‹Interface template: page.html, 2 KB› (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›",
        "[<panels-top-left> Template usage prompt Start from it. <chevron-right> =Show template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
        "<triangle-alert> pdo-interactive skill was removed [Re-add it]",
        "Orchestrator (Frozen at spawn: an edit applies to the node's next execution) <lock>‹Frozen at spawn: an edit applies to the node's next execution›‹Any node can create child runs (pdo run create). This toggle adds the pdo-orchestrate skill and shows the Orchestration tab from the start. Frozen once the node starts.›",
        "[off Orchestrator]‹Orchestrator›",
        "[open <chevron-down> Agent]",
      ],
    ],
    [
      "later",
      [
        "Worktree‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
        "(Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
        "Path‹The node's working directory›",
        ".pdo/runs/<run>/nodes/later/iter-<n>‹.pdo/runs/<run>/nodes/later/iter-<n>›",
        "[open Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
        "[<chevron-down>] 0 inherited · 1 at this level",
        "Resolve against‹Resolve against›",
        "{/absolute/path/to/repository: (/absolute/path/to/repository)}",
        "Instance · 0 Project · 0 Run · 0 Node · 1 [<info> About provisioning levels]",
        "copy[<info> About copy]",
        "No inherited rules",
        "{Copy patterns: now}",
        "·",
        "hardlink[<info> About hardlink]",
        "No inherited rules",
        "{Hardlink patterns: (one pattern per line",
        "!path excludes)}",
        "symlink[<info> About symlink]",
        "No inherited rules",
        "{Symlink patterns: (one pattern per line",
        "!path excludes)}",
        "Resolved plan · live",
        "0 paths added · 0 Git paths skipped",
        "On demand‹Never launched by the runtime: it waits for your ▶ in the Run›",
        "[ On demand]‹On demand›",
        "Interactive‹A human talks to this node · adds the pdo-interactive skill›",
        "[<panels-top-left> Template usage prompt Start from it. <chevron-right> =Show template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
        "<triangle-alert> pdo-interactive skill was removed [Re-add it]",
        "Orchestrator‹Any node can create child runs (pdo run create). This toggle adds the pdo-orchestrate skill and shows the Orchestration tab from the start. Frozen once the node starts.›",
        "[ Orchestrator]‹Orchestrator›",
        "[open <chevron-down> Agent]",
      ],
    ],
  ]);
});

it("hands the extensions the skills of the node: as edited, then as they were when it started", async () => {
  const Skills = ({ context, entity }: { context: { skills: object[]; readOnly: boolean }; entity: object }) => <p>{`${JSON.stringify(entity)} ${JSON.stringify(context.skills)} ${context.readOnly ? "read only" : "editable"}`}</p>;
  setBundleLoader(async () => ({ Skills }));
  const serve: Before = (d) => d.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "node/config", id: "s", label: "Skills seen", type: "section", component: "Skills" }] } }]);
  const said = () => pane()!.filter((l) => /Skills seen|read only$|editable$/.test(l));
  await openEditor({ p: flow([node("bare")]) }, { before: serve });
  await select("bare");
  await settle(100);
  seen.push(said());
  await act(async () => store().updateNode("bare", { skills: [skill("tdd")] }));
  seen.push(said());
  await act(async () => store().updateNode("bare", { skills: undefined }));
  seen.push(said());
  await stopEditor();
  startEditor();
  setBundleLoader(async () => ({ Skills }));
  const page = await open({}, {}, serve);
  await select("a");
  await settle(100);
  await click("inspector-tab-config");
  seen.push(["not started", ...said()]);
  await page.run(runOf({ a: ran("running", { skills: [{ ...skill("pdo-interactive"), tiers: ["instance"] }, { ...skill("other"), tiers: ["run", "node"] }] } as never) }));
  seen.push(["started", ...said()]);
  await click("toolbar-edit");
  await click("toolbar-edit-for-run");
  await settle(300);
  await select("bare");
  await click("inspector-tab-edit");
  seen.push(["another, the Run edited for itself", ...said()]);
  expect(seen).toEqual([
    ["[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›", `{"kind":"node","id":"bare","attributes":{},"name":"BARE"} [] editable`],
    [
      "[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›",
      `{"kind":"node","id":"bare","attributes":{},"name":"BARE"} [{"id":"tdd","name":"tdd"}] editable`,
    ],
    ["[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›", `{"kind":"node","id":"bare","attributes":{},"name":"BARE"} [] editable`],
    [
      "not started",
      "[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›",
      `{"kind":"node","id":"a","attributes":{},"name":"Reviewer"} [{"id":"tdd","name":"tdd"}] read only`,
    ],
    [
      "started",
      "[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›",
      `{"kind":"node","id":"a","attributes":{},"name":"Reviewer"} [{"id":"other","name":"other"}] read only`,
    ],
    [
      "another, the Run edited for itself",
      "[open <chevron-down> Skills seen] <puzzle>Demo‹Extension Demo›",
      `{"kind":"node","id":"bare","attributes":{},"name":"BARE"} [] read only`,
    ],
  ]);

});
