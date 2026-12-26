import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { outputNotices, outputSlot } from "../lib/tours/firstPipelineReading";
import { forgetSessionProfileNames, rememberProfileNames } from "../settings/model/profileNames";
import { AGENT_PROFILES_CHANGED } from "../settings/store/useAgentProfiles";
import { daemon, effect, openEditor, pane, picked, select, startEditor, stopEditor, store, tab, toasts } from "../test/editor";
import { end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import { at, choose, click, control, give, look, press, settle, type, write } from "../test/steps";
import { Refusal, refuse } from "../test/workspaceDaemon";

beforeEach(startEditor);
afterEach(() => (forgetSessionProfileNames(), stopEditor()));

const harness = (name: string, over = {}) => ({ name, source: "builtin", installed: true, models: [], efforts: [], has_effort: true, version: "1.0", ...over });
const HARNESSES = [
  harness("claude", { models: ["sonnet", "opus", "tiny"], efforts: ["low", "medium", "high"], model_efforts: { tiny: ["off"] }, model_contexts: { opus: "1M" } }),
  harness("opencode", { models: ["gpt"], has_effort: false }),
  harness("copilot", { efforts: ["low", "high"] }),
  harness("absent", { installed: false }),
];
const profile = (id: string, name: string, model: string | null, effort: string | null) => ({ id, name, harness: "claude", model, effort, created_at: "", updated_at: "" });
const skill = (id: string, name: string, over = {}) => ({ id, name, description: `What ${name} does`, folder_id: null, files: [], ...over });
type Doc = Parameters<typeof openEditor>[0];
/** The editor over a daemon that knows four harnesses, two profiles and two skills. */
const open = (seed: Doc, options: Parameters<typeof openEditor>[1] = {}) => openEditor(seed, {
  ...options,
  before: (d) => {
    d.on("GET /settings", { harness_descriptors: { path: null, names: HARNESSES.map((h) => h.name), harnesses: HARNESSES, rejected: [], reason: null } });
    d.on("GET /settings/agent-profiles", { profiles: [profile("deep", "Deep", "opus", "high"), profile("fast", "Fast", "sonnet", "low"), profile("default", "Default", "sonnet", "high")] });
    d.on("GET /settings/skills", { skills: [skill("s1", "drawing"), skill("s2", "drafting"), ...["pdo-interactive", "pdo-orchestrate"].map((id) => skill(id, id))], folders: [], root_path: "/skills" });
    options.before?.(d);
  },
});
const within = (what: RegExp) => pane()!.filter((l) => what.test(l));

it("shows each kind of node whole", async () => {
  await open({ p: { pipeline: flow([start(), node("a", { interactive: true, orchestrator: true, skills: [{ id: "s", name: "S" }] }), node("sh", { name: undefined, type: "script", outputs: outputs("log") }), end()], ["start.prompt>a.in", "a.out>sh.in", "sh.log>end.result"]), prompts: { a: "Do it.", sh: "echo" } } });
  const seen = [];
  for (const id of ["a", "sh", "start", "end"]) {
    await select(id);
    seen.push(pane());
  }
  expect(seen).toEqual([
    [
      "<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
      "[open <chevron-down> Node]",
      "Id‹Id›",
      "a‹a› [<copy> Copy id]",
      "Name‹Name›",
      "{Name: A}‹A›",
      "Type‹Type›",
      "<bot> Agent‹agent›",
      "Worktree‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
      "(Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
      "Path‹The node's working directory›",
      ".pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
      "On demand‹Never launched by the runtime: it waits for your ▶ in the Run›",
      "[ On demand]‹On demand›",
      "Interactive‹A human talks to this node · adds the pdo-interactive skill›",
      "[on Interactive]‹Interactive› [<upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›",
      "<triangle-alert> pdo-interactive skill was removed [Re-add it]",
      "Orchestrator‹Any node can create child runs (pdo run create). This toggle adds the pdo-orchestrate skill and shows the Orchestration tab from the start. Frozen once the node starts.›",
      "[on Orchestrator]‹Orchestrator›",
      "<triangle-alert> pdo-orchestrate skill was removed [Re-add it]",
      "[open <chevron-down> Agent]",
      "Model‹Inherit, a profile, or a combination of its own›",
      "(Agent) [on Inherit] [Profile] [Custom]",
      "claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "Skills‹Skills›",
      "[bad <sparkles> Skills No skill (Skill S no longer exists in the bank. It is skipped; runs still start.) <triangle-alert>‹Skill S no longer exists in the bank. It is skipped; runs still start.› <chevron-down>]",
      "[Default (claude floor) <chevron-down>]",
      "claude [default model <chevron-down>]",
      "(Effort) [on Default] [low] [medium] [high]",
      "[open <chevron-down> Prompt]",
      "{Prompt: Do it.}‹/ inserts a skill; one this node does not receive joins its skills›",
      "<lock> Added at launch /pdo-interactive /pdo-orchestrate‹Added at launch (Interactive, Orchestrator)›",
      "[open <chevron-down> Outputs 1] [<plus> Add output]",
      "[open <chevron-down> Toggle output body]",
      "{Port name: out}‹out› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "[<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "[<plus>field]‹Add a frontmatter field›",
      "[open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "status! <radio> None declared",
      "‹Announced to the agent, never checked; shown in the Run while the node works›",
      "[open <chevron-down> Inputs 1]",
      "<file-text> in‹in› ← Start[<x> Delete input source Start]‹Delete this input source: removes the incoming edge›",
    ],
    [
      "<square-terminal: Script> sh‹sh› sh [<star> Save to library]‹Save to library›",
      "[open <chevron-down> Node]",
      "Id‹Id›",
      "sh‹sh› [<copy> Copy id]",
      "Name‹Name›",
      "{Name: (sh)}‹sh›",
      "Type‹Type›",
      "<square-terminal> Script‹Deterministic bash›",
      "Worktree‹Where this node works: the Run's worktree (Shared) or a worktree of its own (Isolated)›",
      "(Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
      "Path‹The node's working directory›",
      ".pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
      "On demand‹Never launched by the runtime: it waits for your ▶ in the Run›",
      "[ On demand]‹On demand›",
      "Interactive‹A human talks to this node · adds the pdo-interactive skill›",
      "[ Interactive]‹Interactive›",
      "[open <chevron-down> Script] (Script environment) <info>‹Bash, run deterministically. $PDO_INPUT_<PORT>, $PDO_OUTPUT_<PORT>, $PDO_ARTIFACTS_DIR, $PDO_VAR_<NAME>, $PDO_SOURCE_BRANCH (the branch the run started from), $PDO_SECONDARY_REPOS and $PDO_SECONDARY_BASE_BRANCHES (alias=value lines); these may be unset (no named branch, no secondary): read them as ${VAR:-} under set -u. Write output.md to $PDO_OUTPUT_<PORT> (frontmatter drives a when: edge). Exit 0 completes; non-zero or timeout fails.›",
      "{Script: echo}",
      "[open <chevron-down> Outputs 1] [<plus> Add output]",
      "[open <chevron-down> Toggle output body]",
      "{Port name: log}‹log› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "[<plus>field]‹Add a frontmatter field›",
      "[open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "status! <radio> None declared",
      "‹Announced to the agent, never checked; shown in the Run while the node works›",
      "[open <chevron-down> Inputs 1]",
      "<file-text> in‹in› ← A[<x> Delete input source A]‹Delete this input source: removes the incoming edge›",
    ],
    [
      "<play> Pipeline start start‹Every run begins here: the prompt enters the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see its input.› <lock> marker‹Structural marker: it cannot be edited, deleted or duplicated›",
      "[open <chevron-down> Outputs 1]",
      "<file-text> prompt",
    ],
    [
      "<square> Pipeline end end‹Every run ends here: the result leaves the pipeline. Structural: it cannot be edited, deleted or duplicated. Open a run to see why it ended.› <lock> marker‹Structural marker: it cannot be edited, deleted or duplicated›",
      "[open <chevron-down> Inputs 1]",
      "<file-text> result",
    ],
  ]);
});

it("names a node and says how it behaves", async () => {
  await open({ p: { pipeline: flow([node("a"), node("b")]), prompts: { a: "Do it." } } });
  await select("a");
  const seen: unknown[] = [];
  const name = () => control("textbox", "Name");
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  // Entered and left: nothing to undo, nothing to save.
  const work = () => [tab().dirty, store().history.p?.past.length ?? 0];
  const untouched = work();
  fireEvent.focus(name());
  fireEvent.blur(name());
  expect(work()).toEqual(untouched);
  await step("typed, not left", type(name(), "Draw"));
  await step("left with Escape", write(name(), "Drew", "Escape"));
  await step("left with Enter", write(name(), "Drawer", "Enter"));
  await step("left as it was", write(name(), "Drawer"));
  await step("emptied", write(name(), ""));
  // Both places are reached with Tab, the one not chosen too.
  expect(["shared", "isolated"].map((place) => at(`workspace-${place}`).tabIndex)).toEqual([0, 0]);
  await step("isolated", click("workspace-isolated"));
  await step("on demand", click("node-on-demand-toggle"));
  await step("interactive", click("node-interactive-toggle"));
  await step("orchestrator", click("node-orchestrator-toggle"));
  await step("not interactive any more", click("node-interactive-toggle"));
  await step("nor orchestrator", click("node-orchestrator-toggle"));
  await step("nor on demand", click("node-on-demand-toggle"));
  await step("shared again", click("workspace-shared"));
  await step("prompt", type("node-prompt-input", "Draw it."));
  await step("renamed by somebody else", act(async () => store().updateNode("a", { name: "Elsewhere" })));
  const copied: string[] = [];
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (t: string) => void copied.push(t) } });
  await click(control("button", "Copy id"));
  // A node with a skill of its own gets those of its toggles too.
  await act(async () => store().updateNode("b", { skills: [{ id: "s", name: "S" }] }));
  await select("b");
  await click("node-interactive-toggle");
  await click("node-orchestrator-toggle");
  const skills = () => tab().pipeline.nodes[1].skills!.map((held) => held.id);
  expect(skills()).toEqual(["s", "pdo-interactive", "pdo-orchestrate"]);
  // Taken out of the file, each one comes back alone.
  for (const id of ["pdo-interactive", "pdo-orchestrate"]) {
    await act(async () => store().updateNode("b", { skills: undefined }));
    await click(screen.getAllByRole("button", { name: "Re-add it" })[id === "pdo-interactive" ? 0 : 1]);
    expect(skills()).toEqual([id]);
  }
  await act(async () => store().updateNode("b", { skills: undefined, interactive: false, orchestrator: false }));
  await click("node-orchestrator-toggle");
  expect(skills()).toEqual(["pdo-orchestrate"]);
  await click("node-interactive-toggle");
  await act(async () => store().updateNode("b", { skills: [{ id: "s", name: "S" }, { id: "pdo-interactive", name: "pdo-interactive" }, { id: "pdo-orchestrate", name: "pdo-orchestrate" }] }));
  // A click elsewhere is enough to keep the first name typed in a field.
  await write(name(), "Second");
  expect(tab().pipeline.nodes[1].name).toBe("Second");
  // Named elsewhere while it is typed: what is typed stays.
  await type(name(), "Third");
  await act(async () => store().updateNode("b", { name: "Theirs" }));
  expect((name() as HTMLInputElement).value).toBe("Third");
  await click("node-interactive-toggle");
  await click("node-orchestrator-toggle");
  expect(skills()).toEqual(["s"]);
  await click("node-interactive-toggle");
  await click("node-interactive-toggle");
  expect(skills()).toEqual(["s"]);
  expect([seen, copied]).toEqual([
    [
      ["typed, not left", "in the pane", "- {Name: A}‹A›", "+ {Name: Draw}‹Draw›"],
      ["left with Escape", "in the pane", "- {Name: Draw}‹Draw›", "+ {Name: A}‹A›"],
      [
        "left with Enter",
        "- a agent A @0,0 out out",
        "+ a agent Drawer @0,0 out out",
        "in the pane",
        "- <bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
        "- {Name: A}‹A›",
        "+ <bot: Agent> Drawer‹Drawer› a [<star> Save to library]‹Save to library›",
        "+ {Name: Drawer}‹Drawer›",
      ],
      ["left as it was"],
      [
        "emptied",
        "- a agent Drawer @0,0 out out",
        "+ a agent null @0,0 out out",
        "in the pane",
        "- <bot: Agent> Drawer‹Drawer› a [<star> Save to library]‹Save to library›",
        "- {Name: Drawer}‹Drawer›",
        "+ <bot: Agent> a‹a› a [<star> Save to library]‹Save to library›",
        "+ {Name: (a)}‹a›",
      ],
      [
        "isolated",
        "- a agent null @0,0 out out",
        `+ a agent null @0,0 out out {"isolated_worktree":true}`,
        "in the pane",
        "- (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
        "- .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
        "+ (Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
        "+ .pdo/runs/<run>/nodes/a/iter-<n>‹.pdo/runs/<run>/nodes/a/iter-<n>›",
        "+ [Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
        "+ [<chevron-right>] none",
      ],
      [
        "on demand",
        `- a agent null @0,0 out out {"isolated_worktree":true}`,
        `+ a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true}`,
        "in the pane",
        "- [ On demand]‹On demand›",
        "+ [on On demand]‹On demand›",
      ],
      [
        "interactive",
        `- a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true}`,
        `+ a agent null @0,0 out out interactive {"isolated_worktree":true,"on_demand":true,"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
        "in the pane",
        "- [ Interactive]‹Interactive›",
        "- [<sparkles> Skills No skill <chevron-down>]",
        "+ [on Interactive]‹Interactive› [<upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›",
        "+ [<sparkles> Skills 1 active skill <chevron-down>]",
        "+ <lock> Added at launch /pdo-interactive‹Added at launch (Interactive)›",
      ],
      [
        "orchestrator",
        `- a agent null @0,0 out out interactive {"isolated_worktree":true,"on_demand":true,"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
        `+ a agent null @0,0 out out interactive {"isolated_worktree":true,"on_demand":true,"orchestrator":true,"skills":[{"id":"pdo-interactive","name":"pdo-interactive"},{"id":"pdo-orchestrate","name":"pdo-orchestrate"}]}`,
        "in the pane",
        "- [ Orchestrator]‹Orchestrator›",
        "- [<sparkles> Skills 1 active skill <chevron-down>]",
        "- <lock> Added at launch /pdo-interactive‹Added at launch (Interactive)›",
        "+ [on Orchestrator]‹Orchestrator›",
        "+ [<sparkles> Skills 2 active skills <chevron-down>]",
        "+ <lock> Added at launch /pdo-interactive /pdo-orchestrate‹Added at launch (Interactive, Orchestrator)›",
      ],
      [
        "not interactive any more",
        `- a agent null @0,0 out out interactive {"isolated_worktree":true,"on_demand":true,"orchestrator":true,"skills":[{"id":"pdo-interactive","name":"pdo-interactive"},{"id":"pdo-orchestrate","name":"pdo-orchestrate"}]}`,
        `+ a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true,"orchestrator":true,"skills":[{"id":"pdo-orchestrate","name":"pdo-orchestrate"}]}`,
        "in the pane",
        "- [on Interactive]‹Interactive› [<upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›",
        "- [<sparkles> Skills 2 active skills <chevron-down>]",
        "- <lock> Added at launch /pdo-interactive /pdo-orchestrate‹Added at launch (Interactive, Orchestrator)›",
        "+ [ Interactive]‹Interactive›",
        "+ [<sparkles> Skills 1 active skill <chevron-down>]",
        "+ <lock> Added at launch /pdo-orchestrate‹Added at launch (Orchestrator)›",
      ],
      [
        "nor orchestrator",
        `- a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true,"orchestrator":true,"skills":[{"id":"pdo-orchestrate","name":"pdo-orchestrate"}]}`,
        `+ a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true,"orchestrator":false}`,
        "in the pane",
        "- [on Orchestrator]‹Orchestrator›",
        "- [<sparkles> Skills 1 active skill <chevron-down>]",
        "- <lock> Added at launch /pdo-orchestrate‹Added at launch (Orchestrator)›",
        "+ [ Orchestrator]‹Orchestrator›",
        "+ [<sparkles> Skills No skill <chevron-down>]",
      ],
      [
        "nor on demand",
        `- a agent null @0,0 out out {"isolated_worktree":true,"on_demand":true,"orchestrator":false}`,
        `+ a agent null @0,0 out out {"isolated_worktree":true,"on_demand":false,"orchestrator":false}`,
        "in the pane",
        "- [on On demand]‹On demand›",
        "+ [ On demand]‹On demand›",
      ],
      [
        "shared again",
        `- a agent null @0,0 out out {"isolated_worktree":true,"on_demand":false,"orchestrator":false}`,
        `+ a agent null @0,0 out out {"isolated_worktree":false,"on_demand":false,"orchestrator":false}`,
        "in the pane",
        "- (Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
        "- .pdo/runs/<run>/nodes/a/iter-<n>‹.pdo/runs/<run>/nodes/a/iter-<n>›",
        "- [Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
        "- [<chevron-right>] none",
        "+ (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
        "+ .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
      ],
      [
        "prompt",
        "prompt of a: Draw it.",
        "in the pane",
        "- {Prompt: Do it.}‹/ inserts a skill; one this node does not receive joins its skills›",
        "+ {Prompt: Draw it.}‹/ inserts a skill; one this node does not receive joins its skills›",
      ],
      [
        "renamed by somebody else",
        `- a agent null @0,0 out out {"isolated_worktree":false,"on_demand":false,"orchestrator":false}`,
        `+ a agent Elsewhere @0,0 out out {"isolated_worktree":false,"on_demand":false,"orchestrator":false}`,
        "in the pane",
        "- <bot: Agent> a‹a› a [<star> Save to library]‹Save to library›",
        "- {Name: (a)}‹a›",
        "+ <bot: Agent> Elsewhere‹Elsewhere› a [<star> Save to library]‹Save to library›",
        "+ {Name: Elsewhere}‹Elsewhere›",
      ],
    ],
    ["a"],
  ]);
});

it("says what to put in a worktree of the node's own, and nothing for a shared one", async () => {
  await open({ p: flow([node("a", { isolated_worktree: true, provisioning: { copy: [".env"], hardlink: [], symlink: [] } as never })]) });
  await select("a");
  const seen: unknown[] = [within(/rovision/)];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, ...effect()]));
  await step("opened", click(control("button", /^Provisioning/)));
  const field = control("textbox", "Copy patterns") as HTMLTextAreaElement;
  expect([field.readOnly, field.disabled]).toEqual([false, false]);
  await step("typed", type(control("textbox", "Copy patterns"), ".env\nlocal.toml"));
  await step("another way", type(control("textbox", "Symlink patterns"), "node_modules"));
  await step("shared", click("workspace-shared"));
  await step("its own again", click("workspace-isolated"));
  expect(seen).toEqual([
    ["[Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›"],
    [
      "opened",
      "in the pane",
      "- [Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "- [<chevron-right>] 0 inherited · 1 at this level",
      "+ [open Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "+ [<chevron-down>] 0 inherited · 1 at this level",
      "+ Resolve against‹Resolve against›",
      "+ {/absolute/path/to/repository: (/absolute/path/to/repository)}",
      "+ Instance · 0 Project · 0 Run · 0 Node · 1 [<info> About provisioning levels]",
      "+ copy[<info> About copy]",
      "+ No inherited rules",
      "+ {Copy patterns: .env}",
      "+ ·",
      "+ hardlink[<info> About hardlink]",
      "+ No inherited rules",
      "+ {Hardlink patterns: (one pattern per line",
      "+ !path excludes)}",
      "+ symlink[<info> About symlink]",
      "+ No inherited rules",
      "+ {Symlink patterns: (one pattern per line",
      "+ !path excludes)}",
      "+ Resolved plan · live",
      "+ 0 paths added · 0 Git paths skipped",
    ],
    [
      "typed",
      `- a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env"],"hardlink":[],"symlink":[]}}`,
      `+ a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":[]}}`,
      "in the pane",
      "- [<chevron-down>] 0 inherited · 1 at this level",
      "- Instance · 0 Project · 0 Run · 0 Node · 1 [<info> About provisioning levels]",
      "- {Copy patterns: .env}",
      "+ [<chevron-down>] 0 inherited · 2 at this level",
      "+ Instance · 0 Project · 0 Run · 0 Node · 2 [<info> About provisioning levels]",
      "+ {Copy patterns: .env⏎local.toml}",
      "+ ·",
    ],
    [
      "another way",
      `- a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":[]}}`,
      `+ a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":["node_modules"]}}`,
      "in the pane",
      "- [<chevron-down>] 0 inherited · 2 at this level",
      "- Instance · 0 Project · 0 Run · 0 Node · 2 [<info> About provisioning levels]",
      "- {Symlink patterns: (one pattern per line",
      "- !path excludes)}",
      "+ [<chevron-down>] 0 inherited · 3 at this level",
      "+ Instance · 0 Project · 0 Run · 0 Node · 3 [<info> About provisioning levels]",
      "+ {Symlink patterns: node_modules}",
      "+ ·",
    ],
    [
      "shared",
      `- a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":["node_modules"]}}`,
      `+ a agent A @0,0 out out {"isolated_worktree":false,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":["node_modules"]}}`,
      "in the pane",
      "- (Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
      "- .pdo/runs/<run>/nodes/a/iter-<n>‹.pdo/runs/<run>/nodes/a/iter-<n>›",
      "- [open Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "- [<chevron-down>] 0 inherited · 3 at this level",
      "- Resolve against‹Resolve against›",
      "- {/absolute/path/to/repository: (/absolute/path/to/repository)}",
      "- Instance · 0 Project · 0 Run · 0 Node · 3 [<info> About provisioning levels]",
      "- copy[<info> About copy]",
      "- No inherited rules",
      "- {Copy patterns: .env⏎local.toml}",
      "- ·",
      "- ·",
      "- hardlink[<info> About hardlink]",
      "- No inherited rules",
      "- {Hardlink patterns: (one pattern per line",
      "- !path excludes)}",
      "- symlink[<info> About symlink]",
      "- No inherited rules",
      "- {Symlink patterns: node_modules}",
      "- ·",
      "- Resolved plan · live",
      "- 0 paths added · 0 Git paths skipped",
      "+ (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
      "+ .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
    ],
    [
      "its own again",
      `- a agent A @0,0 out out {"isolated_worktree":false,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":["node_modules"]}}`,
      `+ a agent A @0,0 out out {"isolated_worktree":true,"provisioning":{"copy":[".env","local.toml"],"hardlink":[],"symlink":["node_modules"]}}`,
      "in the pane",
      "- (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
      "- .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
      "+ (Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
      "+ .pdo/runs/<run>/nodes/a/iter-<n>‹.pdo/runs/<run>/nodes/a/iter-<n>›",
      "+ [Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "+ [<chevron-right>] 0 inherited · 3 at this level",
    ],
  ]);
});

it("adds the skill of a toggle once, a node that chose it already keeping its own", async () => {
  await open({ p: flow([node("a", { skills: ["pdo-orchestrate", "s1", "pdo-interactive"].map((id) => ({ id, name: id })) })]) });
  await select("a");
  await click("node-interactive-toggle");
  await click("node-orchestrator-toggle");
  const { interactive, orchestrator, skills } = tab().pipeline.nodes[0];
  expect([interactive, orchestrator, skills!.map((s) => s.id).join(" ")]).toEqual([true, true, "pdo-orchestrate s1 pdo-interactive"]);
});

it("says that a toggle lost its skill, and gives it back", async () => {
  await open({ p: flow([node("a", { interactive: true, orchestrator: true, skills: [{ id: "s1", name: "drawing" }] })]) });
  await select("a");
  const seen: unknown[] = [within(/was removed/)];
  await click(control("button", "Re-add it", "node-interactive-skill-missing"));
  seen.push(effect());
  await click(control("button", "Re-add it", "node-orchestrator-skill-missing"));
  seen.push(effect());
  expect(seen).toEqual([
    ["<triangle-alert> pdo-interactive skill was removed [Re-add it]", "<triangle-alert> pdo-orchestrate skill was removed [Re-add it]"],
    [
      `- a agent A @0,0 out out interactive {"orchestrator":true,"skills":[{"id":"s1","name":"drawing"}]}`,
      `+ a agent A @0,0 out out interactive {"orchestrator":true,"skills":[{"id":"s1","name":"drawing"},{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- <triangle-alert> pdo-interactive skill was removed [Re-add it]",
      "- [<sparkles> Skills 1 active skill <chevron-down>]",
      "+ [<sparkles> Skills 2 active skills <chevron-down>]",
    ],
    [
      `- a agent A @0,0 out out interactive {"orchestrator":true,"skills":[{"id":"s1","name":"drawing"},{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out interactive {"orchestrator":true,"skills":[{"id":"s1","name":"drawing"},{"id":"pdo-interactive","name":"pdo-interactive"},{"id":"pdo-orchestrate","name":"pdo-orchestrate"}]}`,
      "in the pane",
      "- <triangle-alert> pdo-orchestrate skill was removed [Re-add it]",
      "- [<sparkles> Skills 2 active skills <chevron-down>]",
      "+ [<sparkles> Skills 3 active skills <chevron-down>]",
    ],
  ]);
});

it("offers no effort where the harness gives none, and keeps the one a node has", async () => {
  const p = (effort: string | null) => flow([node("a", { agent_choice: { mode: "custom", harness: "bare", model: null, effort } } as never)]);
  const seen: unknown[] = [];
  for (const effort of [null, "high"]) {
    await openEditor({ p: p(effort) }, { before: (d) => d.on("GET /settings", { harness_descriptors: { path: null, names: ["bare"], harnesses: [harness("bare", { models: ["one"] })], rejected: [], reason: null } }) });
    await select("a");
    seen.push([effort, look("node-agent-control-custom")]);
    // Nobody knows what this model takes: its effort is not said unsupported.
    if (effort) seen.push(await choose("Effort"));
    await stopEditor();
    startEditor();
  }
  expect(seen).toEqual([
    [null, ["[bare <chevron-down>]‹bare› [default <chevron-down>]‹default›"]],
    ["high", ["[bare <chevron-down>]‹bare› [default <chevron-down>]‹default› [high <chevron-down>]‹high›"]],
    ["[default]", "[on <check> high]"],
  ]);
});

it("runs a node on what it inherits, on a profile or on a combination of its own", async () => {
  await open({ p: flow([node("a"), node("b"), node("fresh"), node("old", { harnesses: { claude: { model: "tiny", effort: "off" } } }), node("gone", { agent_choice: { mode: "profile", profile_id: "zed" } }), node("odd", { agent_choice: { mode: "custom", harness: "mystery", model: "m1", effort: "turbo" } })]) });
  const seen: unknown[] = [];
  const mode = (name: string) => click(control("radio", name));
  const step = async (what: string, gesture: Promise<unknown>) => seen.push([what, (await gesture) ?? "", ...effect()]);
  await select("a");
  await step("profile", mode("Profile"));
  await step("another one", choose("Profile", /Fast/));
  await step("custom", mode("Custom"));
  // Its model has the width the stylesheet gives it, between the harness and the effort.
  expect(control("button", "Model").closest(".ei-agent__slot.ei-agent__model")).not.toBeNull();
  await step("model", choose("Model", /opus/));
  await step("effort", choose("Effort", /high/));
  // Away and back: the combination comes back whole.
  await mode("Profile");
  await mode("Custom");
  expect(tab().pipeline.nodes[0].agent_choice).toMatchObject({ mode: "custom", effort: "high" });
  await step("a model without that effort", choose("Model", /tiny/));
  await step("its efforts", choose("Effort", /off/));
  await step("no effort", choose("Effort", /default/));
  await step("no model", choose("Model", /default/));
  await step("a model of one's own", choose("Model", /other/));
  await step("typed", write(control("textbox", "Model"), " my model ", "Enter"));
  // The field opens under the keyboard, on the model there is.
  const model = () => control("textbox", "Model") as HTMLInputElement;
  await choose("Model", /other/);
  seen.push(["to change", model().value, document.activeElement === model()]);
  await step("given up", write(model(), "x", "Escape"));
  await step("inherit", mode("Inherit"));
  await step("the profile it had", mode("Profile"));
  await step("the combination it had", mode("Custom"));
  await step("an effort", choose("Effort", /high/));
  await step("a harness without effort", choose("Harness", /opencode/));
  await step("a harness that lists no model", choose("Harness", /copilot/));
  await step("typed on it", write(control("textbox", "Model"), "gpt-x"));
  await step("emptied", write(model(), " "));
  await step("a harness with a first model and a medium effort", choose("Harness", /claude/));
  await select("b");
  await step("another node knows nothing of it", mode("Custom"));
  for (const id of ["old", "gone", "odd"]) {
    await select(id);
    seen.push([id, within(/Custom\]|claude|mystery|missing/), document.querySelector(".ei-agent[data-broken]") !== null]);
  }
  // Opening a node leaves the keyboard where it is; its harness, gone from the list, is still in it.
  seen.push([document.activeElement === model(), await choose("Harness")]);
  // Deleted since this browser listed it: its name, not its id.
  rememberProfileNames([{ id: "zed", name: "Reviewer fast" }]);
  await select("a");
  await select("gone");
  seen.push(["gone, once known", within(/missing/), control("button", /^Profile/).textContent]);
  // The Default profile names a harness and nothing more: a combination starts from what that harness offers.
  daemon.on("GET /settings/agent-profiles", { profiles: [profile("default", "Default", null, null)] });
  await act(async () => void window.dispatchEvent(new Event(AGENT_PROFILES_CHANGED)));
  await select("fresh");
  await step("a combination from a harness alone", mode("Custom"));
  expect(seen).toEqual([
    [
      "profile",
      "",
      "- a agent A @0,0 out out",
      `+ a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"deep"}}`,
      "in the pane",
      "- (Agent) [on Inherit] [Profile] [Custom]",
      "- claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "+ (Agent) [Inherit] [on Profile] [Custom]",
      "+ [Deep <chevron-down> =Profile]‹Deep›",
      "+ claude · opus · high‹Resolved agent · claude · opus · high›",
    ],
    [
      "another one",
      ["[on <check> Deep claude · opus · high]", "[Fast claude · sonnet · low]", "[Default claude · sonnet · high]"],
      `- a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"deep"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"fast"}}`,
      "in the pane",
      "- [Deep <chevron-down> =Profile]‹Deep›",
      "- claude · opus · high‹Resolved agent · claude · opus · high›",
      "+ [Fast <chevron-down> =Profile]‹Fast›",
      "+ claude · sonnet · low‹Resolved agent · claude · sonnet · low›",
    ],
    [
      "custom",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"fast"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"sonnet"}}`,
      "in the pane",
      "- (Agent) [Inherit] [on Profile] [Custom]",
      "- [Fast <chevron-down> =Profile]‹Fast›",
      "- claude · sonnet · low‹Resolved agent · claude · sonnet · low›",
      "+ (Agent) [Inherit] [Profile] [on Custom]",
      "+ [claude <chevron-down> =Harness]‹claude› [sonnet <chevron-down> =Model]‹sonnet› [high <chevron-down> =Effort]‹high›",
    ],
    [
      "model",
      ["[default]", "[on <check> sonnet]", "[opus 1M]", "[tiny]", "[other…]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"sonnet"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"opus"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [sonnet <chevron-down> =Model]‹sonnet› [high <chevron-down> =Effort]‹high›",
      "+ [claude <chevron-down> =Harness]‹claude› [opus <chevron-down> =Model]‹opus› [high <chevron-down> =Effort]‹high›",
    ],
    ["effort", ["[default]", "[low]", "[medium]", "[on <check> high]"]],
    [
      "a model without that effort",
      ["[default]", "[sonnet]", "[on <check> opus 1M]", "[tiny]", "[other…]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"opus"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"tiny"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [opus <chevron-down> =Model]‹opus› [high <chevron-down> =Effort]‹high›",
      "+ [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [high <chevron-down> =Effort]‹high›",
    ],
    [
      "its efforts",
      ["[default]", "[on <check> high unsupported]", "[off]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"tiny"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"off","harness":"claude","mode":"custom","model":"tiny"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [high <chevron-down> =Effort]‹high›",
      "+ [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [off <chevron-down> =Effort]‹off›",
    ],
    [
      "no effort",
      ["[default]", "[on <check> off]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":"off","harness":"claude","mode":"custom","model":"tiny"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"tiny"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [off <chevron-down> =Effort]‹off›",
      "+ [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "no model",
      ["[default]", "[sonnet]", "[opus 1M]", "[on <check> tiny]", "[other…]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"tiny"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":null}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [tiny <chevron-down> =Model]‹tiny› [default <chevron-down> =Effort]‹default›",
      "+ [claude <chevron-down> =Harness]‹claude› [default <chevron-down> =Model]‹default› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "a model of one's own",
      ["[on <check> default]", "[sonnet]", "[opus 1M]", "[tiny]", "[other…]"],
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [default <chevron-down> =Model]‹default› [default <chevron-down> =Effort]‹default›",
      "+ [claude <chevron-down> =Harness]‹claude› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "typed",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":null}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"my model"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
      "+ [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [default <chevron-down> =Effort]‹default›",
    ],
    ["to change", "my model", true],
    ["given up", ""],
    [
      "inherit",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"my model"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"mode":"inherit"}}`,
      "in the pane",
      "- (Agent) [Inherit] [Profile] [on Custom]",
      "- [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [default <chevron-down> =Effort]‹default›",
      "+ (Agent) [on Inherit] [Profile] [Custom]",
      "+ claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
    ],
    [
      "the profile it had",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"mode":"inherit"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"fast"}}`,
      "in the pane",
      "- (Agent) [on Inherit] [Profile] [Custom]",
      "- claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "+ (Agent) [Inherit] [on Profile] [Custom]",
      "+ [Fast <chevron-down> =Profile]‹Fast›",
      "+ claude · sonnet · low‹Resolved agent · claude · sonnet · low›",
    ],
    [
      "the combination it had",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"mode":"profile","profile_id":"fast"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"my model"}}`,
      "in the pane",
      "- (Agent) [Inherit] [on Profile] [Custom]",
      "- [Fast <chevron-down> =Profile]‹Fast›",
      "- claude · sonnet · low‹Resolved agent · claude · sonnet · low›",
      "+ (Agent) [Inherit] [Profile] [on Custom]",
      "+ [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "an effort",
      ["[on <check> default]", "[low]", "[medium]", "[high]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"claude","mode":"custom","model":"my model"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"my model"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [default <chevron-down> =Effort]‹default›",
      "+ [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [high <chevron-down> =Effort]‹high›",
    ],
    [
      "a harness without effort",
      ["[on <check> claude]", "[opencode]", "[copilot]", "[off absent not installed]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"my model"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"opencode","mode":"custom","model":"gpt"}}`,
      "in the pane",
      "- [claude <chevron-down> =Harness]‹claude› [my model <chevron-down> =Model]‹my model› [high <chevron-down> =Effort]‹high›",
      "+ [opencode <chevron-down> =Harness]‹opencode› [gpt <chevron-down> =Model]‹gpt›",
    ],
    [
      "a harness that lists no model",
      ["[claude]", "[on <check> opencode]", "[copilot]", "[off absent not installed]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"opencode","mode":"custom","model":"gpt"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":null}}`,
      "in the pane",
      "- [opencode <chevron-down> =Harness]‹opencode› [gpt <chevron-down> =Model]‹gpt›",
      "+ [copilot <chevron-down> =Harness]‹copilot› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "typed on it",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":null}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":"gpt-x"}}`,
      "in the pane",
      "- [copilot <chevron-down> =Harness]‹copilot› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
      "+ [copilot <chevron-down> =Harness]‹copilot› {Model: gpt-x}‹Model · gpt-x› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "emptied",
      "",
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":"gpt-x"}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":null}}`,
      "in the pane",
      "- [copilot <chevron-down> =Harness]‹copilot› {Model: gpt-x}‹Model · gpt-x› [default <chevron-down> =Effort]‹default›",
      "+ [copilot <chevron-down> =Harness]‹copilot› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
    ],
    [
      "a harness with a first model and a medium effort",
      ["[claude]", "[opencode]", "[on <check> copilot]", "[off absent not installed]"],
      `- a agent A @0,0 out out {"agent_choice":{"effort":null,"harness":"copilot","mode":"custom","model":null}}`,
      `+ a agent A @0,0 out out {"agent_choice":{"effort":"medium","harness":"claude","mode":"custom","model":"sonnet"}}`,
      "in the pane",
      "- [copilot <chevron-down> =Harness]‹copilot› {Model: (model)}‹Model› [default <chevron-down> =Effort]‹default›",
      "+ [claude <chevron-down> =Harness]‹claude› [sonnet <chevron-down> =Model]‹sonnet› [medium <chevron-down> =Effort]‹medium›",
    ],
    [
      "another node knows nothing of it",
      "",
      "- b agent B @0,0 out out",
      `+ b agent B @0,0 out out {"agent_choice":{"effort":"high","harness":"claude","mode":"custom","model":"sonnet"}}`,
      "in the pane",
      "- (Agent) [on Inherit] [Profile] [Custom]",
      "- claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "+ (Agent) [Inherit] [Profile] [on Custom]",
      "+ [claude <chevron-down> =Harness]‹claude› [sonnet <chevron-down> =Model]‹sonnet› [high <chevron-down> =Effort]‹high›",
    ],
    [
      "old",
      [
        "(Agent) [on Inherit] [Profile] [Custom]",
        "claude · tiny · off‹Resolved agent · claude · tiny · off›",
        "[Default (claude floor) <chevron-down>]",
        "claude [tiny <chevron-down>]",
      ],
      false,
    ],
    [
      "gone",
      [
        "(Agent) [Inherit] [on Profile] [Custom]",
        "<triangle-alert> missing · claude · sonnet · high‹Profile zed is missing: the next tier resolves›",
        "[Default (claude floor) <chevron-down>]",
        "claude [default model <chevron-down>]",
      ],
      true,
    ],
    [
      "odd",
      [
        "(Agent) [Inherit] [Profile] [on Custom]",
        "[mystery <chevron-down> =Harness]‹mystery› {Model: m1}‹Model · m1› [turbo <chevron-down> =Effort]‹turbo›",
        "[Default (claude floor) <chevron-down>]",
        "claude [default model <chevron-down>]",
      ],
      false,
    ],
    [false, ["[on <check> mystery unknown]", "[claude]", "[opencode]", "[copilot]", "[off absent not installed]"]],
    ["gone, once known", ["<triangle-alert> missing · claude · sonnet · high‹Profile Reviewer fast is missing: the next tier resolves›"], "Reviewer fast"],
    [
      "a combination from a harness alone",
      "",
      "- fresh agent FRESH @0,0 out out",
      `+ fresh agent FRESH @0,0 out out {"agent_choice":{"effort":"medium","harness":"claude","mode":"custom","model":"sonnet"}}`,
      "in the pane",
      "- (Agent) [on Inherit] [Profile] [Custom]",
      "- claude · — · —‹Resolved agent · claude · — · —›",
      "+ (Agent) [Inherit] [Profile] [on Custom]",
      "+ [claude <chevron-down> =Harness]‹claude› [sonnet <chevron-down> =Model]‹sonnet› [medium <chevron-down> =Effort]‹medium›",
    ],
  ]);
});

it("still edits, for a screen reader, the harness, the model and the effort written on the node", async () => {
  await open({ p: flow([
    node("a"),
    node("typed", { pin_harness: "copilot", harnesses: { copilot: { model: "gpt-x" } } }),
    node("bare", { pin_harness: "copilot" }),
    node("unfit", { harnesses: { claude: { model: "tiny", effort: "high" } } }),
    node("unknown", { pin_harness: "mystery", harnesses: { mystery: { effort: "turbo" } } }),
    node("without", { pin_harness: "opencode" }),
  ]) });
  await select("a");
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  await step("a model", click("node-model-trigger").then(() => click("node-model-option-opus")));
  await step("no model", click("node-model-trigger").then(() => click("node-model-option-default")));
  await step("pinned", click("node-harness-select").then(() => click("node-harness-select-option-copilot")));
  await step("typed model", write("node-model-input", "gpt-x"));
  await step("effort", click("node-effort-option-high"));
  await step("no effort", click("node-effort-option-default"));
  for (const id of ["typed", "bare", "unfit", "unknown", "without"]) {
    await select(id);
    seen.push([id, within(/claude|copilot|mystery|opencode|Default\]|default\]|high|turbo/)]);
    if (id === "bare") await step("looked at, not typed in", write("node-model-input", ""));
  }
  await select("unfit");
  await step("the unfit effort dropped", click("node-effort-option-default"));
  expect(seen).toEqual([
    [
      "a model",
      "- a agent A @0,0 out out",
      `+ a agent A @0,0 out out {"model":"opus"}`,
      "in the pane",
      "- claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "- claude [default model <chevron-down>]",
      "+ claude · opus · high‹Resolved agent · claude · opus · high›",
      "+ claude [opus <chevron-down>]",
    ],
    [
      "no model",
      `- a agent A @0,0 out out {"model":"opus"}`,
      "+ a agent A @0,0 out out",
      "in the pane",
      "- claude · opus · high‹Resolved agent · claude · opus · high›",
      "- claude [opus <chevron-down>]",
      "+ claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "+ claude [default model <chevron-down>]",
    ],
    [
      "pinned",
      "- a agent A @0,0 out out",
      `+ a agent A @0,0 out out {"pin_harness":"copilot"}`,
      "in the pane",
      "- claude · sonnet · high‹Resolved agent · claude · sonnet · high›",
      "- [Default (claude floor) <chevron-down>]",
      "- claude [default model <chevron-down>]",
      "- (Effort) [on Default] [low] [medium] [high]",
      "+ copilot · — · —‹Resolved agent · copilot · — · —›",
      "+ [copilot <chevron-down>]",
      "+ copilot {type a model id…: (type a model id…)}",
      "+ (Effort) [on Default] [low] [high]",
    ],
    [
      "typed model",
      `- a agent A @0,0 out out {"pin_harness":"copilot"}`,
      `+ a agent A @0,0 out out {"model":"gpt-x","pin_harness":"copilot"}`,
      "in the pane",
      "- copilot · — · —‹Resolved agent · copilot · — · —›",
      "- copilot {type a model id…: (type a model id…)}",
      "+ copilot · gpt-x · —‹Resolved agent · copilot · gpt-x · —›",
      "+ copilot {type a model id…: gpt-x}",
    ],
    [
      "effort",
      `- a agent A @0,0 out out {"model":"gpt-x","pin_harness":"copilot"}`,
      `+ a agent A @0,0 out out {"effort":"high","model":"gpt-x","pin_harness":"copilot"}`,
      "in the pane",
      "- copilot · gpt-x · —‹Resolved agent · copilot · gpt-x · —›",
      "- (Effort) [on Default] [low] [high]",
      "+ copilot · gpt-x · high‹Resolved agent · copilot · gpt-x · high›",
      "+ (Effort) [Default] [low] [on high]",
    ],
    [
      "no effort",
      `- a agent A @0,0 out out {"effort":"high","model":"gpt-x","pin_harness":"copilot"}`,
      `+ a agent A @0,0 out out {"model":"gpt-x","pin_harness":"copilot"}`,
      "in the pane",
      "- copilot · gpt-x · high‹Resolved agent · copilot · gpt-x · high›",
      "- (Effort) [Default] [low] [on high]",
      "+ copilot · gpt-x · —‹Resolved agent · copilot · gpt-x · —›",
      "+ (Effort) [on Default] [low] [high]",
    ],
    [
      "typed",
      [
        "copilot · gpt-x · —‹Resolved agent · copilot · gpt-x · —›",
        "[copilot <chevron-down>]",
        "copilot {type a model id…: gpt-x}",
        "(Effort) [on Default] [low] [high]",
      ],
    ],
    [
      "bare",
      [
        "copilot · — · —‹Resolved agent · copilot · — · —›",
        "[copilot <chevron-down>]",
        "copilot {type a model id…: (type a model id…)}",
        "(Effort) [on Default] [low] [high]",
      ],
    ],
    ["looked at, not typed in"],
    [
      "unfit",
      [
        "claude · tiny · high‹Resolved agent · claude · tiny · high›",
        "[Default (claude floor) <chevron-down>]",
        "claude [tiny <chevron-down>]",
        "(Effort) [Default] [off] [off on high]",
        `status! <triangle-alert> Unsupported‹"high" is not supported by the selected model. Pick a supported level, or Default to unset.›`,
      ],
    ],
    [
      "unknown",
      [
        "mystery · — · turbo‹Resolved agent · mystery · — · turbo›",
        "[mystery <chevron-down>]",
        "mystery {type a model id…: (type a model id…)}",
        "(Effort) [Default] [on turbo]",
      ],
    ],
    [
      "without",
      [
        "opencode · — · —‹Resolved agent · opencode · — · —›",
        "[opencode <chevron-down>]",
        "opencode [default model <chevron-down>]",
        "(Effort) [off on Default]",
      ],
    ],
    [
      "the unfit effort dropped",
      `- unfit agent UNFIT @0,0 out out {"effort":"high","harnesses":{"claude":{"effort":"high","model":"tiny"}},"model":"tiny"}`,
      `+ unfit agent UNFIT @0,0 out out {"harnesses":{"claude":{"effort":"high","model":"tiny"}},"model":"tiny"}`,
      "in the pane",
      "- (Effort) [Default] [off] [off on high]",
      `- status! <triangle-alert> Unsupported‹"high" is not supported by the selected model. Pick a supported level, or Default to unset.›`,
      "+ (Effort) [on Default] [off]",
    ],
  ]);
});

it("completes the skills of the bank in a prompt, and adds the ones the node lacks", async () => {
  await open({ p: { pipeline: flow([node("a", { skills: [{ id: "s1", name: "drawing" }] })]), prompts: { a: "Use" } } });
  await select("a");
  const field = control("textbox", "Prompt") as HTMLTextAreaElement;
  const say = async (text: string) => {
    field.focus();
    await type(field, text);
    field.setSelectionRange(text.length, text.length);
  };
  const list = () => (document.querySelector("[role=listbox]") ? look(document.querySelector("[role=listbox]")!) : null);
  const seen: unknown[] = [];
  await say("Use /dra");
  seen.push(list(), effect());
  await press("ArrowDown", {}, field);
  await press("Enter", {}, field);
  await settle(20);
  seen.push(list(), effect(), field.selectionStart);
  await say("Use /drafting then /draw");
  await press("Escape", {}, field);
  seen.push(list(), effect());
  expect(seen).toEqual([
    [
      "On this node",
      "[on <circle-check> /drawing on this node]",
      "Skill bank",
      "[<sparkles> /drafting adds it to the node]",
      "↑↓ choose · ↵ insert · esc close",
    ],
    [
      "prompt of a: Use /dra",
      "in the pane",
      "- {Prompt: Use}‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ {Prompt: Use /dra}‹/ inserts a skill; one this node does not receive joins its skills›",
    ],
    null,
    [
      `- a agent A @0,0 out out {"skills":[{"id":"s1","name":"drawing"}]}`,
      `+ a agent A @0,0 out out {"skills":[{"id":"s1","name":"drawing"},{"id":"s2","name":"drafting"}]}`,
      "prompt of a: Use /drafting ",
      "in the pane",
      "- [<sparkles> Skills 1 active skill <chevron-down>]",
      "- {Prompt: Use /dra}‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ [<sparkles> Skills 2 active skills <chevron-down>]",
      "+ drafting · added",
      "+ {Prompt: Use /drafting }‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ <sparkles>/drafting was added to this node's skills.",
    ],
    14,
    null,
    [
      "prompt of a: Use /drafting then /draw",
      "in the pane",
      "- {Prompt: Use /drafting }‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ {Prompt: Use /drafting then /draw}‹/ inserts a skill; one this node does not receive joins its skills›",
    ],
  ]);
});

/** Two nodes read what `a` gives, one through a condition; a field has a type this version does not know. */
const read = () => flow(
  [node("a", { outputs: [{ name: "spec", port_type: "markdown", frontmatter: { verdict: { type: "enum", allowed: ["PASS", "FAIL"] }, ripe: { type: "banana" as "int" } } }, { name: "log", port_type: "html" }] }), node("b"), node("c")],
  [wire("a.spec>b.spec"), wire("a.spec+log>c.spec", { when: { "spec.verdict": { eq: "PASS" } } })],
);

it("declares, renames, types and removes what a node gives", async () => {
  await open({ p: read() });
  await select("a");
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  const card = (name: string) => `output-port-card-${name}`;
  const name = (port: string) => control("textbox", "Port name", card(port));
  // A card for each output: its line, then its settings.
  expect([...document.querySelectorAll(".ei-port")].map((el) => [...el.children].map((part) => part.className))).toEqual([["ei-port__head", "ei-port__body"], ["ei-port__head", "ei-port__body"]]);
  expect(document.querySelectorAll(".ei-port__head .ei-port__row > .port-row.ei-line")).toHaveLength(2);
  await step("a new name, not left", type(name("spec"), "plan"));
  // The tour that asks for a new name lights the card by its place in the list, and what is said under it with it.
  seen.push([0, 1].map((i) => [document.querySelector<HTMLInputElement>(`${outputSlot(i)} input`)!.value, look(document.querySelector(outputNotices(i))!)]));
  await step("left with Escape", write(name("spec"), "plan", "Escape"));
  // The refusal is under the field, perhaps below the edge of the panel.
  const shownAt = vi.fn(function (this: Element, how) { seen.push(["brought into view", this.textContent, how]); });
  Element.prototype.scrollIntoView = shownAt;
  await step("the name of its neighbour", write(name("spec"), "log", "Enter"));
  delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
  await step("left there", act(async () => name("spec").blur()));
  await step("no name", write(name("spec"), " "));
  await step("a new name", write(name("spec"), " plan "));
  await step("added", click(control("button", "Add output")));
  await step("added again", click(control("button", "Add output")));
  await step("an unwired one renamed, not left", type(name("log"), "journal"));
  await step("an image", type(control("combobox", "Output type", card("plan")), "image"));
  await step("a Markdown page again", type(control("combobox", "Output type", card("plan")), "markdown"));
  // The types say on hover what their name does not.
  seen.push([...at(control("combobox", "Output type", card("plan"))).querySelectorAll("option")].map((o) => [o.value, o.text, o.title].filter(Boolean).join(" · ")));
  await step("folded", click(control("button", "Toggle output body", card("plan"))));
  await step("unfolded", click(control("button", "Toggle output body", card("plan"))));
  await step("removed", click(control("button", "Delete port", card("log"))));
  await step("one just added, renamed at once", write(name("out-2"), "extra"));
  expect(seen).toEqual([
    [
      "a new name, not left",
      "in the pane",
      "- {Port name: spec}‹spec› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {Port name: plan}‹plan› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ spec → plan · 2 edges follow, the input spec of B and C is renamed‹2 edges follow, the input spec of B and C is renamed · ↵ applies, Esc cancels›",
    ],
    [
      ["plan", ["spec → plan · 2 edges follow, the input spec of B and C is renamed‹2 edges follow, the input spec of B and C is renamed · ↵ applies, Esc cancels›"]],
      ["log", []],
    ],
    [
      "left with Escape",
      "in the pane",
      "- {Port name: plan}‹plan› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- spec → plan · 2 edges follow, the input spec of B and C is renamed‹2 edges follow, the input spec of B and C is renamed · ↵ applies, Esc cancels›",
      "+ {Port name: spec}‹spec› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
    ["brought into view", '"log" is taken on this node', { block: "nearest" }],
    [
      "the name of its neighbour",
      "in the pane",
      "- {Port name: spec}‹spec› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {bad Port name: log}‹log› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      `+ alert! <circle-x>"log" is taken on this node`,
    ],
    [
      "left there",
      "in the pane",
      "- {bad Port name: log}‹log› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {bad Port name: spec}‹spec› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
    ["no name", "in the pane", `- alert! <circle-x>"log" is taken on this node`, "+ alert! <circle-x>A name is required"],
    [
      "a new name",
      `- a agent A @0,0 out spec {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}`,
      "- a.spec>b.spec",
      `- a.spec+log>c.spec {"when":{"spec.verdict":{"eq":"PASS"}}}`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}`,
      "+ a.plan>b.plan",
      `+ a.plan+log>c.plan {"when":{"plan.verdict":{"eq":"PASS"}}}`,
      "in the pane",
      "- {bad Port name: spec}‹spec› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- alert! <circle-x>A name is required",
      "+ {Port name: plan}‹plan› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
    [
      "added",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out`,
      "in the pane",
      "- [open <chevron-down> Outputs 2] [<plus> Add output]",
      "+ [open <chevron-down> Outputs 3] [<plus> Add output]",
      "+ [open <chevron-down> Toggle output body]",
      "+ {Port name: out}‹out› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    [
      "added again",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out+out-2`,
      "in the pane",
      "- [open <chevron-down> Outputs 3] [<plus> Add output]",
      "+ [open <chevron-down> Outputs 4] [<plus> Add output]",
      "+ [open <chevron-down> Toggle output body]",
      "+ {Port name: out-2}‹out-2› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    [
      "an unwired one renamed, not left",
      "in the pane",
      "- {Port name: log}‹log› {Output type: Markdown | Image | Image List | (HTML) | Files} [<trash2> Delete port]",
      "+ {Port name: journal}‹journal› {Output type: Markdown | Image | Image List | (HTML) | Files} [<trash2> Delete port]",
      "+ log → journal · 1 edge follows‹1 edge follows · ↵ applies, Esc cancels›",
    ],
    [
      "an image",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out+out-2`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"image"}+log {"port_type":"html"}+out+out-2`,
      "in the pane",
      "- {Port name: plan}‹plan› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "- PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "- {Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]",
      "- [<plus>field]‹Add a frontmatter field›",
      "+ {Port name: plan}‹plan› {Output type: Markdown | (Image) | Image List | HTML | Files} [<trash2> Delete port]",
    ],
    [
      "a Markdown page again",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"image"}+log {"port_type":"html"}+out+out-2`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out+out-2`,
      "in the pane",
      "- {Port name: plan}‹plan› {Output type: Markdown | (Image) | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {Port name: plan}‹plan› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "+ PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "+ {Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    ["markdown · Markdown", "image · Image", "image_list · Image List", "html · HTML", "files · Files · one file or more, any format"],
    [
      "folded",
      "in the pane",
      "- {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "- PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "- {Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]",
      "- [open <chevron-down> Toggle output body]",
      "- [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "- [<plus>field]‹Add a frontmatter field›",
      "+ [<chevron-right> Toggle output body]",
    ],
    [
      "unfolded",
      "in the pane",
      "- [<chevron-right> Toggle output body]",
      "+ {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "+ PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "+ {Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]",
      "+ [open <chevron-down> Toggle output body]",
      "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    [
      "removed",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+log {"port_type":"html"}+out+out-2`,
      `- a.plan+log>c.plan {"when":{"plan.verdict":{"eq":"PASS"}}}`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+out+out-2`,
      `+ a.plan>c.plan {"when":{"verdict":{"eq":"PASS"}}}`,
      "in the pane",
      "- [open <chevron-down> Outputs 4] [<plus> Add output]",
      "- {Port name: journal}‹journal› {Output type: Markdown | Image | Image List | (HTML) | Files} [<trash2> Delete port]",
      "- log → journal · 1 edge follows‹1 edge follows · ↵ applies, Esc cancels›",
      "- {Port name: out}‹out› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- [open <chevron-down> Toggle output body]",
      "- [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [open <chevron-down> Outputs 3] [<plus> Add output]",
      "+ {Port name: journal}‹journal› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
    [
      "one just added, renamed at once",
      `- a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+out+out-2`,
      `+ a agent A @0,0 out plan {"frontmatter":{"ripe":{"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}+out+extra`,
      "in the pane",
      "- {Port name: out-2}‹out-2› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ {Port name: extra}‹extra› {Output type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
  ]);
});

it("declares the fields of an output, and keeps one it does not know", async () => {
  await open({ p: flow([node("a", { outputs: [{ name: "spec", port_type: "markdown", frontmatter: { ripe: { type: "banana" as "int", allowed: ["x"] } } }] })]) });
  await select("a");
  // Its fields are there to read: the keyboard goes to none of them.
  expect(screen.getAllByTestId("schema-field-name")).not.toContain(document.activeElement);
  const seen: unknown[] = [within(/banana/)];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  const fields = (id: string) => screen.getAllByTestId(id);
  await step("a field", click("add-schema-field"));
  const chosen = document.activeElement as HTMLInputElement;
  seen.push(chosen === fields("schema-field-name")[1] && chosen.value.slice(chosen.selectionStart!, chosen.selectionEnd!));
  await step("another", click("add-schema-field"));
  await step("named", type(fields("schema-field-name")[1], "verdict"));
  await step("an enum", type(fields("schema-field-type")[1], "enum"));
  await step("half a value", type("allowed-input", "PA").then(() => press("S", {}, at("allowed-input"))));
  await step("a value, Enter", type("allowed-input", " PASS ").then(() => press("Enter", {}, at("allowed-input"))));
  await step("a value, Add", type("allowed-input", "FAIL").then(() => click("add-allowed-btn")));
  await step("the same again", type("allowed-input", "FAIL").then(() => click("add-allowed-btn")));
  await step("nothing", type("allowed-input", " ").then(() => click("add-allowed-btn")));
  await step("a value removed", click(control("button", "Remove PASS")));
  await step("an integer", type(fields("schema-field-type")[1], "int"));
  await step("the unknown one, known", type(fields("schema-field-type")[0], "bool"));
  for (const what of ["first removed", "second removed", "last removed"]) await step(what, click(fields("schema-field-remove")[0]));
  expect(seen).toEqual([
    ["{Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]"],
    [
      "a field",
      `- a agent A @0,0 out spec {"frontmatter":{"ripe":{"allowed":["x"],"type":"banana"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"}},"port_type":"markdown"}`,
      "in the pane",
      "+ {Field name: field}‹field› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
    ],
    "field",
    [
      "another",
      `- a agent A @0,0 out spec {"frontmatter":{"field":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field":{"type":"string"},"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"}},"port_type":"markdown"}`,
      "in the pane",
      "+ {Field name: field_2}‹field_2› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
    ],
    [
      "named",
      `- a agent A @0,0 out spec {"frontmatter":{"field":{"type":"string"},"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"string"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: field}‹field› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
      "+ {Field name: verdict}‹verdict› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
    ],
    [
      "an enum",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"string"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"enum"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: verdict}‹verdict› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
      "+ {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "+ {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
    ],
    [
      "half a value",
      "in the pane",
      "- {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "+ {Allowed value: PA} [<plus> Add value]‹Allowed values›",
    ],
    [
      "a value, Enter",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"enum"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["PASS"],"type":"enum"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Allowed value: PA} [<plus> Add value]‹Allowed values›",
      "+ PASS [<x> Remove PASS]‹Remove PASS› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
    ],
    [
      "a value, Add",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["PASS"],"type":"enum"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}`,
      "in the pane",
      "- PASS [<x> Remove PASS]‹Remove PASS› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "+ PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
    ],
    [
      "the same again",
      "in the pane",
      "- PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: (value)} [<plus> Add value]‹Allowed values›",
      "+ PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: FAIL} [<plus> Add value]‹Allowed values›",
    ],
    [
      "nothing",
      "in the pane",
      "- PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: FAIL} [<plus> Add value]‹Allowed values›",
      "+ PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: } [<plus> Add value]‹Allowed values›",
    ],
    [
      "a value removed",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["PASS","FAIL"],"type":"enum"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["FAIL"],"type":"enum"}},"port_type":"markdown"}`,
      "in the pane",
      "- PASS [<x> Remove PASS]‹Remove PASS› FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: } [<plus> Add value]‹Allowed values›",
      "+ FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: } [<plus> Add value]‹Allowed values›",
    ],
    [
      "an integer",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"allowed":["FAIL"],"type":"enum"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: verdict}‹verdict› {Field type: (enum) | int | string | bool | list} [<x> Delete field]",
      "- FAIL [<x> Remove FAIL]‹Remove FAIL› {Allowed value: } [<plus> Add value]‹Allowed values›",
      "+ {Field name: verdict}‹verdict› {Field type: enum | (int) | string | bool | list} [<x> Delete field]",
    ],
    [
      "the unknown one, known",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"allowed":["x"],"type":"banana"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"type":"bool"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: ripe}‹ripe› {bad Field type: (banana (unknown)) | enum | int | string | bool | list}‹Unknown type: banana› [<x> Delete field]",
      "+ {Field name: ripe}‹ripe› {Field type: enum | int | string | (bool) | list} [<x> Delete field]",
    ],
    [
      "first removed",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"ripe":{"type":"bool"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: ripe}‹ripe› {Field type: enum | int | string | (bool) | list} [<x> Delete field]",
    ],
    [
      "second removed",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"},"verdict":{"type":"int"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"}},"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: verdict}‹verdict› {Field type: enum | (int) | string | bool | list} [<x> Delete field]",
    ],
    [
      "last removed",
      `- a agent A @0,0 out spec {"frontmatter":{"field_2":{"type":"string"}},"port_type":"markdown"}`,
      `+ a agent A @0,0 out spec {"port_type":"markdown"}`,
      "in the pane",
      "- {Field name: field_2}‹field_2› {Field type: enum | int | (string) | bool | list} [<x> Delete field]",
    ],
  ]);
});

it("tells the agent what to put in an output, in a field that folds without moving the page under a click", async () => {
  await open({ p: flow([node("a"), node("sh", { type: "script" })]) });
  await select("a");
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  const row = () => control("button", /expected content$/);
  const field = () => control("textbox", "Expected content");
  const turned = () => document.querySelector(".ei-exp[data-open]") !== null;
  await step("opened", click(row()));
  seen.push([document.activeElement === field(), turned()]);
  await step("typed", type(field(), "First line\nSecond line"));
  await step("Escape", press("Escape", {}, field()));
  seen.push(turned());
  await step("opened again", click(row()));
  const elsewhere = at("add-schema-field");
  fireEvent.mouseDown(elsewhere);
  await settle();
  await step("pressed elsewhere", Promise.resolve());
  elsewhere.addEventListener("click", (e) => (e.stopPropagation(), e.preventDefault()), { once: true, capture: true });
  await step("released there", click(elsewhere));
  await step("opened a third time", click(row()));
  const keeps = (e: Event) => e.preventDefault();
  elsewhere.addEventListener("mousedown", keeps);
  fireEvent.mouseDown(elsewhere);
  elsewhere.removeEventListener("mousedown", keeps);
  await step("a press that leaves the focus there", settle());
  elsewhere.addEventListener("click", (e) => (e.stopPropagation(), e.preventDefault()), { once: true, capture: true });
  await step("released there too", click(elsewhere));
  await step("emptied", type(field(), "   "));
  await select("sh");
  seen.push(within(/Expected/));
  await step("the script itself", type("script-body", "echo hi"));
  // It scrolls past a few lines, and its row is ringed when the keyboard is on it.
  const css = readFileSync(join(import.meta.dirname, "components/inspect.css"), "utf8");
  const rule = (selector: string) => css.slice(css.indexOf(`\n  ${selector} {`)).split("}")[0];
  expect([rule(".ei-exp .d-area"), rule(".ei-exp__trigger:focus-visible")]).toEqual([expect.stringContaining("max-height: 150px"), expect.stringContaining("var(--focus-ring)")]);
  expect(seen).toEqual([
    [
      "opened",
      "in the pane",
      "- [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [open <file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked› {Expected content: ()}‹Esc folds›",
    ],
    [true, true],
    [
      "typed",
      "- a agent A @0,0 out out",
      "+ a agent A @0,0 out out {\"instructions\":\"First line\\nSecond line\"}",
      "in the pane",
      "- [open <file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked› {Expected content: ()}‹Esc folds›",
      "+ [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
    ],
    [
      "Escape",
      "in the pane",
      "- [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
      "+ [<file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked›",
    ],
    false,
    [
      "opened again",
      "in the pane",
      "- [<file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked›",
      "+ [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
    ],
    ["pressed elsewhere"],
    [
      "released there",
      "in the pane",
      "- [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
      "+ [<file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked›",
    ],
    [
      "opened a third time",
      "in the pane",
      "- [<file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked›",
      "+ [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
    ],
    ["a press that leaves the focus there"],
    ["released there too"],
    [
      "emptied",
      "- a agent A @0,0 out out {\"instructions\":\"First line\\nSecond line\"}",
      "+ a agent A @0,0 out out",
      "in the pane",
      "- [open <file-text> Expected content First line Second line <chevron-right> =Edit expected content]‹Guides the agent, never checked› {Expected content: First line⏎Second line}‹Esc folds›",
      "+ [open <file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked› {Expected content: ()}‹Esc folds›",
    ],
    [],
    ["the script itself", "prompt of sh: echo hi", "in the pane", "- {Script: (#!/usr/bin/env bash)}", "+ {Script: echo hi}"],
  ]);
});

it("announces the files a node shows while it works", async () => {
  await open({ p: flow([node("a"), node("sh", { type: "script", live_artifacts: [{ name: "log" }] })]) });
  await select("a");
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect()]));
  const card = (name: string) => `live-artifact-card-${name}`;
  await step("free ones", click(control("switch", "Free live artifacts")));
  await step("a declared one", click("add-live-artifact"));
  const first = tab().pipeline.nodes[0].live_artifacts![0].name;
  await step("another", click("add-live-artifact"));
  const second = tab().pipeline.nodes[0].live_artifacts![1].name;
  await step("images", type("live-artifact-type-select", "image_list").catch(() => type(control("combobox", /type/i, card(second)), "image_list")));
  await step("the name of the other", write(control("textbox", "Port name", card(second)), first, "Enter"));
  await step("a name", write(control("textbox", "Port name", card(second)), "screens", "Enter"));
  await step("removed", click(control("button", "Delete port", card(first))));
  await step("no free ones", click("free-live-artifacts-toggle"));
  await select("sh");
  seen.push(within(/log|live|Expected/i));
  expect(seen).toEqual([
    [
      "free ones",
      "- a agent A @0,0 out out",
      `+ a agent A @0,0 out out {"free_live_artifacts":true}`,
      "in the pane",
      "- [open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "+ [open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
    ],
    [
      "a declared one",
      `- a agent A @0,0 out out {"free_live_artifacts":true}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"}]}`,
      "in the pane",
      "- [open <chevron-down> Live artifacts 0] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "- status! <radio> None declared",
      "+ [open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "+ [open <chevron-down> Toggle live artifact body]",
      "+ {Port name: progress}‹progress› {Live artifact type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    [
      "another",
      `- a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"}]}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"progress-2"}]}`,
      "in the pane",
      "- [open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "+ [open <chevron-down> Live artifacts 2] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "+ [open <chevron-down> Toggle live artifact body]",
      "+ {Port name: progress-2}‹progress-2› {Live artifact type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "+ [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [<plus>field]‹Add a frontmatter field›",
    ],
    [
      "images",
      `- a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"progress-2"}]}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"progress-2","port_type":"image_list"}]}`,
      "in the pane",
      "- {Port name: progress-2}‹progress-2› {Live artifact type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- [<plus>field]‹Add a frontmatter field›",
      "+ {Port name: progress-2}‹progress-2› {Live artifact type: Markdown | Image | (Image List) | HTML | Files} [<trash2> Delete port]",
    ],
    [
      "the name of the other",
      "in the pane",
      "- {Port name: progress-2}‹progress-2› {Live artifact type: Markdown | Image | (Image List) | HTML | Files} [<trash2> Delete port]",
      "+ {bad Port name: progress}‹progress› {Live artifact type: Markdown | Image | (Image List) | HTML | Files} [<trash2> Delete port]",
      `+ alert! <circle-x>"progress" is taken on this node`,
    ],
    [
      "a name",
      `- a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"progress-2","port_type":"image_list"}]}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"screens","port_type":"image_list"}]}`,
      "in the pane",
      "- {bad Port name: progress}‹progress› {Live artifact type: Markdown | Image | (Image List) | HTML | Files} [<trash2> Delete port]",
      `- alert! <circle-x>"progress" is taken on this node`,
      "+ {Port name: screens}‹screens› {Live artifact type: Markdown | Image | (Image List) | HTML | Files} [<trash2> Delete port]",
    ],
    [
      "removed",
      `- a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"progress"},{"name":"screens","port_type":"image_list"}]}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"screens","port_type":"image_list"}]}`,
      "in the pane",
      "- [open <chevron-down> Live artifacts 2] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "- {Port name: progress}‹progress› {Live artifact type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
      "- [<plus>field]‹Add a frontmatter field›",
      "- [open <chevron-down> Toggle live artifact body]",
      "- [<file-text> Expected content <chevron-right> =Add expected content]‹Guides the agent, never checked›",
      "+ [open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
    ],
    [
      "no free ones",
      `- a agent A @0,0 out out {"free_live_artifacts":true,"live_artifacts":[{"name":"screens","port_type":"image_list"}]}`,
      `+ a agent A @0,0 out out {"free_live_artifacts":false,"live_artifacts":[{"name":"screens","port_type":"image_list"}]}`,
      "in the pane",
      "- [open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [on Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "+ [open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
    ],
    [
      "[open <chevron-down> Live artifacts 1] Free‹Free live artifacts: undeclared files in live/, shown during the Run› [ Free live artifacts]‹Free live artifacts: undeclared files in live/, shown during the Run› (About free live artifacts) <info>‹Free live artifacts: undeclared files in live/, shown during the Run› [<plus> Add live artifact]",
      "[open <chevron-down> Toggle live artifact body]",
      "{Port name: log}‹log› {Live artifact type: (Markdown) | Image | Image List | HTML | Files} [<trash2> Delete port]",
    ],
  ]);
});

it("lists what a node reads by the nodes that give it, and cuts one of them", async () => {
  const p = () => flow(
    [node("sec", { outputs: outputs("review") }), node("perf", { outputs: outputs("review", "spec") }), node("impl", { outputs: outputs("diff") }), node("self", { outputs: outputs("in") })],
    ["sec.review>impl.review", "perf.review+spec>impl.review", "self.in>self.in"],
    { loops: [{ id: "again", kind: "bounded", members: ["self"], max_iter: 3 }] },
  );
  await open({ p: p() });
  await select("impl");
  const seen: unknown[] = [within(/←/)];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, seen.push([what, ...effect(), picked()]));
  await step("one of two", click("pooled-input-review-delete-sec"));
  await step("one output of a wire that carries two", click("pooled-input-spec-delete-perf"));
  await step("the last", click("pooled-input-review-delete-perf"));
  await select("self");
  await step("the last of a loop", click("pooled-input-in-delete-self"));
  seen.push(look("destroy-loop-modal"));
  await step("kept", click("destroy-loop-cancel").then(() => settle(300)));
  await click("pooled-input-in-delete-self");
  await step("destroyed", click("destroy-loop-confirm").then(() => settle(300)));
  expect(seen).toEqual([
    [
      "<file-text> review‹review› pooled · 2‹Pooled input: several same-named edges land here as one logical list› ← SEC[<x> Delete input source SEC]‹Delete this input source: removes the incoming edge› , PERF[<x> Delete input source PERF]‹Drop this input: unticks 'review' on the incoming edge›",
      "<file-text> spec‹spec› ← PERF[<x> Delete input source PERF]‹Drop this input: unticks 'spec' on the incoming edge›",
    ],
    [
      "one of two",
      "- sec.review>impl.review",
      "in the pane",
      "- <file-text> review‹review› pooled · 2‹Pooled input: several same-named edges land here as one logical list› ← SEC[<x> Delete input source SEC]‹Delete this input source: removes the incoming edge› , PERF[<x> Delete input source PERF]‹Drop this input: unticks 'review' on the incoming edge›",
      "+ <file-text> review‹review› ← PERF[<x> Delete input source PERF]‹Drop this input: unticks 'review' on the incoming edge›",
      "node impl",
    ],
    [
      "one output of a wire that carries two",
      "- perf.review+spec>impl.review",
      "+ perf.review>impl.review",
      "in the pane",
      "- [open <chevron-down> Inputs 2]",
      "- <file-text> review‹review› ← PERF[<x> Delete input source PERF]‹Drop this input: unticks 'review' on the incoming edge›",
      "- <file-text> spec‹spec› ← PERF[<x> Delete input source PERF]‹Drop this input: unticks 'spec' on the incoming edge›",
      "+ [open <chevron-down> Inputs 1]",
      "+ <file-text> review‹review› ← PERF[<x> Delete input source PERF]‹Delete this input source: removes the incoming edge›",
      "node impl",
    ],
    [
      "the last",
      "- perf.review>impl.review",
      "in the pane",
      "- [open <chevron-down> Inputs 1]",
      "- <file-text> review‹review› ← PERF[<x> Delete input source PERF]‹Delete this input source: removes the incoming edge›",
      "+ [open <chevron-down> Inputs 0]",
      "+ status! <inbox> Not wired",
      "+ ‹Wire an output into this node to create one›",
      "node impl",
    ],
    [
      "the last of a loop",
      "in the pane",
      "+ Destroy this loop?‹Destroy this loop?›",
      "+ [100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
      "+ Its bound and iteration state go",
      "+ again",
      "+ [Cancel] [Delete edge & destroy loop]",
      "node self",
    ],
    [
      "Destroy this loop?‹Destroy this loop?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Its bound and iteration state go",
      "again",
      "[Cancel] [Delete edge & destroy loop]",
    ],
    [
      "kept",
      "in the pane",
      "- Destroy this loop?‹Destroy this loop?›",
      "- [100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
      "- Its bound and iteration state go",
      "- again",
      "- [Cancel] [Delete edge & destroy loop]",
      "node self",
    ],
    [
      "destroyed",
      "- self.in>self.in",
      `- loop again bounded self {"max_iter":3}`,
      "in the pane",
      "- [open <chevron-down> Inputs 1]",
      "- <file-text> in‹in› ← SELF[<x> Delete input source SELF]‹Delete this input source: removes the incoming edge›",
      "+ [open <chevron-down> Inputs 0]",
      "+ status! <inbox> Not wired",
      "+ ‹Wire an output into this node to create one›",
      "node self",
    ],
  ]);
});

it("keeps a node in the library, says when they part, and brings one back to the other", async () => {
  await open({ p: { pipeline: flow([node("a", { interactive: true, isolated_worktree: true, on_demand: true, harnesses: { claude: { model: "opus", effort: "high" } }, outputs: [{ name: "out", instructions: "Short." }, { name: "empty", instructions: "  " }] }), node("plain", { inputs: [{ name: "brief", port_type: "image_list" }], outputs: [{ name: "out", port_type: "image_list" }] })]), prompts: { a: "Do it." } } });
  await select("a");
  const star = () => look(document.querySelector("[data-testid=pane] .ei-bar")!);
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, star(), daemon.sent(), ...effect()]));
  await select("plain");
  await step("a plain one kept", click(control("button", /Save to library/)));
  await select("a");
  await step("kept", click(control("button", /Save to library/)));
  await step("changed since", type("node-prompt-input", "Do it well."));
  await click(control("button", /library/));
  seen.push(look(document.querySelector("[role=menu]")!));
  await step("taken back from the library", click(control("menuitem", "Reset from library")));
  await type("node-prompt-input", "Do it better.");
  await click("workspace-shared");
  await click(control("button", /library/));
  await step("the library brought to it", click(control("menuitem", "Update library entry")));
  // Whatever was changed on the node, « Reset » brings all of it back.
  await act(async () => store().updateNode("a", { isolated_worktree: true, interactive: false, on_demand: false, free_live_artifacts: true, live_artifacts: [{ name: "log", live_artifact_type: "html" }] as never, model: null, effort: null, outputs: [], inputs: [{ name: "brief" }] }));
  await settle(300);
  await click(control("button", /library/));
  await click(control("menuitem", "Reset from library"));
  await settle(300);
  expect([effect(), daemon.sent()]).toEqual([[], ["POST /library/A/instantiate"]]);
  await click(control("button", /library/));
  seen.push(look(document.querySelector("[role=menu]")!));
  await step("removed", click(control("menuitem", "Remove from library")));
  daemon.on("POST /library", refuse("The library is read only."));
  await step("refused", click(control("button", /Save to library/)));
  seen.push(toasts());
  expect(seen).toEqual([
    [
      "a plain one kept",
      ["<bot: Agent> PLAIN‹PLAIN› plain [<star> In your library — synced]‹In your library — synced›"],
      [
        `POST /library {"name":"PLAIN","type":"agent","inputs":[{"name":"brief","port_type":"image_list"}],"outputs":[{"name":"out","port_type":"image_list"}],"interactive":false,"model":null,"effort":null,"isolated_worktree":false,"on_demand":false,"live_artifacts":[],"free_live_artifacts":false,"prompt":""}`,
      ],
      "in the pane",
      "- <bot: Agent> PLAIN‹PLAIN› plain [<star> Save to library]‹Save to library›",
      "+ <bot: Agent> PLAIN‹PLAIN› plain [<star> In your library — synced]‹In your library — synced›",
    ],
    [
      "kept",
      ["<bot: Agent> A‹A› a [<star> In your library — out of sync]‹In your library — out of sync›"],
      [
        `POST /library {"name":"A","type":"agent","inputs":[],"outputs":[{"name":"out","instructions":"Short."},{"name":"empty"}],"interactive":true,"model":"opus","effort":"high","isolated_worktree":true,"on_demand":true,"live_artifacts":[],"free_live_artifacts":false,"prompt":"Do it."}`,
      ],
      "in the pane",
      "- <bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
      "+ <bot: Agent> A‹A› a [<star> In your library — out of sync]‹In your library — out of sync›",
    ],
    [
      "changed since",
      ["<bot: Agent> A‹A› a [<star> In your library — out of sync]‹In your library — out of sync›"],
      [],
      "prompt of a: Do it well.",
      "in the pane",
      "- {Prompt: Do it.}‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ {Prompt: Do it well.}‹/ inserts a skill; one this node does not receive joins its skills›",
    ],
    ["[Update library entry]", "[Reset from library]", "---", "[Remove from library]"],
    [
      "taken back from the library",
      ["<bot: Agent> A‹A› a [<star> In your library — synced]‹In your library — synced›"],
      ["POST /library/A/instantiate"],
      `- a agent A @0,0 out out {"instructions":"Short."}+empty {"instructions":"  "} interactive {"effort":"high","harnesses":{"claude":{"effort":"high","model":"opus"}},"isolated_worktree":true,"model":"opus","on_demand":true}`,
      `+ a agent A @0,0 out out {"instructions":"Short."}+empty interactive {"effort":"high","free_live_artifacts":false,"harnesses":{"claude":{"effort":"high","model":"opus"}},"isolated_worktree":true,"live_artifacts":[],"model":"opus","on_demand":true}`,
      "prompt of a: Do it.",
      "in the pane",
      "- <bot: Agent> A‹A› a [<star> In your library — out of sync]‹In your library — out of sync›",
      "- {Prompt: Do it well.}‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ <bot: Agent> A‹A› a [<star> In your library — synced]‹In your library — synced›",
      "+ {Prompt: Do it.}‹/ inserts a skill; one this node does not receive joins its skills›",
    ],
    [
      "the library brought to it",
      ["<bot: Agent> A‹A› a [<star> In your library — synced]‹In your library — synced›"],
      [
        `POST /library {"name":"A","type":"agent","inputs":[],"outputs":[{"name":"out","instructions":"Short."},{"name":"empty"}],"interactive":true,"model":"opus","effort":"high","isolated_worktree":false,"on_demand":true,"live_artifacts":[],"free_live_artifacts":false,"prompt":"Do it better."}`,
      ],
      `- a agent A @0,0 out out {"instructions":"Short."}+empty interactive {"effort":"high","free_live_artifacts":false,"harnesses":{"claude":{"effort":"high","model":"opus"}},"isolated_worktree":true,"live_artifacts":[],"model":"opus","on_demand":true}`,
      `+ a agent A @0,0 out out {"instructions":"Short."}+empty interactive {"effort":"high","free_live_artifacts":false,"harnesses":{"claude":{"effort":"high","model":"opus"}},"isolated_worktree":false,"live_artifacts":[],"model":"opus","on_demand":true}`,
      "prompt of a: Do it better.",
      "in the pane",
      "- (Worktree) [on Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [Shared]‹Run worktree: shared with the whole Run›",
      "- .pdo/runs/<run>/nodes/a/iter-<n>‹.pdo/runs/<run>/nodes/a/iter-<n>›",
      "- [Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "- [<chevron-right>] none",
      "- {Prompt: Do it.}‹/ inserts a skill; one this node does not receive joins its skills›",
      "+ (Worktree) [Isolated]‹Isolated worktree: a sub-worktree of the Node's own› [on Shared]‹Run worktree: shared with the whole Run›",
      "+ .pdo/runs/<run>/worktree‹.pdo/runs/<run>/worktree›",
      "+ {Prompt: Do it better.}‹/ inserts a skill; one this node does not receive joins its skills›",
    ],
    ["[Remove from library]"],
    [
      "removed",
      ["<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›"],
      ["DELETE /library/A"],
      "in the pane",
      "- <bot: Agent> A‹A› a [<star> In your library — synced]‹In your library — synced›",
      "+ <bot: Agent> A‹A› a [<star> Save to library]‹Save to library›",
    ],
    [
      "refused",
      ["<bot: Agent> A‹A› a [<star> Save to library]‹Save to library›"],
      [
        `POST /library {"name":"A","type":"agent","inputs":[],"outputs":[{"name":"out","instructions":"Short."},{"name":"empty"}],"interactive":true,"model":"opus","effort":"high","isolated_worktree":false,"on_demand":true,"live_artifacts":[],"free_live_artifacts":false,"prompt":"Do it better."}`,
      ],
    ],
    [
      "<circle-alert> Saving node to library failed: The library is read only.‹Saving node to library failed: The library is read only.› [<x> Dismiss]‹Dismiss›",
    ],
  ]);
});

it("gives an interactive node a page to start from", async () => {
  await open({ p: flow([node("a", { interactive: true, skills: [{ id: "pdo-interactive", name: "pdo-interactive" }] })]) });
  await select("a");
  const page = (name: string, size = 20) => new File(["x".repeat(size)], name, { type: "text/html" });
  const seen: unknown[] = [];
  const step = async (what: string, gesture: Promise<unknown>) => (await gesture, await settle(300), seen.push([what, daemon.sent(), ...effect()]));
  const answer = (file: string) => ({ file, sha256: "b".repeat(64), size: 51428 });
  const chooser = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
  await click(control("button", "Template"));
  expect(chooser).toHaveBeenCalledTimes(1);
  chooser.mockRestore();
  await step("too heavy", give("node-template-file", page("big.html", 1024 * 1024 + 1)));
  daemon.on("POST /pipelines/p/templates", new Refusal(422, { error: "template_not_html", message: "notes.txt is not an HTML file." }));
  await step("refused", give("node-template-file", page("notes.txt")));
  await step("dismissed", click(control("button", "Dismiss", "node-template-refusal")));
  daemon.on("POST /pipelines/p/templates", new Refusal(500, { error: "io", message: "No space left." }));
  await step("a daemon out of room", give("node-template-file", page("notes.txt")).then(() => void seen.push(toasts())));
  daemon.on("POST /pipelines/p/templates", answer("grilling.html"));
  await step("taken", give("node-template-file", page("grilling.html")));
  await step("its prompt, opened", click(control("button", /template usage prompt/i)));
  await step("typed", type(control("textbox", "Template usage prompt"), "Start from it."));
  await step("folded", press("Escape", {}, control("textbox", "Template usage prompt")));
  daemon.on("POST /pipelines/p/templates", answer("v2.html"));
  await step("replaced", give("node-template-file", page("v2.html")));
  await step("not interactive", click("node-interactive-toggle"));
  await step("interactive again", click("node-interactive-toggle"));
  await click("node-template-menu");
  seen.push(look(document.querySelector("[role=menu]")!));
  daemon.on(`GET /pipelines/p/templates/${"b".repeat(64)}`, () => new Response("<html>"));
  const taken: string[] = [];
  URL.createObjectURL = () => "blob:page";
  URL.revokeObjectURL = () => {};
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    taken.push(`${this.download} ${this.getAttribute("href")}`);
  });
  await step("downloaded", click(control("menuitem", "Download")));
  anchor.mockRestore();
  seen.push(taken);
  await click("node-template-menu");
  await step("removed", click(control("menuitem", "Remove")));
  expect(seen).toEqual([
    ["too heavy", [], "in the pane", "+ alert! <triangle-alert> Not taken: big.html weighs 1025 KB, more than the 1 MB a template may weigh. [Dismiss]"],
    [
      "refused",
      [`POST /pipelines/p/templates {"file":"notes.txt"}`],
      "in the pane",
      "- alert! <triangle-alert> Not taken: big.html weighs 1025 KB, more than the 1 MB a template may weigh. [Dismiss]",
      "+ alert! <triangle-alert> Not taken: notes.txt is not an HTML file. [Dismiss]",
    ],
    ["dismissed", [], "in the pane", "- alert! <triangle-alert> Not taken: notes.txt is not an HTML file. [Dismiss]"],
    ["<circle-alert> Uploading template failed: No space left.‹Uploading template failed: No space left.› [<x> Dismiss]‹Dismiss›"],
    ["a daemon out of room", [`POST /pipelines/p/templates {"file":"notes.txt"}`]],
    [
      "taken",
      [`POST /pipelines/p/templates {"file":"grilling.html"}`],
      `- a agent A @0,0 out out interactive {"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out interactive {"interface_template":{"file":"grilling.html","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- [on Interactive]‹Interactive› [<upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›",
      "+ [on Interactive]‹Interactive› <panels-top-left> grilling.html 50 KB‹Interface template: grilling.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
      "+ [<panels-top-left> Template usage prompt <chevron-right> =Add template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
    ],
    [
      "its prompt, opened",
      [],
      "in the pane",
      "- [<panels-top-left> Template usage prompt <chevron-right> =Add template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
      "+ [open <panels-top-left> Template usage prompt <chevron-right> =Add template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text› {Template usage prompt: ()}‹Esc folds›",
    ],
    [
      "typed",
      [],
      `- a agent A @0,0 out out interactive {"interface_template":{"file":"grilling.html","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out interactive {"interface_template":{"file":"grilling.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- [open <panels-top-left> Template usage prompt <chevron-right> =Add template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text› {Template usage prompt: ()}‹Esc folds›",
      "- <lock> Added at launch /pdo-interactive‹Added at launch (Interactive)›",
      "+ [open <panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text› {Template usage prompt: Start from it.}‹Esc folds›",
      "+ <lock> Added at launch /pdo-interactive + Template usage prompt‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›‹Added at launch (Interactive)›",
    ],
    [
      "folded",
      [],
      "in the pane",
      "- [open <panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text› {Template usage prompt: Start from it.}‹Esc folds›",
      "+ [<panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
    ],
    [
      "replaced",
      [`POST /pipelines/p/templates {"file":"v2.html"}`],
      `- a agent A @0,0 out out interactive {"interface_template":{"file":"grilling.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out interactive {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- [on Interactive]‹Interactive› <panels-top-left> grilling.html 50 KB‹Interface template: grilling.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
      "+ [on Interactive]‹Interactive› <panels-top-left> v2.html 50 KB‹Interface template: v2.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
    ],
    [
      "not interactive",
      [],
      `- a agent A @0,0 out out interactive {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428}}`,
      "in the pane",
      "- [on Interactive]‹Interactive› <panels-top-left> v2.html 50 KB‹Interface template: v2.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
      "- [<panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
      "- [<sparkles> Skills 1 active skill <chevron-down>]",
      "- <lock> Added at launch /pdo-interactive + Template usage prompt‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›‹Added at launch (Interactive)›",
      "+ [ Interactive]‹Interactive›",
      "+ [<sparkles> Skills No skill <chevron-down>]",
    ],
    [
      "interactive again",
      [],
      `- a agent A @0,0 out out {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428}}`,
      `+ a agent A @0,0 out out interactive {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- [ Interactive]‹Interactive›",
      "- [<sparkles> Skills No skill <chevron-down>]",
      "+ [on Interactive]‹Interactive› <panels-top-left> v2.html 50 KB‹Interface template: v2.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
      "+ [<panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
      "+ [<sparkles> Skills 1 active skill <chevron-down>]",
      "+ <lock> Added at launch /pdo-interactive + Template usage prompt‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›‹Added at launch (Interactive)›",
    ],
    ["[Replace…]", "[Download]", "---", "[Remove]"],
    ["downloaded", []],
    ["v2.html blob:page"],
    [
      "removed",
      [],
      `- a agent A @0,0 out out interactive {"interface_template":{"file":"v2.html","prompt":"Start from it.","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","size":51428},"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      `+ a agent A @0,0 out out interactive {"skills":[{"id":"pdo-interactive","name":"pdo-interactive"}]}`,
      "in the pane",
      "- [on Interactive]‹Interactive› <panels-top-left> v2.html 50 KB‹Interface template: v2.html, 50 KB› [<ellipsis> Template of this node]‹Template of this node›",
      "- [<panels-top-left> Template usage prompt Start from it. <chevron-right> =Edit template usage prompt]‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›",
      "- <lock> Added at launch /pdo-interactive + Template usage prompt‹Tells the agent what to do with the template: added under the prompt at launch when it holds text›‹Added at launch (Interactive)›",
      "+ [on Interactive]‹Interactive› [<upload>Template]‹Attach an HTML page: the agent starts from it to write its own page›",
      "+ <lock> Added at launch /pdo-interactive‹Added at launch (Interactive)›",
    ],
  ]);
});
