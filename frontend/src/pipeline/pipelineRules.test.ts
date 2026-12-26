import { describe, expect, it } from "vitest";
import { DEFAULT_APPEARANCE, ELEMENT_DEFAULTS, isVisible, withElement } from "../lib/appearance";
import type { ActiveSkill } from "../shared/generated/ActiveSkill";
import type { AgentChoice } from "../shared/generated/AgentChoice";
import type { DraftParticipant } from "../shared/generated/DraftParticipant";
import type { LoopRegion } from "../shared/generated/LoopRegion";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { PipelineValidation } from "../shared/generated/PipelineValidation";
import type { RunState } from "../shared/generated/RunState";
import { end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import type { CanvasMenu } from "./components/CanvasContextMenu";
import { formatWhenPill } from "./components/editEdgeDerivation";
import { canvasMenuExtensions } from "./model/canvasMenuExtensions";
import { describeChange } from "./model/draftChange";
import { diffText, elementKey, shiftCaret, type Json } from "./model/draftDelta";
import { orderedLike } from "./model/draftForm";
import { fieldsLabel, myActor, writerName } from "./model/draftNotice";
import { libraryPortToPortDef, type LibraryPort } from "./model/library";
import { regionLapText, regionMaxIter, regionMaxIterText } from "./model/loopRegionLap";
import { newNodeName } from "./model/newNodeName";
import { nodeAgentLabel } from "./model/nodeAgent";
import { nodeTierSkills } from "./model/nodeTierSkills";
import { nodeTypeGlyph } from "./model/nodeTypeGlyph";
import type { EditorPipelineDef } from "./model/pipeline";
import { PIPELINE_ROW, hasSecondLine, isSecondLineElement } from "./model/pipelineRowElements";
import * as offer from "./model/pipelineValidation";
import { firstName, others, participantName } from "./model/presence";
import { RUN_CARD, runCardHeight, runCardSize } from "./model/runCardElements";
import * as caps from "./model/runCostCaps";
import { defaultPrimary, existingStarters, setUpHold } from "./model/starterPipelines";
import * as versions from "./model/versions";
import { INITIAL_DRAFT_STATE } from "./store/draftSession";
import type { OpenPipeline } from "./store/editState";

/**
 * The pure rules of the pipelines, one table each: a row is `[what goes in, what comes out]`,
 * and the whole table is compared at once, so a broken rule prints every row it gets wrong.
 */
function table<I, O>(rule: (input: I) => O, rows: [I, O][]) {
  expect(rows.map(([input]) => [input, rule(input)])).toEqual(rows);
}

const entry = (id: string, over: Partial<PipelineListEntry> = {}): PipelineListEntry => ({
  id, name: id, scope: "instance", path: "", node_count: 2, modified: null, variables: {}, prompt_required: true, validation: { kind: "all" }, ...over,
});

describe("the words of a node", () => {
  it("numbers a new one past the names already on the canvas (CORE-227)", () => {
    table(([base, taken]) => newNodeName(base, taken), [
      [["implementer", ["start", "end"]], "implementer"],
      [["implementer", ["implementer"]], "implementer-2"],
      [["implementer", ["implementer", "implementer-2"]], "implementer-3"],
      [["script", ["script", "script-3"]], "script-2"],
    ] as [[string, string[]], string][]);
  });

  it("names what runs it", () => {
    const profiles = [
      { id: "p1", name: "Reviewer", harness: "claude", model: "anthropic/opus", effort: "high" },
      { id: "p2", name: "Plain", harness: "codex" },
    ];
    const named = (id: string) => (id === "gone" ? "Reviewer fast" : id);
    type Row = [type: "agent" | "script", choice: AgentChoice | null | undefined, frozen?: string, nameOf?: typeof named];
    table(
      ([type, agent_choice, frozen, nameOf]: Row) => {
        const { short, title, harness } = nodeAgentLabel({ type, agent_choice }, profiles, frozen, nameOf);
        return [short, title, harness].join(" | ");
      },
      [
        [["script", undefined], "bash | Script · bash | "],
        [["script", { mode: "custom", harness: "claude" }, "claude"], "bash | Script · bash | "],
        [["agent", { mode: "custom", harness: "claude", model: "sonnet", effort: "medium" }], "sonnet | claude · sonnet · medium | claude"],
        [["agent", { mode: "custom", harness: "codex" }], "codex | codex | codex"],
        [["agent", { mode: "custom", harness: "claude", model: "sonnet" }, "copilot"], "sonnet | claude · sonnet | copilot"],
        [["agent", { mode: "profile", profile_id: "p1" }], "opus | Reviewer · claude · anthropic/opus · high | claude"],
        [["agent", { mode: "profile", profile_id: "p1" }, "copilot"], "opus | Reviewer · claude · anthropic/opus · high | copilot"],
        [["agent", { mode: "profile", profile_id: "p2" }], "Plain | Plain · codex | codex"],
        [["agent", { mode: "profile", profile_id: "gone" }], "profile | Missing profile gone | "],
        [["agent", { mode: "profile", profile_id: "gone" }, "claude", named], "profile | Missing profile Reviewer fast | claude"],
        [["agent", undefined, "claude"], "claude | claude | claude"],
        [["agent", { mode: "inherit" }], "inherit | Inherits the run agent | "],
        [["agent", null], "inherit | Inherits the run agent | "],
      ],
    );
  });

  it("gives its type a name and an icon", () => {
    const icon = ([type, interactive, orchestrator]: [Parameters<typeof nodeTypeGlyph>[0], boolean?, boolean?]) => {
      const { icon: Icon, label } = nodeTypeGlyph(type, interactive, orchestrator);
      return `${label} ${Icon.displayName}`;
    };
    table(icon, [
      [["agent"], "Agent Bot"],
      [["agent", true], "Interactive agent UserRound"],
      [["agent", true, true], "Orchestrator Network"],
      [["script", true, true], "Script SquareTerminal"],
    ]);
  });

  it("carries the skills of its own tier: the ones it started with, else the ones it asks for", () => {
    const [drafter, review] = [{ id: "test/drafter", name: "drafter" }, { id: "review", name: "review" }];
    const frozen: ActiveSkill[] = [
      { id: "pdo", name: "pdo", tiers: ["instance"] },
      { id: "team", name: "team", tiers: ["project", "run"] },
      { id: "test/drafter", name: "drafter (renamed)", tiers: ["instance", "node"] },
    ];
    type Row = Parameters<typeof nodeTierSkills>;
    table((row: Row) => nodeTierSkills(...row).map((s) => Object.values(s).join(" ")), [
      [[[{ ...drafter, tiers: [] } as never, review], undefined], ["test/drafter drafter", "review review"]],
      [[undefined, undefined], []],
      [[[drafter], null], ["test/drafter drafter"]],
      [[[review], frozen], ["test/drafter drafter (renamed)"]],
      [[[drafter], frozen.slice(0, 2)], []],
    ]);
  });

  it("takes from the library only what a port says", () => {
    const bare = { name: "out", port_type: undefined, frontmatter: null, when: null, instructions: "  " } as LibraryPort;
    const full = { name: "out", port_type: "json", frontmatter: { ok: { type: "bool" } }, when: { ok: true }, instructions: "Say why. " } as never as LibraryPort;
    table(libraryPortToPortDef, [[bare, { name: "out" }], [full, full as never]]);
  });
});

describe("the words of a change", () => {
  const p = (nodes: ReturnType<typeof node>[], over: Partial<EditorPipelineDef> = {}) => flow(nodes, [], over);
  const ab = (over: object = {}) => p([node("a"), node("b")], { edges: [wire("a.out>b.in", over)] });
  const looped = (...loops: object[]) => p([], { loops: loops as never });
  const noted = (...notes: object[]) => p([], { notes: notes as never });

  it("names what a gesture did, for Undo", () => {
    const rows: [string | null, EditorPipelineDef, EditorPipelineDef][] = [
      ["add node B", p([node("a")]), p([node("a"), node("b")])],
      ["add 2 nodes", p([node("a")]), p([node("a"), node("b"), node("c")])],
      ["delete node a", p([node("a", { name: "" })]), p([])],
      ["delete 2 nodes", p([node("a"), node("b")]), p([])],
      ["move A", p([node("a")]), p([node("a", { view: { x: 1, y: 2 } })])],
      ["move 2 nodes", p([node("a"), node("b")]), p([node("a", { view: { x: 1, y: 2 } }), node("b", { view: { x: 1, y: 2 } })])],
      ["rename A to Designer", p([node("a")]), p([node("a", { name: "Designer" })])],
      ["edit interactive of A", p([node("a")]), p([node("a", { interactive: true })])],
      ["edit on_demand of A", p([node("a")]), p([node("a", { on_demand: true })])],
      ["edit on_demand of A", p([node("a", { on_demand: true })]), p([node("a")])],
      ["add output notes", p([node("a")]), p([node("a", { outputs: outputs("out", "notes") })])],
      ["delete output notes", p([node("a", { outputs: outputs("notes", "out") })]), p([node("a")])],
      ["rename output spec", p([node("a")]), p([node("a", { outputs: outputs("spec") })])],
      ["edit output out", p([node("a")]), p([node("a", { outputs: [{ name: "out", instructions: "Why." }] as never })])],
      ["add input data", p([node("a")]), p([node("a", { inputs: outputs("data") })])],
      ["rename input data", p([node("a", { inputs: outputs("in") })]), p([node("a", { inputs: outputs("data") })])],
      ["add edge", p([node("a"), node("b")]), ab()],
      ["delete edge", ab(), p([node("a"), node("b")])],
      ["reshape edge", ab(), ab({ mode: "manual", waypoints: [{ x: 10, y: 20 }] })],
      ["reshape edge", ab(), ab({ source_anchor: { side: "top" } })],
      ["move edge label", ab(), ab({ condition_label_pos: { x: 5, y: 5 } })],
      ["edit edge", ab(), ab({ when: { ok: true } })],
      ["edit edge", ab(), ab({ when: { ok: true }, mode: "manual" })],
      ["add note", p([]), noted({ id: "n1", content: "" })],
      ["edit note", noted({ id: "n1", content: "" }), noted({ id: "n1", content: "x" })],
      ["delete note", noted({ id: "n1", content: "" }), noted()],
      ["add loop", p([]), looped({ id: "l", max_iter: 3 })],
      ["edit loop", looped({ id: "l", max_iter: 3 }), looped({ id: "l", max_iter: 4 })],
      ["delete loop", looped({ id: "l", max_iter: 3 }), p([])],
      ["edit pipeline name", p([]), p([], { name: "q" })],
      // The same point written again while a segment is dragged has no words of its own.
      [null, ab({ waypoints: [{ x: 1, y: 2 }] }), ab({ waypoints: [{ y: 2, x: 1 }] })],
    ];
    expect(rows.map(([, before, after]) => describeChange(before, after))).toEqual(rows.map(([words]) => words));
  });

  it("names a few fields and counts the others", () => {
    table(fieldsLabel, [[[], ""], [["prompt of a"], "prompt of a"], [["a", "b"], "a and b"], [["a", "b", "c", "d"], "a, b, c and d"], [["a", "b", "c", "d", "e", "f"], "a, b, c, d and 2 more"]]);
  });

  it("knows a node by its id whatever else changes, and what has none by all it says", () => {
    const [a, renamed, b, edge, other] = ([{ id: "a", name: "A" }, { name: "B", id: "a" }, { id: "b", name: "A" }, { source: "a", target: "b" }, { source: "a", target: "c" }] as Json[]).map((element) => elementKey(element));
    expect([a === renamed, a === b, edge === other, elementKey({ target: "b", source: "a" }) === edge]).toEqual([true, false, false, true]);
  });

  it("replaces only what changed in a text, a whole character at a time, and leaves the caret in its place", () => {
    table(([a, b]) => diffText(a, b), [
      [["abc", "abc"], null],
      [["Keep it short", "Keep it very short"], { index: 8, remove: 0, insert: "very " }],
      [["aaa", "aa"], { index: 2, remove: 1, insert: "" }],
      [["😀", "😁"], { index: 0, remove: 2, insert: "😁" }],
      [["", "x"], { index: 0, remove: 0, insert: "x" }],
    ] as [[string, string], ReturnType<typeof diffText>][]);
    table(([caret, before, after]) => shiftCaret(caret, before, after), [
      [[5, "hello world", "hey hello world"], 9],
      [[2, "hello world", "hello big world"], 2],
      [[8, "hello world", "hello"], 5],
      [[3, "same", "same"], 3],
    ] as [[number, string, string], number][]);
  });

  it("keeps the keys of the file in their order, an element found by its id, the new keys last", () => {
    const shown: Json = { name: "p", nodes: [{ id: "a", view: { x: 1, y: 2 } }], edges: [{ source: { node: "a", port: "out" }, target: { node: "b", port: "in" } }], gone: 1 };
    const draft: Json = {
      zeta: null,
      edges: [{ target: { port: "in", node: "b" }, source: { port: "out", node: "a" } }, { target: 1, source: 2 }],
      nodes: [{ id: "c", view: { y: 5, x: 4 } }, { view: { y: 3, x: 2 }, name: "A", id: "a" }],
      alpha: [2, 1],
      name: "p",
    };
    expect(JSON.stringify(orderedLike(draft, shown))).toBe(`{"name":"p","nodes":[{"id":"c","view":{"x":4,"y":5}},{"id":"a","view":{"x":2,"y":3},"name":"A"}],"edges":[{"source":{"node":"a","port":"out"},"target":{"node":"b","port":"in"}},{"source":2,"target":1}],"alpha":[2,1],"zeta":null}`);
    expect(Object.keys(orderedLike(draft, undefined) as object)).toEqual(["alpha", "edges", "name", "nodes", "zeta"]);
  });
});

describe("the people in a draft", () => {
  const person = (connection: string, over: Partial<DraftParticipant> = {}): DraftParticipant => ({ connection, actor: { kind: "local_operator" }, display: null, can_write: true, assistant: false, selection: null, typing: null, ...over });
  const alice = { kind: "identified", namespace: "t", id: "alice" } as const;

  it("are named by their extension, else by the core; an agent by whom it works for", () => {
    table((who: DraftParticipant) => [participantName(who), firstName(who)], [
      [person("2", { actor: alice }), ["alice (t)", "alice"]],
      [person("3", { actor: alice, display: { name: "Alice Martin" } as never }), ["Alice Martin", "Alice"]],
      [person("4", { actor: alice, display: { name: "Alice Martin" } as never, assistant: true }), ["Alice Martin's agent", "Agent"]],
    ]);
    expect(participantName(person("1"))).toBe("Local operator");
    const all = [person("1"), person("2", { actor: alice })];
    expect([others(all, "1").map((o) => o.connection), others(all, null).length, myActor(all, "2"), myActor(all, "5")]).toEqual([["2"], 2, alice, null]);
  });

  it("sign what they wrote from the command line, « You » for one's own", () => {
    const notice = { kind: "command_line" as const, actor: alice, display: null, fields: [] };
    expect([writerName(notice, alice), writerName(notice, null), writerName({ ...notice, display: { name: "Alice" } as never }, { kind: "local_operator" })]).toEqual(["You", "alice (t)", "Alice"]);
  });
});

describe("the versions of a pipeline", () => {
  it("go by their number, and their title when it has one", () => {
    table(versions.versionLabel, [[{ number: 7, title: "Add reviewer loop " }, "v7 · Add reviewer loop"], [{ number: 7, title: "v7" }, "v7"], [{ number: 7, title: " " }, "v7"], [{ number: 7, title: "v8" }, "v7 · v8"]]);
    table(versions.changesLabel, [[0, "0 changes"], [1, "1 change"], [3, "3 changes"]]);
    table(versions.savedOn, [["2026-10-14T09:00:00", "Oct 14"], ["yesterday", ""]]);
    const list = [entry("flow"), entry("ship", { version: { number: 8, title: "external edit" } })];
    table((id: string) => versions.lastVersionOf(list, id), [["flow", { number: 1, title: "v1" }], ["ship", { number: 8, title: "external edit" }], ["nowhere", { number: 1, title: "v1" }]]);
  });

  it("are asked about at a launch only when the draft of an open tab has changes", () => {
    const tab = (changes: number, over: Partial<OpenPipeline> = {}): OpenPipeline => ({
      id: "flow", scope: "instance", pipeline: flow([], [], { name: "Flow" }), prompts: {}, diagnostics: [], dirty: false, externalDirty: false, draft: { ...INITIAL_DRAFT_STATE, changes }, ...over,
    });
    const list = [entry("flow", { version: { number: 8, title: "external edit" } })];
    const asked = (...tabs: OpenPipeline[]) => versions.draftLaunch("flow", tabs, list);
    expect(asked(tab(2, { id: "other" }), tab(3))).toEqual({ tabId: "flow", pipelineName: "Flow", changes: 3, next: 9, last: { number: 8, title: "external edit" } });
    expect([asked(), asked(tab(0)), asked(tab(2, { draft: undefined })), asked(tab(2, { runId: "r1" })), asked(tab(2, { version: { number: 1 } as never }))]).toEqual([null, null, null, null, null]);
  });
});

describe("the pipelines a Project is offered", () => {
  const only = (...project_ids: string[]): PipelineValidation => ({ kind: "projects", project_ids });
  const all = (...project_ids: string[]): PipelineValidation => ({ kind: "all", project_ids });
  const none: PipelineValidation = { kind: "none" };
  const projects = [{ id: "a", name: "Alpha", members: ["/repos/front", "/repos/back"] }, { id: "b", name: "Bravo", members: ["/repos/other"] }];
  const list = [["g1", { kind: "all" }], ["first", all("a")], ["old", undefined], ["t1", none], ["pa", only("a")], ["pb", only("b")], ["pab", only("b", "a")]].map(([id, validation]) => entry(id as string, { validation: validation as never }));

  it("are its own first, then everyone's, the test ones apart", () => {
    const sorted = (project: string | null) => {
      const sections = offer.pipelineSections(list, project);
      return [...Object.entries(sections).map(([name, found]) => `${name}: ${(found as PipelineListEntry[]).map((p) => p.id).join(" ")}`), `picked: ${offer.defaultPipeline(sections)?.id}`, `offered: ${list.filter((p) => offer.isOffered(p, project)).map((p) => p.id).join(" ")}`];
    };
    table(sorted, [["a", ["project: first pa pab", "global: g1 old", "test: t1", "picked: first", "offered: g1 first old t1 pa pab"]], ["b", ["project: pb pab", "global: g1 first old", "test: t1", "picked: pb", "offered: g1 first old t1 pb pab"]], [null, ["project: ", "global: g1 first old", "test: t1", "picked: g1", "offered: g1 first old t1"]]]);
    expect(offer.defaultPipeline(offer.pipelineSections([entry("t1", { validation: none })], "a"))).toBeUndefined();
    expect([offer.validationOf(undefined), offer.validationOf(entry("t", { validation: none }))]).toEqual([{ kind: "all" }, none]);
  });

  it("say whom they are for, without the Projects one may not see", () => {
    table((v: PipelineValidation) => {
      const summary = offer.validationSummary(v, projects);
      return [summary.all, summary.count, offer.validationTooltip(summary)];
    }, [
      [{ kind: "all" }, [true, 0, "Validated for all projects (current and future)"]],
      [all("a", "zz"), [true, 0, "Validated for all projects (current and future), listed first for: Alpha"]],
      [only("a", "zz", "b"), [false, 2, "Validated for: Alpha, Bravo"]],
      [only("zz"), [false, 0, "Test pipeline: not validated for any project"]],
      [none, [false, 0, "Test pipeline: not validated for any project"]],
    ]);
    table(([ticked, ids]) => offer.validationFromChoice(ticked, ids), [
      [[true, []], { kind: "all" }],
      [[true, ["a"]], all("a")],
      [[false, []], none],
      [[false, ["a", "b"]], only("a", "b")],
    ] as [[boolean, string[]], PipelineValidation][]);
  });

  it("find the Project of a repository by its exact path", () => {
    table((path: string) => offer.projectOfRepo(projects as never, path)?.id, [["/repos/back", "a"], [" /repos/back ", "a"], ["/repos/back/", undefined], ["/repos", undefined], [" ", undefined]]);
  });
});

describe("the starter pipelines", () => {
  it("are known by their name, a copy counting for its starter", () => {
    table((names: string[]) => existingStarters(names.map((name) => ({ name }))), [
      [["pr-review", "deploy", "implement-loop (2)", "simple-conversation"], ["simple-conversation", "pr-review", "implement-loop"]],
      [["implement-loopy", "setup-starter-pipelines", "pr-review (new)"], []],
      [["simple-bugfix (12)", "grill-orchestrate"], ["simple-bugfix", "grill-orchestrate"]],
    ]);
  });

  it("wait for what is missing, and say the first thing", () => {
    const project = (members: string[], primary_repo?: string) => ({ members, primary_repo });
    table(defaultPrimary, [[project(["/a", "/b"], "/b"), "/b"], [project(["/a"], "/gone"), "/a"], [project([]), null], [null, null]]);
    const ready = { projectCount: 1, offeredCount: 1, project: project(["/a"]), readingBranches: false };
    table((over: Partial<Parameters<typeof setUpHold>[0]>) => setUpHold({ ...ready, ...over }), [
      [{ projectCount: null, project: null }, "readingProjects"],
      [{ projectCount: 0, offeredCount: 0, project: null }, "createProjectFirst"],
      [{ projectCount: 2, offeredCount: 0, project: null }, "noProjectOffered"],
      [{ projectCount: 2, project: null }, "pickProject"],
      [{ project: project([]) }, "noRepository"],
      [{ readingBranches: true }, "readingBranches"],
      [{}, null],
    ]);
  });
});

describe("the loops of a Run", () => {
  const loop = (id: string, max_cost_usd?: LoopRegion["max_cost_usd"], kind = "bounded") => ({ id, kind, members: ["a", "b"], max_iter: 5, max_cost_usd }) as LoopRegion;

  it("count the lap of the member that is furthest", () => {
    const run = { nodes: { a: { iter: 2 }, b: { iter: 4 }, c: { iter: 9 } } } as never as RunState;
    table((over: Partial<LoopRegion>) => regionLapText({ ...loop("l"), ...over }, run), [[{}, "4/5"], [{ max_iter: "$laps" }, "4/$laps"], [{ max_iter: null as never }, "4/∞"], [{ members: ["z"] }, "0/5"]]);
  });

  it("count the lap the daemon opened and the laps the Run allows", () => {
    const run = (over: object) => ({ nodes: { a: { iter: 2 } }, loop_states: { l: { current_iter: 3 } }, ...over }) as never as RunState;
    table(([over, on]: [Partial<LoopRegion>, object]) => regionLapText({ ...loop("l"), ...over }, run(on)), [
      [[{}, {}], "3/5"],
      [[{}, { nodes: { a: { iter: 4 } }, region_max_iter_overrides: { l: 7 } }], "4/7"],
      [[{ max_iter: "$laps" }, { region_max_iter_overrides: { l: 6 } }], "3/6"],
      [[{}, { region_max_iter_overrides: { other: 9 } }], "3/5"],
    ]);
  });

  it("read the bound a variable gives them on a Run, its name off a Run and when nothing gives it (CORE-624)", () => {
    const pipeline = { variables: { laps: { default: 5 } } };
    const run = (over: object = {}) => ({ nodes: { a: { iter: 1 } }, loop_states: {}, variables: {}, ...over }) as never as RunState;
    const raised = run({ region_max_iter_overrides: { l: 8 } });
    const served = run({ loop_states: { l: { current_iter: 1, max_iter: 4 } } });
    const named = { ...loop("l"), max_iter: "$laps" } as LoopRegion;
    table(([on, from]: [RunState, typeof pipeline | null]) => regionLapText(named, on, from), [
      [[run(), pipeline], "1/5"],
      [[run({ variables: { laps: 3 } }), pipeline], "1/3"],
      [[raised, pipeline], "1/8"],
      // The bound the daemon wrote on the last lap, when the variable is not known here.
      [[served, null], "1/4"],
      [[run(), null], "1/$laps"],
      [[run({ variables: { laps: "lots" } }), null], "1/$laps"],
    ]);
    expect(regionLapText({ ...named, max_iter: 2 }, raised, pipeline)).toBe("1/8");
    expect([regionMaxIterText(named), regionMaxIterText(named, { pipeline, run: null }), regionMaxIterText({ ...named, max_iter: null as never })]).toEqual(["$laps", "$laps", "∞"]);
    // Edited for itself, the Run reads what its tab holds.
    const edited = (max_iter: LoopRegion["max_iter"]) => regionMaxIter({ ...named, max_iter }, { pipeline, run: raised, editing: true });
    expect([edited(7), edited("$laps")]).toEqual([7, 5]);
  });

  it("apply the cap set on the Run, then the one the daemon says, then the file's", () => {
    const pipeline = {
      loops: [loop("over", 5), loop("served", "$budget"), loop("var", "$budget"), loop("unknown", "$nope"), loop("bad", "$text"), loop("lit", 3), loop("text", "2.5"), loop("zero", 0), loop("none", null), loop("c", 4, "collection")],
      variables: { budget: { default: 2 }, text: { default: "many" } },
    };
    table((run: caps.RunCapSource | null) => caps.runAppliedCaps(pipeline, run), [
      [{ region_max_cost_overrides: { over: 8 }, loop_costs: { served: { cap_usd: 6 } }, variables: { budget: "5" } }, { over: 8, served: 6, var: 5, lit: 3, text: 2.5, zero: null, none: null }],
      [{ region_max_cost_overrides: { lit: null } }, { over: 5, served: 2, var: 2, lit: null, text: 2.5, zero: null, none: null }],
      [null, { over: 5, served: 2, var: 2, lit: 3, text: 2.5, zero: null, none: null }],
    ]);
  });

  it("send at a save only what was typed and the Run does not apply yet", () => {
    const [took, usd] = [(yaml: LoopRegion["max_cost_usd"], usd?: number | null) => ({ usd, yaml }), null];
    const rows: [what: string, now: LoopRegion["max_cost_usd"], took: caps.RunCostCap | undefined, applied: number | null | undefined, sent: number | null | undefined][] = [
      ["raised", 8, took(5, 5), 5, 8],
      ["lowered", 4, took(5, 5), 5, 4],
      ["removed", null, took(5, 5), 5, null],
      ["set for the first time", 3, took(null, usd), null, 3],
      ["untouched", 5, took(5, 5), 5, undefined],
      ["untouched, moved elsewhere since", 8, took(8, 8), 4, undefined],
      ["an expression left alone", "$budget", took("$budget", 5), 5, undefined],
      ["an expression typed", "$budget", took(5, 5), 5, undefined],
      ["what the Run applies already", 4, took(8, 8), 4, undefined],
      ["typed on a loop the tab never read", 8, undefined, 4, 8],
      ["typed where the Run says nothing", 8, took("$nope"), undefined, 8],
    ];
    const sent = ([, now, before, applied]: (typeof rows)[number]) => caps.costCapEdits({ loops: [loop("l", now), loop("c", 9, "collection")] }, before && { l: before }, applied === undefined ? {} : { l: applied })[0]?.usd;
    expect(rows.map((row) => [row[0], sent(row)])).toEqual(rows.map((row) => [row[0], row[4]]));
  });

  it("keep apart what was typed and what the Run changed", () => {
    const typed = { loops: [loop("same", 8), loop("typed", 12), loop("still", 3), loop("var", "$budget"), loop("other", "$other"), loop("zero", 0), loop("new", 2)] };
    const took = caps.costCapBaseline({ loops: [loop("same", 8), loop("typed", 8), loop("still", 3), loop("var", "$budget"), loop("other", "$nope"), loop("zero", null), loop("c", 1, "collection")] }, { same: 8, typed: 8, still: 3, var: 5, zero: null });
    const moved = caps.followCostCaps(typed, took, { same: 4, typed: 4, still: 3, var: 6, other: 4, zero: 4, new: 4, gone: 1 })!;
    expect([moved.pipeline.loops.map((l) => `${l.id} ${l.max_cost_usd}`), moved.baseline]).toEqual([
      ["same 4", "typed 12", "still 3", "var 6", "other $other", "zero 0", "new 2"],
      { same: { usd: 4, yaml: 4 }, typed: { usd: 4, yaml: 8 }, still: { usd: 3, yaml: 3 }, var: { usd: 6, yaml: 6 }, other: { usd: 4, yaml: "$nope" }, zero: { usd: 4, yaml: null } },
    ]);
    expect([caps.followCostCaps(typed, took, { same: 8 }), caps.followCostCaps(typed, took, undefined)]).toEqual([null, null]);
    const saved = { loops: [loop("a", 8), loop("b", 9), loop("d", 7), loop("v", "$budget")] };
    expect(caps.savedCostCapBaseline(saved, { a: 5, b: 5, d: 5, v: 2 }, [{ regionId: "a", usd: 8 }], ["b", "d"], { d: { usd: 5, yaml: 5 } })).toEqual({ a: { usd: 8, yaml: 8 }, d: { usd: 5, yaml: 5 }, v: { usd: 2, yaml: "$budget" } });
    // The Run's caps were not read before: the refused one is left to the user.
    expect(caps.savedCostCapBaseline({ loops: [loop("a", 8), loop("b", 9)] }, { a: 8, b: 5 }, [], ["b"])).toEqual({ a: { usd: 8, yaml: 8 } });
  });
});

describe("what a card and a row show", () => {
  it("reads as a sentence: the condition of a wire", () => {
    const whens = [
      { severity: { eq: "high" } }, { score: { gte: 8 } }, { score: { lte: 8 } }, { score: { gt: 8 } }, { score: { lt: 8 } }, { verdict: { neq: "FAIL" } },
      { verdict: { in: ["PASS", "OK"] } }, { verdict: { not_in: ["PASS", "OK"] } }, { verdict: { eq: "PASS" }, score: { gte: 8 } },
      { any: [{ a: { eq: 1 } }, { b: { eq: 2 } }] }, { any: [{ a: { eq: 1 } }, { b: { eq: 2 } }], c: { eq: 3 } }, { any: [{ a: { eq: 1 }, b: { eq: 2 } }, { c: { eq: 3 } }] },
      "iter >= max", ["a", "b"], null,
    ];
    expect(whens.map((when) => formatWhenPill(when))).toEqual([
      "severity = high",
      "score ≥ 8",
      "score ≤ 8",
      "score > 8",
      "score < 8",
      "verdict ≠ FAIL",
      "verdict in [PASS, OK]",
      "verdict not in [PASS, OK]",
      "verdict = PASS and score ≥ 8",
      "a = 1 or b = 2",
      "(a = 1 or b = 2) and c = 3",
      "a = 1 and b = 2 or c = 3",
      "iter >= max",
      `["a","b"]`,
      "null",
    ]);
  });

  it("a Run's card is as high as the rows of cells it keeps, one line once compact", () => {
    table(runCardHeight, [[4, 65], [3, 65], [2, 49], [1, 49], [0, 26]]);
    const size = ([on, off, compact]: [string[], string[], boolean]) => {
      let appearance = DEFAULT_APPEARANCE;
      for (const id of on) appearance = withElement(appearance, id, true, ELEMENT_DEFAULTS);
      for (const id of off) appearance = withElement(appearance, id, false, ELEMENT_DEFAULTS);
      return runCardSize((id) => isVisible(appearance, id, ELEMENT_DEFAULTS), compact);
    };
    table(size, [
      [[[], [], false], { width: 208, height: 49 }],
      [[[RUN_CARD.agent, RUN_CARD.iteration], [], false], null],
      [[[], [RUN_CARD.elapsed, RUN_CARD.cost, RUN_CARD.loop], false], { width: 208, height: 26 }],
      [[[RUN_CARD.agent, RUN_CARD.iteration], [], true], { width: 168, height: 30 }],
    ]);
  });

  it("a pipeline's row keeps its second line while something of it shows", () => {
    const mine = ["ext/badge"];
    table((shown: string[]) => hasSecondLine((id) => shown.includes(id), mine), [[[], false], [[PIPELINE_ROW.validation], false], [[PIPELINE_ROW.version], true], [[PIPELINE_ROW.draft], true], [[PIPELINE_ROW.modified], true], [mine, true]]);
    expect([PIPELINE_ROW.modified, "ext/badge", PIPELINE_ROW.validation].map((id) => isSecondLineElement(id, mine))).toEqual([true, true, false]);
  });

  it("the menu of the canvas hands an extension the node or the edge under the pointer", () => {
    const pipeline = flow([start(), node("a", { name: undefined as never }), end()], ["a.out>end.result", "start.x+y>a.in"], { name: "Flow" });
    const run = { run_id: "r1", nodes: { a: { status: "running" } } } as never as RunState;
    const menu = (over: Partial<CanvasMenu>) => ({ x: 0, y: 0, ...over }) as CanvasMenu;
    const rows: [Partial<CanvasMenu>, RunState | null][] = [
      [{ type: "node", id: "a" }, run],
      [{ type: "node", id: "end" }, null],
      [{ type: "node", id: "gone" }, run],
      [{ type: "edge", edgeIndex: 0 }, run],
      [{ type: "edge", edgeIndex: 1 }, null],
      [{ type: "edge", edgeIndex: 9 }, run],
      [{ type: "edge" }, run],
      [{ type: "canvas" } as never, run],
    ];
    expect(rows.map(([over, on]) => canvasMenuExtensions(menu(over), pipeline, "flow", on))).toEqual([
      { location: "canvas/node/menu", extra: { entity: { kind: "node", id: "a", name: null, type: "agent", status: "running", attributes: {} }, pipeline: { id: "flow", name: "Flow", run: "r1" } } },
      { location: "canvas/node/menu", extra: { entity: { kind: "node", id: "end", name: "End", type: "end", status: null, attributes: {} }, pipeline: { id: "flow", name: "Flow", run: null } } },
      null,
      { location: "canvas/edge/menu", extra: { entity: { kind: "edge", id: "a.out->end.result", from: "a", to: "end", attributes: {} }, pipeline: { id: "flow", name: "Flow", run: "r1" } } },
      { location: "canvas/edge/menu", extra: { entity: { kind: "edge", id: "start.x|y->a.in", from: "start", to: "a", attributes: {} }, pipeline: { id: "flow", name: "Flow", run: null } } },
      null,
      null,
      null,
    ]);
  });
});
