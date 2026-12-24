import { expect, it, vi } from "vitest";
import type { EditorPipelineDef } from "../pipeline/model/pipeline";
import { resolveOperand } from "../pipeline/model/runVariables";
import { table } from "../test/table";
import { runBulk } from "./bulk";
import { clauseText, disjunctionText } from "./conditionText";
import { deepEqual } from "./deepEqual";
import { derivePooledInputs } from "./derivePooledInputs";
import { groupByProject, groupByRepo, repoGroupLabel, type ProjectRef } from "./groupByRepo";
import { baseName, tildify, untildify } from "./homePath";
import { moveItem } from "./moveItem";
import { generateNodeId } from "./nanoid";
import { isStructuralMarker, resolveNodeInspector } from "./structuralMarkers";
import { wordDiff, type WordSegment } from "./wordDiff";

it("compares two JSON values: the order of a list counts, the order of the keys does not", () => {
  table(
    {
      "same number": [[1, 1], true],
      "same text": [["a", "a"], true],
      "two booleans": [[true, false], false],
      "a number and its text": [[1, "1"], false],
      "null twice": [[null, null], true],
      "null and undefined": [[null, undefined], false],
      "a number and an empty object": [[1, {}], false],
      "null and an object": [[null, {}], false],
      "an object and null": [[{}, null], false],
      "NaN twice": [[NaN, NaN], true],
      "keys in another order, deep": [[{ a: 1, b: { c: 2, d: 3 } }, { b: { d: 3, c: 2 }, a: 1 }], true],
      "a deep value that differs": [[{ a: 1, b: { c: 2 } }, { a: 1, b: { c: 3 } }], false],
      "a key more, undefined": [[{ a: 1 }, { a: 1, b: undefined }], false],
      "as many keys, another name": [[{ a: undefined }, { b: undefined }], false],
      "a list in another order": [[[1, 2], [2, 1]], false],
      "the same list of objects": [[[{ a: 1 }], [{ a: 1 }]], true],
      "a list one longer": [[[1], [1, 2]], false],
      "two empty lists": [[[], []], true],
      "an empty list and an empty object": [[[], {}], false],
      "an object that looks like a list": [[{ 0: "a", length: 1 }, ["a"]], false],
    },
    ([a, b]) => deepEqual(a, b),
  );
});

it("moves an item in a list, and gives the same list back when nothing moves", () => {
  const abcd = ["a", "b", "c", "d"];
  table(
    {
      "to the right": [[0, 2], "bcad"],
      "to the left": [[3, 1], "adbc"],
      "past the end": [[0, 9], "bcda"],
      "before the start": [[2, -4], "cabd"],
    },
    ([from, to]) => moveItem(abcd, from, to).join(""),
  );
  expect(abcd.join("")).toBe("abcd");
  for (const [from, to] of [[1, 1], [3, 8], [5, 0], [4, 0], [-1, 0]]) expect(moveItem(abcd, from, to)).toBe(abcd);
});

it("writes paths under the daemon's home with a tilde, and back", () => {
  const code = "/home/me/code/shop-app";
  table(
    {
      "under it": [[code, "/home/me"], "~/code/shop-app"],
      "a home with slashes at the end": [[code, "/home/me//"], "~/code/shop-app"],
      "the home itself": [["/home/me", "/home/me"], "~"],
      "a folder that starts like it": [["/home/meadow/code", "/home/me"], "/home/meadow/code"],
      elsewhere: [["/srv/repos/shop-app", "/home/me"], "/srv/repos/shop-app"],
      "no home known": [[code, null], code],
      "an empty home": [[code, ""], code],
      "the root as home": [[code, "/"], code],
    },
    ([path, home]) => tildify(path!, home),
  );
  table(
    {
      "under it": [["~/code/shop-app", "/home/me"], code],
      "a home with a slash at the end": [["~/code/shop-app", "/home/me/"], code],
      "the home itself": [["~", "/home/me"], "/home/me"],
      "somebody else's home": [["~other/code", "/home/me"], "~other/code"],
      elsewhere: [["/srv/repos/shop-app", "/home/me"], "/srv/repos/shop-app"],
      "no home known": [["~/code/shop-app", null], "~/code/shop-app"],
    },
    ([path, home]) => untildify(path!, home),
  );
  table({ "a folder": ["/work/shop-api//", "shop-api"], "a URL": ["git@host:team/api", "api"], "the root": ["/", "/"], "no slash": ["api", "api"] }, baseName);
});

it("reads a condition as a sentence", () => {
  const text = (when: Record<string, unknown>) => clauseText(when, (field) => (field === "iter" ? "iteration" : field));
  table(
    {
      "no condition": [{}, ""],
      "every operator": [
        { a: { eq: 1, neq: 2, lt: 3, lte: 4, gt: 5, gte: 6, in: ["x", 7], not_in: ["y"], matches: "z" } },
        "a = 1 and a ≠ 2 and a < 3 and a ≤ 4 and a > 5 and a ≥ 6 and a in [x, 7] and a not in [y] and a matches z",
      ],
      "`in` with a single value": [{ a: { in: "x" } }, "a in [x]"],
      "two fields": [{ Verdict: { eq: "Pass" }, iter: { gte: 5 } }, "Verdict = Pass and iteration ≥ 5"],
      "a bare field": [{ Verdict: true }, "Verdict"],
      "`any`": [{ any: [{ Verdict: { eq: "Pass" } }, { iter: { gte: 5 } }] }, "Verdict = Pass or iteration ≥ 5"],
      "`any` beside another predicate, in brackets": [{ any: [{ a: { eq: 1 } }, { b: { eq: 2 } }], c: { eq: 3 } }, "(a = 1 or b = 2) and c = 3"],
      "`any` of one member needs none": [{ any: [{ a: { eq: 1 } }], c: { eq: 3 } }, "a = 1 and c = 3"],
      "an empty `any`: the runtime never takes it": [{ any: [] }, "never"],
      "the same beside a predicate": [{ any: [], c: { eq: 3 } }, "never and c = 3"],
      "a field named any": [{ any: { eq: 3 } }, "any = 3"],
      "a field that holds a list, bare": [{ tags: ["x"] }, "tags"],
      "a variable, off a Run": [{ iter: { gte: "$max_iter" } }, "iteration ≥ $max_iter"],
    },
    text,
  );
  // On a Run, an operand shows the value of its variable, a field never does (CORE-624).
  const values: Record<string, unknown> = { max_iter: 5, modes: "fast" };
  table(
    {
      "an operand": [{ iter: { gte: "$max_iter" } }, "iter ≥ 5"],
      "each item of a list": [{ mode: { in: ["$modes", "slow"] } }, "mode in [fast, slow]"],
      "the members of an `any`": [{ any: [{ iter: { gte: "$max_iter" } }, { a: { eq: 1 } }] }, "iter ≥ 5 or a = 1"],
      "a field named like a variable": [{ $max_iter: { eq: "fast" } }, "$max_iter = fast"],
    },
    (when) => clauseText(when, (field) => field, (operand) => resolveOperand(operand, (name) => values[name])),
  );
  expect(disjunctionText([["x", "y"], { a: { eq: 1 } }], (field) => field)).toBe('["x","y"] or a = 1');
});

it("marks the words that differ between two lines", () => {
  const show = (segments: WordSegment[]) => segments.map(({ text, changed }) => (changed ? `[${text}]` : text)).join("");
  table(
    {
      "two words": [["let a = 1;", "const a = 2;"], "[let] a = [1]; | [const] a = [2];"],
      "nothing": [["same()", "same()"], "same() | same()"],
      "everything, in one piece": [["abc", "xyz"], "[abc] | [xyz]"],
      "the indentation": [["  x", "    x"], "[  ]x | [    ]x"],
      "a new line": [["", "new"], " | [new]"],
      "a removed line": [["old", ""], "[old] | "],
      "a word put in the middle": [["a c", "a b c"], "a c | a [b ]c"],
      "a punctuation sign, not its neighbours": [["f(a)", "f[a]"], "f[(]a[)] | f[[]a[]]"],
      "the longest common part wins": [["a b c d", "b c d a"], "[a ]b c d | b c d[ a]"],
    },
    ([a, b]) => {
      const diff = wordDiff(a, b);
      expect([...diff.old, ...diff.new].every((segment) => segment.text)).toBe(true);
      return `${show(diff.old)} | ${show(diff.new)}`;
    },
  );
  // 400 tokens on a side are compared, 401 are not: a minified line would take too long.
  const line = (tokens: number) => ".".repeat(tokens);
  expect(wordDiff(line(400), `${line(399)}x`).new).toEqual([{ text: line(399), changed: false }, { text: "x", changed: true }]);
  expect(wordDiff(line(401), "x")).toEqual({ old: [{ text: line(401), changed: false }], new: [{ text: "x", changed: false }] });
  expect(wordDiff("", line(401))).toEqual({ old: [], new: [{ text: line(401), changed: false }] });
});

it("plays a gesture on several rows one after the other, a failure never stopping the rest", async () => {
  const items = ["a", "b", "c", "d"].map((id) => ({ id, label: id.toUpperCase() }));
  const journal: string[] = [];
  const boom = Object.assign(new Error("boom on b"), { status: 409 });
  const outcome = await runBulk(
    items,
    async (id) => {
      journal.push(`${id} starts`);
      await Promise.resolve();
      journal.push(`${id} ends`);
      if (id === "b") throw boom;
      if (id === "c") throw "not an Error";
    },
    (done, total) => journal.push(`${done}/${total}`),
  );
  expect(journal).toEqual(["0/4", "a starts", "a ends", "1/4", "b starts", "b ends", "2/4", "c starts", "c ends", "3/4", "d starts", "d ends", "4/4"]);
  expect(outcome).toEqual({
    total: 4,
    succeeded: [{ id: "a", label: "A", ok: true }, { id: "d", label: "D", ok: true }],
    failed: [
      { id: "b", label: "B", ok: false, error: "boom on b", cause: boom },
      { id: "c", label: "C", ok: false, error: "not an Error", cause: "not an Error" },
    ],
  });
  expect(outcome.failed[0].cause).toBe(boom);

  const never = vi.fn();
  expect(await runBulk([], never)).toEqual({ total: 0, succeeded: [], failed: [] });
  expect(never).not.toHaveBeenCalled();
});

type Row = { id: string; repo: string | null; project?: ProjectRef | null };
const rows = (...at: [id: string, repo: string | null, project?: ProjectRef | null][]): Row[] => at.map(([id, repo, project]) => ({ id, repo, project }));

it("groups rows by repository as soon as there are two", () => {
  const by = (list: Row[]) => groupByRepo(list, (r) => r.repo)?.map((g) => `${g.label} (${g.repoPath}): ${g.items.map((r) => r.id)}`) ?? null;
  const foo = rows(["live", "/repos/foo"], ["archived", "/repos/foo"]);
  table(
    {
      "no row": [[], null],
      "one repository": [foo, null],
      "one repository and rows without any": [rows(["a", "/repos/foo"], ["b", null]), null],
      "a second one, by path, the rows in their order": [
        [...foo, ...rows(["other", "/repos/bar"], ["last", "/repos/foo"])],
        ["bar (/repos/bar): other", "foo (/repos/foo): live,archived,last"],
      ],
      "the rows without a repository first, in one nameless group": [
        rows(["a", "/repos/foo"], ["b", "/repos/bar"], ["n1", null], ["n2", ""]),
        [" (): n1,n2", "bar (/repos/bar): b", "foo (/repos/foo): a"],
      ],
      "two repositories of the same name": [rows(["1", "/b/app"], ["2", "/a/app"]), ["a/app (/a/app): 2", "b/app (/b/app): 1"]],
    },
    by,
  );
  const three = ["/x/a/svc", "/y/a/svc", "/z/b/svc"];
  table(
    {
      "alone of its name": [["/home/u/maestro", ["/home/u/maestro", "/other/repo"]], "maestro"],
      "two of its name": [["/a/foo", ["/a/foo", "/b/foo"]], "a/foo"],
      "three, two of them in folders of the same name": [[three[0], three], "x/a/svc"],
      "the third as long as the others": [[three[2], three], "z/b/svc"],
      "the same path several times": [["/repos/foo", ["/repos/foo", "/repos/foo"]], "foo"],
      "slashes at the end": [["/a/foo/", ["/a/foo/", "/b/foo"]], "a/foo"],
      "a path not in the list": [["/a/foo", ["/b/foo"]], "a/foo"],
      "nothing but slashes to tell them apart": [["/a/foo", ["/a/foo/", "/a/foo"]], "/a/foo"],
      "no segment at all": [["/", ["/a"]], "/"],
    },
    ([path, all]) => repoGroupLabel(path as string, all as string[]),
  );
});

it("groups rows under the Projet recorded on them, else by repository", () => {
  const shop: ProjectRef = { id: "p1", name: "Shop" };
  const mobile: ProjectRef = { id: "p2", name: "Mobile" };
  const by = (list: Row[]) =>
    groupByProject(list, (r) => r.repo, (r) => r.project ?? null)?.map(
      (g) => `${g.kind} ${g.key}: ${g.label} ‹${g.title}› ${g.repoPath}${g.deleted ? "(deleted)" : ""}: ${g.items.map((r) => r.id)}`,
    ) ?? null;
  table(
    {
      "no row": [[], null],
      "one repository": [rows(["a", "/repos/foo"], ["b", "/repos/foo"]), null],
      "one repository and rows without any": [rows(["a", "/repos/foo"], ["b", null]), null],
      "two repositories, their rows in order": [
        rows(["z1", "/repos/zebra"], ["a1", "/repos/alpha"], ["z2", "/repos/zebra"]),
        ["path /repos/alpha: alpha ‹/repos/alpha› /repos/alpha: a1", "path /repos/zebra: zebra ‹/repos/zebra› /repos/zebra: z1,z2"],
      ],
      "a single Projet over all of them still shows, its repositories in the hover": [
        rows(["f", "/repos/front", shop], ["b", "/repos/back", shop], ["f2", "/repos/front", shop]),
        ["project project:p1: Shop ‹/repos/back, /repos/front› : f,b,f2"],
      ],
      "a Projet hides the names of its repositories: no suffix on the other": [
        rows(["f", "/a/app", shop], ["o", "/b/app"]),
        ["project project:p1: Shop ‹/a/app› : f", "path /b/app: app ‹/b/app› /b/app: o"],
      ],
      "two repositories of the same name": [
        rows(["1", "/b/app"], ["2", "/a/app"]),
        ["path /a/app: a/app ‹/a/app› /a/app: 2", "path /b/app: b/app ‹/b/app› /b/app: 1"],
      ],
      "one repository in two Projets and in none": [
        rows(["a", "/repos/shared", shop], ["b", "/repos/shared", mobile], ["c", "/repos/shared", null]),
        [
          "project project:p2: Mobile ‹/repos/shared› : b",
          "project project:p1: Shop ‹/repos/shared› : a",
          "path /repos/shared: shared ‹/repos/shared› /repos/shared: c",
        ],
      ],
      "two Projets of the same name, by identity": [
        rows(["b", "/r/2", { id: "p9", name: "Shop" }], ["a", "/r/1", shop]),
        ["project project:p1: Shop ‹/r/1› : a", "project project:p9: Shop ‹/r/2› : b"],
      ],
      "a Projet deleted since": [
        rows(["a", "/repos/a", { id: "gone", name: "Deleted project", deleted: true }]),
        ["project project:gone: Deleted project ‹/repos/a› (deleted): a"],
      ],
      "a Projet without a repository, and rows without either": [
        rows(["a", null, shop], ["b", null]),
        ["path :  ‹› : b", "project project:p1: Shop ‹› : a"],
      ],
      "by label, capitals first as the code units go": [
        rows(["1", "/repos/mmm"], ["2", "/repos/aaa", { id: "pz", name: "Zeta" }]),
        ["project project:pz: Zeta ‹/repos/aaa› : 2", "path /repos/mmm: mmm ‹/repos/mmm› /repos/mmm: 1"],
      ],
    },
    by,
  );
});

it("reads the inputs of a node off the arrows that reach it", () => {
  const pipeline: EditorPipelineDef = {
    name: "p",
    version: "1.0",
    variables: {},
    nodes: [
      { id: "sec", name: "Security" },
      { id: "perf", name: null },
      { id: "orch", name: "Orchestrator" },
      { id: "alone", name: "Alone" },
    ].map((n) => ({ ...n, type: "agent" as const, inputs: [], outputs: [], interactive: false })),
    edges: [
      { source: { node: "sec", port: "review" }, target: { node: "perf", port: "review" } }, // another node's
      { source: { node: "sec", port: "review" }, target: { node: "orch", port: "review" } },
      { source: { node: "perf", port: "review" }, target: { node: "orch", port: "review" }, repeated: true },
      { source: { node: "perf", ports: ["out", "review"] }, target: { node: "orch", port: "out" } },
      { source: { node: "orch", port: "lap" }, target: { node: "orch", port: "lap" } },
      { source: { node: "sec", port: "review" }, target: { node: "orch", port: "review" } },
      { source: { node: "gone", port: "note" }, target: { node: "orch", port: "note" } },
    ],
  };
  const inputs = (id: string) =>
    derivePooledInputs(pipeline, id).map(
      ({ name, repeated, sources }) =>
        `${name}${{ true: " (repeated)", false: "" }[`${repeated}`]}: ${sources.map((s) => `${s.label} <${s.nodeId}> ${s.port} #${s.edgeIndex}${s.sharedEdge ? " shared" : ""}`).join(", ")}`,
    );
  expect({ orch: inputs("orch"), perf: inputs("perf"), alone: inputs("alone") }).toEqual({
    orch: [
      "review (repeated): Security <sec> review #1, perf <perf> review #2, perf <perf> review #3 shared, Security <sec> review #5",
      "out: perf <perf> out #3 shared",
      "lap: Orchestrator <orch> lap #4",
      "note: gone <gone> note #6",
    ],
    perf: ["review: Security <sec> review #0"],
    alone: [],
  });
});

it("never opens the node editor on Start and End", () => {
  const markers = ["start", "end", { type: "start" }, { type: "end" }, "agent", "script", { type: "agent" }, null, undefined] as Parameters<typeof isStructuralMarker>[0][];
  expect(markers.map(isStructuralMarker)).toEqual([true, true, true, true, false, false, false, false, false]);
  const outside = { isEditingRun: false, hasRunStart: true, hasRunEnd: true };
  const inside = { ...outside, isEditingRun: true };
  table(
    {
      agent: [{ ...inside, nodeType: "agent" }, "node"],
      script: [{ ...outside, nodeType: "script" }, "node"],
      "no node": [{ ...outside, nodeType: null }, "node"],
      "Start outside a Run": [{ ...outside, nodeType: "start" }, "marker"],
      "End outside a Run": [{ ...outside, nodeType: "end" }, "marker"],
      "Start of a Run": [{ ...inside, hasRunEnd: false, nodeType: "start" }, "run-start"],
      "End of a Run": [{ ...inside, hasRunStart: false, nodeType: "end" }, "run-end"],
      "Start of a Run that does not say it": [{ ...inside, hasRunStart: false, nodeType: "start" }, "marker"],
      "End of a Run that does not say it": [{ ...inside, hasRunEnd: false, nodeType: "end" }, "marker"],
    },
    resolveNodeInspector,
  );
});

it("a new node's id: eight letters or digits, one per random byte", () => {
  vi.spyOn(crypto, "getRandomValues").mockImplementation((bytes) => (new Uint8Array(bytes!.buffer).set([0, 9, 10, 35, 36, 61, 62, 255]), bytes));
  expect(generateNodeId()).toBe("09AZaz07");
  vi.restoreAllMocks();
});
