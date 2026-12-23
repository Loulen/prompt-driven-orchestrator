import { describe, expect, it } from "vitest";
import type { CloneJob } from "../shared/generated/CloneJob";
import type { DefaultSource } from "../shared/generated/DefaultSource";
import type { ProvisioningPlan } from "../shared/generated/ProvisioningPlan";
import { branch, remoteBranch, tracking } from "../test/workspaceDaemon";
import * as branches from "./model/branchSelect";
import { isRemoteUrl, progressLine, progressPercent } from "./model/clone";
import { defaultSourceRow, defaultSourceTitle, isDefaultSource } from "./model/defaultSource";
import * as env from "./model/envVars";
import { memberBranchOf, repoRoleOf, type Project } from "./model/project";
import { projectLookup, recordedProject } from "./model/projectLookup";
import { projectQuestions, projectRights, UNKNOWN_PROJECT_RIGHTS } from "./model/projectRights";
import * as projects from "./model/projectsSettings";
import { hasProvisioningRules, pathsOverlap, ruleLines, scopePrecedes } from "./model/provisioning";
import { conflictingPatternsOf, levelRuleCounts, patternPathCounts, provisioningSummary } from "./model/provisioningPlan";
import { shortPath } from "./model/syncSentences";

/**
 * The pure rules of the workspace, one table each: a row is `[what goes in, what comes
 * out]`, and the whole table is compared at once, so a broken rule prints every row it
 * gets wrong.
 */
function table<I, O>(rule: (input: I) => O, rows: [I, O][]) {
  expect(rows.map(([input]) => [input, rule(input)])).toEqual(rows);
}

describe("branches", () => {
  it("seeds the source branch: the daemon's default, else a local main, master or first, else a remote one", () => {
    const l = (...names: string[]) => names.map((n) => branch(n));
    const r = (...names: string[]) => names.map((n) => remoteBranch(n));
    const source = (name: string) => ({ name, kind: "remote" }) as DefaultSource;
    const seeds = (list: ReturnType<typeof l>, from?: DefaultSource) => branches.pickDefaultBranch(list, from);
    expect([
      seeds(l("main"), source("origin/develop")),
      seeds(l("master", "main"), source("HEAD")),
      seeds([...r("origin/main"), ...l("dev", "master")]),
      seeds([...r("origin/main"), ...l("dev", "topic")]),
      seeds(r("origin/dev", "origin/master", "origin/main")),
      seeds(r("origin/dev", "origin/master")),
      seeds(r("origin/dev", "origin/topic")),
      seeds([]),
    ]).toEqual(["origin/develop", "main", "master", "dev", "origin/main", "origin/master", "origin/dev", undefined]);
  });

  it("orders each group: main, master, then the latest tip, the name on a tie, the undated last", () => {
    const { locals, remotes } = branches.groupBranches([
      branch("undated"),
      branch("origin/mine", { last_commit_at: "2026-02-01T00:00:00Z" }), // the kind says local, not the name
      branch("old", { last_commit_at: "2026-01-01T00:00:00Z" }),
      remoteBranch("origin/feature/main", { last_commit_at: "2026-09-01T00:00:00Z" }),
      branch("zeta", { last_commit_at: "2026-09-01T00:00:00Z" }),
      branch("alpha", { last_commit_at: "2026-09-01T00:00:00Z" }),
      branch("master"),
      remoteBranch("origin/recent", { last_commit_at: "2026-09-02T00:00:00Z" }),
      remoteBranch("origin/garbled", { last_commit_at: "someday" }),
      remoteBranch("origin/main"),
      branch("main"),
    ]);
    expect(locals.map((b) => b.name)).toEqual(["main", "master", "alpha", "zeta", "origin/mine", "old", "undated"]);
    expect(remotes.map((b) => b.name)).toEqual(["origin/main", "origin/recent", "origin/feature/main", "origin/garbled"]);
  });

  it("filters on the name whatever the case, and marks the part that matched", () => {
    const list = [branch("Feature/login"), branch("main")];
    const names = (query: string) => branches.filterBranches(list, query).map((b) => b.name);
    table(names, [["", ["Feature/login", "main"]], ["  ", ["Feature/login", "main"]], [" FEAT ", ["Feature/login"]], ["x", []]]);
    const marked = (query: string) =>
      branches.highlightSegments("Feature/login", query).map((s) => (s.match ? `[${s.text}]` : s.text)).join("|");
    table(marked, [
      ["", "Feature/login"],
      ["x", "Feature/login"],
      ["feat", "[Feat]|ure/login"],
      [" LOGIN ", "Feature/|[login]"],
      ["/", "Feature|[/]|login"],
    ]);
  });

  it("reads the gap with the upstream, its label, and whether a fast-forward applies", () => {
    const read = (b: ReturnType<typeof branch> | undefined) => {
      const gap = branches.branchGap(b);
      return [gap, branches.gapLabel(gap), branches.canFastForward(b)];
    };
    expect([
      undefined,
      remoteBranch("origin/x", { upstream: "origin/x", ahead: 1, behind: 1 }),
      branch("x", { ahead: 1, behind: 1 }),
      tracking("x", null, 2),
      tracking("x", 2, null),
      tracking("x", 0, 0),
      tracking("x", 2, 0),
      tracking("x", 0, 3),
      tracking("x", 2, 3),
    ].map(read)).toEqual([
      [null, "", false],
      [null, "", false],
      [null, "", false],
      [{ kind: "unknown" }, "", false],
      [{ kind: "unknown" }, "", false],
      [{ kind: "level" }, "", false],
      [{ kind: "ahead", ahead: 2 }, "2↑", false],
      [{ kind: "behind", behind: 3 }, "3↓", true],
      [{ kind: "diverged", ahead: 2, behind: 3 }, "2↑ 3↓", false],
    ]);
  });

  it("states the freshness: the fetch first, then its failure, then the refs", () => {
    const at = "2026-09-18T12:00:00Z";
    const failed = { kind: "failed", message: "denied" } as const;
    const noRemote = { kind: "no_remote", message: "none" } as const;
    const state = (b: ReturnType<typeof branch> | undefined, fetching = false, fetchError: typeof failed | typeof noRemote | null = null) =>
      branches.syncState({ branch: b, fetching, fetchError, lastFetchAt: at });
    expect([
      state(tracking("x", 0, 3), true, failed),
      state(tracking("x", 0, 3), false, noRemote),
      state(tracking("x", 0, 3), false, failed),
      state(tracking("x", 0, 0), false, failed),
      state(undefined),
      state(remoteBranch("origin/x")),
      state(branch("x")),
      state(tracking("x", null, null)),
      state(tracking("x", 0, 0)),
      state(tracking("x", 0, 3)),
    ]).toEqual([
      { kind: "fetching" },
      { kind: "no-upstream", lastFetchAt: at, noRemote: true },
      { kind: "unknown", error: failed, lastFetchAt: at },
      { kind: "unknown", error: failed, lastFetchAt: at },
      { kind: "no-upstream", lastFetchAt: at },
      { kind: "remote", lastFetchAt: at },
      { kind: "no-upstream", lastFetchAt: at },
      { kind: "no-upstream", lastFetchAt: at },
      { kind: "level", upstream: "origin/x", lastFetchAt: at },
      { kind: "gap", gap: { kind: "behind", behind: 3 }, upstream: "origin/x", lastFetchAt: at },
    ]);
  });

  it("reads a refused fast-forward: its headline, benign or not, the daemon's words or not, a retry or not", () => {
    const read = (reason: string) => {
      const refusal = { reason, message: "words" } as Parameters<typeof branches.isBenignRefusal>[0];
      return [
        branches.refusalHeadline(reason),
        branches.isBenignRefusal(refusal),
        branches.showsRefusalMessage(refusal),
        branches.showsRefusalMessage({ ...refusal, message: "  " }),
        branches.isRetryableRefusal(refusal),
      ];
    };
    table(read, [
      ["dirty_tree", ["working tree not clean", false, false, false, true]],
      ["checked_out_elsewhere", ["checked out in another worktree", false, false, false, false]],
      ["diverged", ["the branch has diverged", false, true, false, false]],
      ["no_upstream", ["no tracking branch", true, false, false, false]],
      ["up_to_date", ["already up to date", true, false, false, false]],
      ["later_reason", ["the daemon refused", false, true, false, false]],
    ]);
    table(branches.fastForwardLabel, [
      ["a-branch-of-18-char", "Fast-forward a-branch-of-18-ch…"],
      ["exactly-18-chars-x", "Fast-forward exactly-18-chars-x"],
    ]);
  });

  it("describes the default source: its row in the list, and its title", () => {
    const now = Date.parse("2026-09-18T12:00:00Z");
    const source = (over: Partial<DefaultSource> = {}): DefaultSource => ({
      name: "origin/main", kind: "remote", local: "main", ahead_of_local: 0, last_commit_at: "2026-09-18T10:00:00Z", last_commit_subject: "tip", ...over,
    });
    const listed = remoteBranch("origin/main", { last_commit_subject: "listed" });
    expect([
      defaultSourceRow([listed], source()),
      defaultSourceRow([], source()),
      defaultSourceRow([], source({ name: "main", kind: "local_head" })),
      defaultSourceRow([listed], source({ name: "HEAD" })),
      defaultSourceRow([listed], null),
    ]).toEqual([
      listed,
      remoteBranch("origin/main", { last_commit_at: "2026-09-18T10:00:00Z", last_commit_subject: "tip" }),
      branch("main", { last_commit_at: "2026-09-18T10:00:00Z", last_commit_subject: "tip" }),
      null,
      null,
    ]);
    expect([isDefaultSource("origin/main", source()), isDefaultSource("main", source()), isDefaultSource("", source({ name: "" })), isDefaultSource("main", null)])
      .toEqual([true, false, false, false]);

    const idle = { fetching: false, fetchError: null, lastFetchAt: "2026-09-18T11:55:00Z" };
    const remote = "origin/main · default branch of the remote (origin/HEAD)";
    expect([
      defaultSourceTitle(source({ name: "main", kind: "local_head" }), idle, now),
      defaultSourceTitle(source({ kind: "fixed" }), { ...idle, fetching: true }, now),
      defaultSourceTitle(source(), { ...idle, fetchError: { kind: "failed", message: "x" } }, now),
      defaultSourceTitle(source(), idle, now),
      defaultSourceTitle(source({ ahead_of_local: 1 }), idle, now),
      defaultSourceTitle(source({ ahead_of_local: 4 }), { ...idle, lastFetchAt: null }, now),
      defaultSourceTitle(source({ local: null, ahead_of_local: 4 }), idle, now),
      defaultSourceTitle(source({ ahead_of_local: null }), idle, now),
    ]).toEqual([
      "main · no remote: the Run starts from the local HEAD of main",
      "origin/main · source branch fixed for this repository in the Project\nFetching…",
      `${remote}\nFetch failed: as of the last fetch`,
      `${remote}\nFetched 5 min ago · level with your local main`,
      `${remote}\nFetched 5 min ago · 1 commit ahead of your local main`,
      `${remote}\nNever fetched · 4 commits ahead of your local main`,
      `${remote}\nFetched 5 min ago`,
      `${remote}\nFetched 5 min ago`,
    ]);
  });

  it("shortens a path to its last two folders", () => {
    table(shortPath, [["/home/me/code/shop", "…/code/shop"], ["/me/shop", "/me/shop"], ["/shop", "/shop"]]);
  });
});

describe("clones", () => {
  it("tells the URL of a remote from a path, as the daemon does", () => {
    const urls = [
      "https://github.com/a/b.git", "http://h/x", "ssh://h/x", "git://h/x", "file:///srv/x", "git+ssh://h/x", "ssh+git://h/x",
      "HTTPS://H/x", "  https://h/x  ", "git@h:a/b", "git@h:x/",
    ];
    const others = [
      "", "/home/me/x", "h:x", "ftp://h/x", "git+https://h/x", "xhttps://h/x", "https://", "https:///", "git@h", "git@h:", "git@h://", "@h:x", "git@:x",
      "a/b@h:x", "git@h:a b",
    ];
    expect([...urls, ...others].filter(isRemoteUrl)).toEqual(urls);
  });

  it("writes the progress of a clone, and fills its bar: 90 % for the objects, the rest for the deltas", () => {
    const read = (progress: CloneJob["progress"]) => {
      const job = { progress } as CloneJob;
      return [progressLine(job), progressPercent(job)];
    };
    table(read, [
      [null, ["Starting the clone…", 0]],
      [{ phase: "Counting objects", percent: 50, size: null }, ["Counting objects · 50 %", 0]],
      [{ phase: "Receiving objects", percent: null, size: null }, ["Receiving objects", 0]],
      [{ phase: "Receiving objects", percent: 60, size: "38 MiB" }, ["Receiving objects · 60 % · 38 MiB", 54]],
      [{ phase: "Resolving deltas", percent: 50, size: null }, ["Resolving deltas · 50 %", 95]],
    ]);
  });
});

describe("declared variables", () => {
  const row = (over: Partial<env.EnvRow>): env.EnvRow => ({ key: over.name ?? "k", name: "", value: "", secret: false, stored: false, ...over });

  it("refuses a row that cannot be written, and says why", () => {
    const refusal = (rows: Partial<env.EnvRow>[]) => [...env.rowErrors(rows.map((r, i) => row({ ...r, key: `${i}` })))].map(([key, why]) => `${key}: ${why}`);
    const invalid = (name: string) => [`0: \`${name}\` is not a valid variable name (letters, digits and _, not starting with a digit)`];
    const reserved = (name: string) => [`0: \`${name}\` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared`];
    table(refusal, [
      [[{ name: "_A1", value: "x" }, { name: "plain" }, {}, { name: "PDO", value: "x" }], []],
      [[{ value: "x" }], ["0: A variable needs a name"]],
      [[{ stored: true }], ["0: A variable needs a name"]],
      [[{ name: "1A", value: "x" }], invalid("1A")],
      [[{ name: "A-B", value: "x" }], invalid("A-B")],
      [[{ name: "é", value: "x" }], invalid("é")],
      [[{ name: "PATH", value: "x" }], reserved("PATH")],
      [[{ name: "HOME", value: "x" }], reserved("HOME")],
      [[{ name: "PDO_X", value: "x" }], reserved("PDO_X")],
      [[{ name: "A", value: "x" }, { name: " A ", value: "y" }], ["1: `A` is declared twice"]],
      [[{ name: "S", secret: true }], ["0: Type the secret's value"]],
      [[{ name: "S", secret: true, override: true }], ["0: Type a value or remove the override"]],
      [[{ name: "S", secret: true, stored: true }], []],
      [[{ name: "S", stored: true }], ["0: Type a value to unmark the secret"]],
      [[{ name: "S", stored: true, value: "x" }], []],
    ]);
  });

  it("carries a layer to its rows and back, a stored secret going back without a value", () => {
    const layer = [
      { name: "DIR", value: "/x", secret: false },
      { name: "TOKEN", value: null, secret: true },
      { name: "NONE", value: null, secret: false },
    ];
    const rows = env.rowsOf(layer);
    expect(rows.map((r) => ({ ...r, key: undefined }))).toEqual([
      { name: "DIR", value: "/x", secret: false, stored: false },
      { name: "TOKEN", value: "", secret: true, stored: true },
      { name: "NONE", value: "", secret: false, stored: false },
    ]);
    expect(new Set([...rows, env.blankRow(), env.blankRow()].map((r) => r.key)).size).toBe(5);
    expect(env.toDeclared([...rows, env.blankRow(), row({ name: " NEW ", value: "v", secret: true })])).toEqual([
      layer[0],
      layer[1],
      { name: "NONE", value: "", secret: false },
      { name: "NEW", value: "v", secret: true },
    ]);
    const retyped = (secret: boolean) => env.toDeclared([{ ...rows[1], value: "typed", secret }]);
    expect([retyped(true), retyped(false)]).toEqual([true, false].map((secret) => [{ name: "TOKEN", value: "typed", secret }]));
    // A blank line alone changes nothing.
    expect([rows, [...rows, env.blankRow()], rows.slice(1)].map((r) => env.sameLayer(r, layer))).toEqual([true, true, false]);
  });

  it("merges the layers, the nearest winning, and sums them up", () => {
    const v = (name: string, value: string | null, secret = false) => ({ name, value, secret });
    const inherited = env.mergeInherited([
      { layer: "instance", vars: [v("A", "1"), v("S", null, true)] },
      { layer: "project", vars: [v("A", "2"), v("B", "3")] },
    ]);
    expect(inherited).toEqual([
      { ...v("A", "2"), layer: "project" },
      { ...v("S", null, true), layer: "instance" },
      { ...v("B", "3"), layer: "project" },
    ]);
    expect(inherited.map(env.overrideRow).map((r) => ({ ...r, key: undefined }))).toEqual([
      { name: "A", value: "2", secret: false, stored: false, override: true },
      { name: "S", value: "", secret: true, stored: false, override: true },
      { name: "B", value: "3", secret: false, stored: false, override: true },
    ]);
    const rows = [row({ name: " A ", value: "x" }), row({}), row({ stored: true })];
    expect(env.overriddenNames(rows)).toEqual(new Set(["A", ""]));
    expect([env.envSummary(inherited, rows, "Run"), env.envSummary([], [row({})], "Node")]).toEqual([
      "3 inherited (project, instance) · 2 set for this Run",
      "nothing inherited · none set for this Node",
    ]);
  });

  it("types a token over the selection, at the end without a caret", () => {
    const typed = ([start, end]: [number | null, number | null]) => env.insertToken("abcd", "{iter}", start, end);
    table(typed, [
      [[1, 3], { value: "a{iter}d", caret: 7 }],
      [[1, null], { value: "a{iter}bcd", caret: 7 }],
      [[null, null], { value: "abcd{iter}", caret: 10 }],
    ]);
  });
});

describe("Projects", () => {
  const p = (id: string, name: string, members: string[] = [], over: Partial<Project> = {}): Project => ({ id, name, members, ...over });
  const shop = p("p1", "Shop", ["/shop", "/api"], {
    primary_repo: "/shop",
    included: [{ path: "/api", read_only: true }, { path: "/gone", read_only: false }],
    source_branches: [{ path: "/api", branch: "develop" }, { path: "/gone", branch: "x" }],
  });
  const infra = p("p2", "Infra", ["/api", "/ops"]);
  const twin = p("p0", "Shop", ["/docs", "/ops"]);
  const all = [shop, infra, twin];

  it("reads the role and the fixed branch of a repository", () => {
    const read = (path: string) => [repoRoleOf(shop, path), memberBranchOf(shop, path)];
    table(read, [["/shop", ["primary", undefined]], ["/api", ["included_read_only", "develop"]], ["/gone", [null, undefined]]]);
    expect([
      repoRoleOf({ ...shop, included: [{ path: "/api", read_only: false }] }, "/api"),
      repoRoleOf(infra, "/ops"),
      memberBranchOf(infra, "/ops"),
      memberBranchOf(null, "/ops"),
    ]).toEqual(["included_read_write", "not_included", undefined, undefined]);
  });

  it("finds the Project of a path, and the one a Run recorded even once deleted", () => {
    const of = projectLookup(all);
    expect([of("/api"), of("/ops"), of("/nowhere")]).toEqual([{ id: "p1", name: "Shop" }, { id: "p2", name: "Infra" }, null]);
    const recorded = recordedProject([infra], [{ id: "p7", name: "Old" }, { id: "p2", name: "Stale" }] as Parameters<typeof recordedProject>[1]);
    expect([recorded("p2"), recorded("p7"), recorded("p8"), recorded(null), recordedProject([infra])("p7")]).toEqual([
      { id: "p2", name: "Infra" },
      { id: "p7", name: "Old (deleted)", deleted: true },
      null,
      null,
      null,
    ]);
  });

  it("asks what may be done, and reads the answers by Project", () => {
    expect(projectQuestions([infra])).toEqual([
      { resource: "project", verb: "create" },
      { resource: "repository", verb: "read" },
      { resource: "project", verb: "update", target: "p2" },
      { resource: "project", verb: "delete", target: "p2" },
      { resource: "repository", verb: "create", projects: ["p2"] },
      { resource: "repository", verb: "read", projects: ["p2"] },
    ]);
    const no = (sentence: string) => ({ decision: "deny" as const, reason: "no", sentence });
    const yes = { decision: "allow" as const };
    expect(projectRights([shop, infra], [no("create"), no("browse"), yes, yes, yes, yes, no("update"), no("delete"), no("clone"), no("read")])).toEqual({
      known: true,
      canCreate: false,
      canBrowse: false,
      readOnly: new Set(["p2"]),
      undeletable: new Set(["p2"]),
      readsRepositoriesOf: new Set(["p1"]),
      why: {
        create: "create",
        browse: "browse",
        update: new Map([["p2", "update"]]),
        delete: new Map([["p2", "delete"]]),
        createRepository: new Map([["p2", "clone"]]),
      },
    });
    expect(projectRights([shop], [])).toEqual({ ...UNKNOWN_PROJECT_RIGHTS, known: true, readsRepositoriesOf: new Set(["p1"]) });
  });

  it("sorts the Projects, counts their Runs, and names the others holding a repository", () => {
    expect(projects.sortedProjects([...all, p("p3", "checkout")]).map((x) => x.id)).toEqual(["p3", "p2", "p0", "p1"]);
    expect(all.map((x) => x.id)).toEqual(["p1", "p2", "p0"]);
    expect(projects.runCountByProject([{ project_id: "p1" }, {}, { project_id: null }, { project_id: "p1" }, { project_id: "p2" }]))
      .toEqual(new Map([["p1", 2], ["p2", 1]]));
    expect([projects.alsoIn(all, "p1", "/api"), projects.alsoIn(all, "p1", "/ops"), projects.alsoIn(all, "p2", "/nowhere")])
      .toEqual([["Infra"], ["Infra", "Shop"], []]);
    expect([0, 1, 2].map((n) => `${projects.repoCount(n)}, ${projects.runCount(n)}`)).toEqual(["0 repos, 0 runs", "1 repo, 1 run", "2 repos, 2 runs"]);
  });

  it("offers the repositories a Project does not hold yet, each once, from the Projects one reads", () => {
    expect(projects.recentToAdd(["/api", "/new", "/ops"], shop, ["/ops"])).toEqual(["/new"]);
    expect(projects.recentToAdd(["/api", "/new"], shop)).toEqual(["/new"]);
    expect(projects.repositoriesFromMyProjects([twin, shop, infra], shop, new Set(["p0", "p1", "p2"]))).toEqual([
      { path: "/ops", projectName: "Infra" },
      { path: "/docs", projectName: "Shop" },
    ]);
    expect(projects.repositoriesFromMyProjects(all, shop, new Set(["p2"]))).toEqual([{ path: "/ops", projectName: "Infra" }]);
  });

  it("reads where a new repository goes", () => {
    const under = (typed: string) => projects.newRepositoryTarget(typed, "/home/me/");
    table(under, [
      ["~/code/new/", { parent: "/home/me/code", name: "new" }],
      [" /srv/new ", { parent: "/srv", name: "new" }],
      ["/new", { parent: "/", name: "new" }],
      ["~", { parent: "/home", name: "me" }],
      ["~x/new", null],
      ["code/new", null],
      ["/", null],
      ["/srv/..", null],
      ["/srv/.", null],
      ["", null],
    ]);
    expect(projects.newRepositoryTarget("~/new", null)).toBeNull();
    table(projects.clonesFolderTarget, [
      [" new ", { parent: null, name: "new" }],
      ["", null],
      [".", null],
      ["..", null],
      ["a/b", null],
      ["a\\b", null],
    ]);
  });

  it("opens the panel on the group's Project, or on a draft of the group", () => {
    const group = { label: "code", key: "project:p1", repoPath: "/shop" };
    expect([
      projects.projectsEntryOf({ ...group, kind: "project" }),
      projects.projectsEntryOf({ ...group, kind: "path" }),
      projects.projectsEntryOf({ ...group, kind: "path", repoPath: "" }),
    ]).toEqual([{ projectId: "p1" }, { draft: { name: "code", members: ["/shop"] } }, { draft: { name: "code", members: [] } }]);
  });

  it("lists the branches a Project may fix: local names first, then the remotes' without their remote, no Run branch", () => {
    expect(projects.fixableBranches([
      remoteBranch("origin/HEAD"), remoteBranch("origin/main"), remoteBranch("origin/feat/x"), remoteBranch("origin/pdo/run-2"),
      branch("pdo/docs"), branch("pdo/run-1"), branch("main"),
    ])).toEqual(["main", "pdo/docs", "feat/x"]);
  });
});

describe("provisioning rules", () => {
  it("reads the lines typed, the order of the levels and the paths that overlap", () => {
    expect(ruleLines(" .env \n\n!x\n")).toEqual([".env", "!x"]);
    expect([{}, { copy: ["a"] }, { hardlink: ["a"] }, { symlink: ["a"] }].map((r) => hasProvisioningRules({ copy: [], hardlink: [], symlink: [], ...r })))
      .toEqual([false, true, true, true]);
    expect([scopePrecedes("instance", "project"), scopePrecedes("run", "run"), scopePrecedes("isolated_node", "run")]).toEqual([true, false, false]);
    const overlap = ([left, right]: [string[], string[]]) => pathsOverlap(left, right);
    table(overlap, [
      [[["a", "b"], ["c", "b"]], true],
      [[["a/x"], ["a"]], true],
      [[["a"], ["a/x"]], true],
      [[["ab"], ["a"]], false],
      [[["a"], ["ab"]], false],
      [[[], ["a"]], false],
    ]);
  });

  it("counts the resolved plan by pattern and level, sums it up, and points at the conflicting patterns of a level", () => {
    const rule = (scope: string, mode: string, pattern: string, paths: string[], excluded: string[] = []) => ({
      scope, mode, pattern, paths, unmatched: false, excluded_paths: excluded.map((relative_path) => ({ relative_path, excluded_by_scope: scope })),
    });
    const plan = {
      entries: [],
      rules: [
        rule("instance", "copy", ".env", [".env"], [".env.old"]),
        rule("run", "copy", "cache", ["cache"]),
        rule("run", "symlink", "ca*", ["cache", "cat"]),
        rule("run", "hardlink", "cat", ["cat"]),
        rule("project", "symlink", "c", ["cache"]),
      ],
      conflicts: [{ scope: "run", relative_path: "cache", modes: ["copy", "symlink"] }],
    } as unknown as ProvisioningPlan;
    const rules = { copy: ["a"], hardlink: ["b", "c"], symlink: ["d"] };

    expect(patternPathCounts(plan)).toEqual({ copy: new Map([[".env", 2], ["cache", 1]]), hardlink: new Map([["cat", 1]]), symlink: new Map([["ca*", 2], ["c", 1]]) });
    const planned = levelRuleCounts(plan, "run", rules);
    const unplanned = levelRuleCounts(null, "run", rules);
    expect([[...planned], [...unplanned]]).toEqual([
      [["instance", 1], ["project", 1], ["run", 3], ["isolated_node", 0]],
      [["instance", 0], ["project", 0], ["run", 4], ["isolated_node", 0]],
    ]);
    const scoped = [
      { scope: "instance" as const, rules },
      { scope: "run" as const, rules },
      { scope: "isolated_node" as const, rules },
    ];
    expect([
      provisioningSummary(plan, false, "run", planned, scoped),
      provisioningSummary(null, false, "run", unplanned, scoped),
      provisioningSummary(null, false, "instance", new Map(), scoped),
      provisioningSummary(null, false, "run", new Map(), undefined),
      provisioningSummary(null, true, "run", unplanned, scoped),
    ]).toEqual(["2 inherited · 3 at this level", "4 inherited · 4 at this level", "none", "none", "4 at this level · inherited unknown"]);
    expect(conflictingPatternsOf(plan, "run")).toEqual({ copy: new Set(["cache"]), hardlink: new Set(), symlink: new Set(["ca*"]) });
    expect(conflictingPatternsOf(plan, "project")).toEqual(conflictingPatternsOf(null, "run"));
  });
});
