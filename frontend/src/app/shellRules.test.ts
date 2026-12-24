import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Play } from "lucide-react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { OpenPipeline } from "../pipeline/store/editState";
import { formatPipelineLink, parsePipelineLink } from "../shared/extensions/deepLink";
import type { SourceState } from "../shared/extensions/palette";
import { arrivedFrom, listenToAddress } from "./addressListener";
import { fuzzy, isRelevant, substringRanges } from "./palette/fuzzy";
import { buildSections, byRank, flatRows, parseQuery, rowDomId, type BuildInput, type ExtensionGroup, type PaletteItem, type Row } from "./palette/paletteModel";
import { readRecent, rememberPick } from "./palette/recent";
import * as rules from "./selection";
import { writeNodeAddress } from "./useSelectionAddress";

/**
 * The pure rules of the shell, one table each: what the command field finds and in which order,
 * what is selected and the address that says it, and which moves of the address bar are followed.
 */
function table<I, O>(rule: (input: I) => O, rows: [I, O][]) {
  expect(rows.map(([input]) => [input, rule(input)])).toEqual(rows);
}

describe("the letters typed in the command field", () => {
  it("find the same texts as the daemon does, with the same score", () => {
    const file = join(import.meta.dirname, "../../../crates/pdo-run/src/domain/run_search_cases.json");
    const cases = JSON.parse(readFileSync(file, "utf8")) as { query: string; text: string; hits: number[] | null; score: number | null; relevant: boolean }[];
    const round = (score?: number | null) => (score == null ? null : Number(score.toFixed(6)));
    expect(cases.length).toBeGreaterThan(5);
    expect(cases.map(({ query, text }) => {
      const match = fuzzy(query, text);
      return { query, text, hits: match?.hits ?? null, score: round(match?.score), relevant: isRelevant(match, query) };
    })).toEqual(cases.map(({ query, text, hits, score, relevant }) => ({ query, text, hits, score: round(score), relevant })));
  });

  it("stand in order, spaces aside; word starts and runs of letters weigh more, scattered ones are noise", () => {
    const marked = ([query, text]: [string, string]) => {
      const match = fuzzy(query, text);
      return match && [...text].map((c, i) => (match.hits.includes(i) ? `[${c}]` : c)).join("") + (isRelevant(match, query) ? "" : " (noise)");
    };
    table(marked, [
      [["adp", "Add a product search"], "[A][d]d a [p]roduct search"],
      [["a p s", "Add a product search"], "[A]dd a [p]roduct [s]earch"],
      [["loop", "implement-loop"], "implement-[l][o][o][p]"],
      [["prod", "Add a product search"], "Add a [p][r][o][d]uct search"],
      [["adh", "a-xxxxxxdxxxxxxxh"], "[a]-xxxxxx[d]xxxxxxx[h] (noise)"],
      [["xyz", "Add a product search"], null],
      [["da", "ad"], null],
    ]);
    expect(fuzzy("", "anything")).toEqual({ score: 0, hits: [] });
    const better = ([query, one, other]: [string, string, string]) => fuzzy(query, one)!.score > fuzzy(query, other)!.score;
    expect([better(["aps", "Add product search", "a-rapids"]), better(["sea", "search", "sxexa"]), better(["run", "run", "run of the night"])]).toEqual([true, true, true]);
  });

  it("are marked wherever they stand together in a result", () => {
    table(([text, query]: [string, string]) => substringRanges(text, query), [
      [["Search the search index", " search "], [[0, 6], [11, 17]]],
      [["aaaa", "aa"], [[0, 2], [2, 4]]],
      [["abc", "  "], []],
      [["abc", "d"], []],
    ]);
  });
});

describe("the groups of the command field", () => {
  const icons = { selection: Play, recent: Play, commands: Play, runs: Play, pipelines: Play, triggers: Play, support: Play };
  const lead = { kind: "icon" as const, icon: Play };
  const item = (group: string, label: string, over: Partial<PaletteItem> = {}): PaletteItem => ({ id: `${group}:${label}`, group, label, lead, run: () => {}, ...over });
  const found = (n: number, title: string): SourceState => ({ status: "ok", total: n, results: Array.from({ length: n }, (_, i) => ({ id: String(i), title: `${title} ${i}`, link: "" })) });
  const extension = (id: string, over: Partial<ExtensionGroup> = {}): ExtensionGroup => ({ extension: { id, name: id.toUpperCase() }, icon: null, rank: null, actions: [], sources: [], ...over });
  const CORE = [
    item("commands", "New run"),
    item("commands", "Theme: Dark", { checked: true }),
    item("commands", "Settings"),
    ...Array.from({ length: 8 }, (_, i) => item("runs", `Add a product search ${i}`)),
    item("pipelines", "search-index"),
    item("triggers", "nightly sweep", { meta: "0 3 * * * ship" }),
  ];
  const row = (r: Row): string => {
    if (r.kind === "more") return `show all ${r.count}`;
    if (r.kind === "state") return `${r.source} ${r.state.status}`;
    if (r.kind === "result") return `${r.item.result.title}${r.ranges.length ? ` ${JSON.stringify(r.ranges)}` : ""}`;
    return r.item.label + (r.hits.length ? "*" : "");
  };
  /** Each group on a line: `*` on a row its own name matched. */
  const lines = (input: Partial<BuildInput>) =>
    buildSections({ items: CORE, selection: [], recent: [], extensions: [], query: "", expanded: new Set(), icons, ...input }).map((s) => `${s.title}: ${s.rows.map(row).join(", ")}`);

  it("remember the last five picks, each once, the newest first, whatever else was written there", () => {
    localStorage.setItem("pdo.palette.recent", JSON.stringify([null, { kind: "run" }, { kind: "run", id: "r1" }]));
    for (const id of ["r2", "r3", "r4", "r1", "r5", "r6"]) rememberPick({ kind: "run", id });
    const kept = readRecent().map((pick) => pick.id);
    localStorage.setItem("pdo.palette.recent", "not a list");
    expect([kept, readRecent()]).toEqual([["r6", "r5", "r1", "r4", "r3"], []]);
    localStorage.clear();
  });

  it("suggest the selection, the last picks and the commands while nothing is typed", () => {
    const selection = [item("selection", "Pause")];
    const recent = [item("runs", "Ship it"), { key: "a:s:1", extension: { id: "a", name: "A" }, result: { id: "1", title: "A note", link: "" } }];
    expect(lines({ selection, recent, extensions: [extension("a", { actions: [item("ext:a", "New note")], sources: [{ key: "a:s", state: undefined }] }), extension("b")] })).toEqual([
      "Selection: Pause",
      "Recent: Ship it, A note",
      "Commands: New run, Settings",
      "A: New note",
    ]);
  });

  it("come by their best match, six runs at most until all are asked for", () => {
    const six = [0, 1, 2, 3, 4, 5].map((i) => `Add a product search ${i}*`);
    expect([lines({ query: "search" }), lines({ query: "search", expanded: new Set(["runs"]) })[1], lines({ query: "ship" }), lines({ query: "nothing" })]).toEqual([
      ["Pipelines: search-index*", `Runs: ${six.join(", ")}, show all 8`],
      `Runs: ${[...six, "Add a product search 6*", "Add a product search 7*"].join(", ")}`,
      ["Triggers: nightly sweep"],
      [],
    ]);
  });

  it("put a command before what only bears its name, and the selection first when one of its actions is meant", () => {
    const entity = { label: "Set up starter pipelines", lead };
    const items = [item("runs", "Set up starter pipelines"), item("pipelines", "setup-starter-pipelines"), item("commands", "Set up starter pipelines…")];
    const selection = [item("selection", "Copy run id", { entity })];
    const order = (query: string) => lines({ items, selection, query }).map((l) => l.split(":")[0]).join(" ");
    expect([order("starter"), order("copy")]).toEqual(["Commands Pipelines Runs Selection", "Selection"]);
  });

  it("keep to the commands under `>`, those of the extensions among them", () => {
    const extensions = [extension("a", { actions: [item("ext:a", "New note")], sources: [{ key: "a:s", state: found(3, "new") }] })];
    const items = [...CORE, ...Array.from({ length: 7 }, (_, i) => item("commands", `Newer ${i}`)), item("support", "Report a bug…")];
    expect([parseQuery("> new "), parseQuery(" new "), lines({ query: ">new", extensions }), lines({ items, query: ">", recent: [item("runs", "Ship it")] })]).toEqual([
      { text: "new", commands: true },
      { text: "new", commands: false },
      ["Commands: New run*, New note*"],
      [`Commands: New run, Settings, ${[0, 1, 2, 3, 4, 5, 6].map((i) => `Newer ${i}`).join(", ")}`, "Support: Report a bug…"],
    ]);
  });

  it("give each extension its own: its actions, five results at most, then what still searches or failed", () => {
    const extensions = [
      extension("a", { icon: "/a.svg", actions: [item("ext:a", "Search notes")], sources: [
        { key: "a:fast", state: found(8, "search hit") },
        { key: "a:slow", state: { status: "pending", results: [], total: 0 } as SourceState },
      ] }),
      extension("b", { sources: [{ key: "b:down", state: { status: "error", results: [], total: 0, error: "down" } as SourceState }] }),
      extension("c", { sources: [{ key: "c:s", state: found(0, "") }] }),
      extension("d", { sources: [{ key: "d:s", state: { ...found(1, "found by another word"), results: [{ id: "0", title: "found by another word", link: "", highlights: [[0, 5]] }] } as SourceState }] }),
    ];
    const items = [item("pipelines", "search-index")];
    const hits = [0, 1, 2, 3, 4].map((i) => `search hit ${i} [[0,6]]`);
    expect(lines({ items, query: "search", extensions })).toEqual([
      "Pipelines: search-index*",
      `A: Search notes*, ${hits.join(", ")}, show all 8, a:slow pending`,
      "B: b:down error",
      "D: found by another word [[0,5]]",
    ]);
    const sections = buildSections({ items, selection: [], recent: [], extensions, query: "search", expanded: new Set(), icons });
    expect([sections[1].lead, sections[2].lead]).toEqual([{ kind: "extension", url: "/a.svg", label: "A" }, { kind: "extension", url: null, label: "B" }]);
    // The arrows stop on what failed, to try it again, not on what still searches.
    expect(flatRows(sections).filter((r) => r.kind === "state").map((r) => r.key)).toEqual(["state:b:down"]);
    expect(rowDomId("res:a:fast:1 é")).toBe("pal-res_58_a_58_fast_58_1_32__233_");
  });

  it("order the extensions by their rank, then as they came", () => {
    const order = (ranks: Record<string, number | null>) => byRank(Object.entries(ranks).map(([id, rank]) => extension(id, { rank }))).map((g) => g.extension.id).join(" ");
    expect([order({ a: null, b: 2, c: 1, d: null, e: 2 }), order({ a: 0, b: -1 })]).toEqual(["c b e a d", "b a"]);
    const extensions = [extension("a", { actions: [item("ext:a", "Open a")] }), extension("b", { rank: 1, actions: [item("ext:b", "Open b")] })];
    expect(lines({ items: [], extensions })).toEqual(["B: Open b", "A: Open a"]);
  });

  it("end with the help, whatever was found", () => {
    const items = [...CORE, item("support", "Report a bug…")];
    const extensions = [extension("a", { actions: [item("ext:a", "Report a note")] })];
    const support = { icon: Play, items: [item("support", "Ask the support agent")] };
    expect(["", "report", ">report", "nightly"].map((query) => lines({ items, extensions, query }))).toEqual([
      ["Commands: New run, Settings", "A: Report a note", "Support: Report a bug…"],
      ["A: Report a note*", "Support: Report a bug…*"],
      ["Commands: Report a note*", "Support: Report a bug…*"],
      ["Triggers: nightly sweep*"],
    ]);
    expect(lines({ items, query: "nightly", support })).toEqual(["Triggers: nightly sweep*", "Support: Ask the support agent"]);
  });
});

describe("what is selected", () => {
  const tab = (id: string, over: Partial<OpenPipeline> = {}) => ({ id, scope: "instance", ...over }) as OpenPipeline;
  const RUN = tab("__run__r1", { scope: "run", runId: "r1" });
  const DEPLOY = tab("deploy");
  const none = { activeTab: null, shownPage: null, triggerId: null, triggerTabId: null };
  /** The rows lit in the three lists, the address, and the Run the extensions are told of. */
  const said = (sources: Partial<rules.SelectionSources>) => {
    const all = { ...none, ...sources };
    const selection = rules.selectionOf(all);
    const lit = Object.entries({ run: rules.selectedRunOf(selection), pipeline: rules.selectedPipelineOf(selection), trigger: rules.selectedTriggerOf(selection) }).filter(([, id]) => id !== null);
    const told = rules.contextRunOf(selection, { run_id: "r1" }, all.shownPage !== null);
    return [selection.kind, lit.map(([list, id]) => `${list} ${id}`).join(), rules.addressOf(selection, all.shownPage), told?.run_id ?? null];
  };

  it("is what the tab in front shows, one row lit at a time, with its address", () => {
    table(said, [
      [{}, ["home", "", "", null]],
      [{ activeTab: RUN }, ["run", "run r1", "#/runs/r1", "r1"]],
      [{ activeTab: tab("__run__r2", { scope: "run", runId: "r2" }) }, ["run", "run r2", "#/runs/r2", null]],
      [{ activeTab: tab("__run__", { scope: "run" }) }, ["home", "", "", null]],
      [{ activeTab: DEPLOY }, ["pipeline", "pipeline deploy", "#/pipelines/instance/deploy", null]],
      // A version is no row of a list, and has no address.
      [{ activeTab: tab("deploy@2", { version: { pipelineId: "deploy", number: 2, title: "", author: null, savedAt: "" } }) }, ["document", "", "", null]],
      // Opened by a trigger: the trigger is the one selected, before its pipeline is there too.
      [{ activeTab: DEPLOY, triggerId: "t1", triggerTabId: "deploy" }, ["trigger", "trigger t1", "#/pipelines/instance/deploy", null]],
      [{ activeTab: tab("deploy", { scope: "library" }), triggerId: "t1", triggerTabId: "deploy" }, ["trigger", "trigger t1", "#/pipelines/library/deploy", null]],
      [{ activeTab: RUN, triggerId: "t1", triggerTabId: "deploy" }, ["trigger", "trigger t1", "#/pipelines/instance/deploy", null]],
      [{ activeTab: RUN, triggerId: "t1" }, ["trigger", "trigger t1", "", null]],
      // A page in the centre selects nothing, over the Run it was opened from.
      [{ activeTab: RUN, shownPage: "design" }, ["home", "", "#/pages/design", "r1"]],
    ]);
    expect(rules.contextRunOf(rules.HOME, null, true)).toBeNull();
  });

  it("leaves in the address bar a link that already says it", () => {
    table(([hash, address]: [string, string]) => rules.addressShows(hash, address), [
      [["", ""], true],
      [["#", ""], true],
      [["#/", ""], true],
      [["#/runs/r1", ""], false],
      [["#/runs/r1/nodes/design", "#/runs/r1"], true],
      [["#/runs/r2", "#/runs/r1"], false],
      [["#/pipelines/repo/deploy", "#/pipelines/repo/deploy"], true],
      [["#/pipelines/library/deploy", "#/pipelines/repo/deploy"], false],
      [["#/pipelines/repo/other", "#/pipelines/repo/deploy"], false],
      [["", "#/pipelines/repo/deploy"], false],
      [["#/pages/design", "#/pages/design"], true],
      [["#/pages/notes", "#/pages/design"], false],
      [["", "#/pages/design"], false],
    ]);
    table(([from, address]: [string | null, string]) => rules.addressUnder(from, address), [
      [["#/runs/r1/nodes/design", "#/runs/r1"], "#/runs/r1/nodes/design"],
      [["#/runs/r2/nodes/design", "#/runs/r1"], "#/runs/r1"],
      [[null, "#/runs/r1"], "#/runs/r1"],
    ]);
  });

  it("reads the link of a pipeline with its scope and its id, nothing else", () => {
    table(parsePipelineLink, [
      [formatPipelineLink("library", "a b"), { scope: "library", id: "a b" }],
      ["https://pdo.example/#/pipelines/repo/deploy", { scope: "repo", id: "deploy" }],
      ["#/pipelines/deploy", null],
      ["#/pipelines/repo/deploy/extra", null],
      ["#/runs/r1", null],
    ]);
  });
});

describe("a move of the address bar", () => {
  const base = `${window.location.origin}/`;
  const change = (to?: string, from?: string) => window.dispatchEvent(new HashChangeEvent("hashchange", { ...(to === undefined ? {} : { newURL: base + to }), ...(from === undefined ? {} : { oldURL: base + from }) }));
  const go = (to: string) => {
    window.history.replaceState(null, "", to);
    window.dispatchEvent(new PopStateEvent("popstate"));
  };
  let heard: string[];
  let stop: () => void;
  beforeEach(() => {
    window.history.replaceState(null, "", "/");
    heard = [];
    stop = listenToAddress((event) => heard.push(event.type));
  });
  afterEach(() => stop());
  const since = () => heard.splice(0);

  it("is followed once, though the browser says it twice", () => {
    const seen: unknown[] = [];
    go("#/ext/test/stats/tab/foo");
    // Its first follower gave the address back to the screen under it.
    window.history.replaceState(null, "", "#/runs/r1");
    change("#/ext/test/stats/tab/foo");
    seen.push(since());
    change("#/ext/test/stats/tab/foo");
    seen.push(since());
    go("#/runs/r1");
    change("#/runs/r2");
    seen.push(since());
    // A link followed again in place, sent by the app itself.
    go("#/runs/r1");
    change();
    change("#/runs/r1");
    seen.push(since());
    stop();
    go("#/runs/r3");
    change("#/runs/r4");
    seen.push(since());
    expect(seen).toEqual([["popstate"], ["hashchange"], ["popstate", "hashchange"], ["popstate", "hashchange"], []]);
  });

  it("remembers where each address was left for", () => {
    change("#/pipelines/delivery", "#/runs/r1/nodes/work");
    const first = arrivedFrom("#/pipelines/delivery");
    change("#/pipelines/delivery", "#/runs/r2");
    change();
    change("#/pipelines/delivery");
    expect([first, arrivedFrom("#/pipelines/delivery"), arrivedFrom("#/pipelines/never")]).toEqual(["#/runs/r1/nodes/work", "#/runs/r2", null]);
    // The last twenty, one reached again counting as new.
    for (let i = 0; i < 19; i++) change(`#/runs/${i}`, "#/");
    change("#/runs/0", "#/");
    const kept = arrivedFrom("#/pipelines/delivery");
    change("#/runs/last", "#/");
    expect([kept, arrivedFrom("#/pipelines/delivery"), arrivedFrom("#/runs/0"), arrivedFrom("#/runs/1")]).toEqual(["#/runs/r2", null, "#/", "#/"]);
  });
});

describe("the address of the node read in the chat view", () => {
  const back = () => new Promise<string>((resolve) => {
    window.addEventListener("popstate", () => resolve(window.location.hash), { once: true });
    window.history.back();
  });

  it("is one step back each, the one left naming the node it showed", async () => {
    const seen: unknown[] = [];
    for (const [address, from, to] of [["#/runs/r1", "planner", "check"], ["#/runs/r1/nodes/old", "planner", "check"], ["#/runs/r1/nodes/planner", "planner", "check"], ["#/runs/r1", null, "check"]] as const) {
      window.history.replaceState(null, "", address);
      writeNodeAddress("r1", from, to);
      seen.push([window.location.hash, await back()]);
    }
    const steps = window.history.length;
    window.history.replaceState(null, "", "#/runs/r1/nodes/planner");
    writeNodeAddress("r1", "planner", "planner");
    seen.push([window.location.hash, window.history.length - steps]);
    window.history.replaceState(null, "", "/");
    expect(seen).toEqual([
      ["#/runs/r1/nodes/check", "#/runs/r1/nodes/planner"],
      ["#/runs/r1/nodes/check", "#/runs/r1/nodes/planner"],
      ["#/runs/r1/nodes/check", "#/runs/r1/nodes/planner"],
      ["#/runs/r1/nodes/check", "#/runs/r1"],
      ["#/runs/r1/nodes/planner", 0],
    ]);
  });
});
