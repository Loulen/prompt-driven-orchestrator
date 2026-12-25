import { afterEach, describe, expect, it, vi } from "vitest";
import * as refs from "../run/model/runRefs";
import type { DiffFile } from "../shared/generated/DiffFile";
import type { NodeState } from "../shared/generated/NodeState";
import type { ReviewComment } from "../shared/generated/ReviewComment";
import { at } from "../test/clock";
import { changed, comment, hunk, REFS, reviewRun, sha } from "../test/reviewPage";
import { table } from "../test/table";
import * as status from "./model/commentStatus";
import { draftsForPair, newDraftKey, readDrafts, writeDrafts } from "./model/drafts";
import { countsByPath, entryAt, mergeEntries, parseExcerpt, remapSummary } from "./model/entries";
import { extendDataOf } from "./model/fileComments";
import { allDirs, ancestorDirs, buildFileTree, byNumberRuns, treeOrder, visibleRows, type TreeNode } from "./model/fileTree";
import { allSeen, markSeen, readSeen, unreadCommentCount, writeSeen } from "./model/seen";
import { readViewed, viewedKey, writeViewed } from "./model/viewed";
import { deliveredSince } from "./store/useReviewLive";

/** The rules of the Review that a scenario only reaches by their corners, or that the canvas, the Runs list and the node panel read too. */
afterEach(() => (localStorage.clear(), vi.unstubAllGlobals(), vi.restoreAllMocks()));

const reply = (author: string, time: string, over = {}) => ({ author, text: "x", at: at(time), ...over });

describe("the address of a Review", () => {
  it("names a Run by its path alone", () => {
    table<string, string | null>(
      {
        "a Run": ["/runs/r1/review", "r1"],
        "with a slash": ["/runs/r1/review/", "r1"],
        "a name to decode": ["/runs/a%2Fb/review", "a/b"],
        "a Run's page": ["/runs/r1", null],
        "below it": ["/runs/r1/review/x", null],
        "above it": ["/x/runs/r1/review", null],
      },
      refs.reviewRunIdFromPath,
    );
  });

  it("keeps the pair only when it is not the Run's own, and the repository when it is not the primary", () => {
    const own = { from: "upstream", to: "worktree" };
    table<Parameters<typeof refs.reviewUrl>, string>(
      {
        "nothing": [["a/b"], "/runs/a%2Fb/review"],
        "the daemon's fallback": [["r1", { from: "fork", to: "tip" }], "/runs/r1/review"],
        "the Run's own": [["r1", own, own], "/runs/r1/review"],
        "the fallback, on a Run with its own": [["r1", { from: "fork", to: "tip" }, own], "/runs/r1/review?from=fork&to=tip"],
        "one side": [["r1", { to: "live:a" }], "/runs/r1/review?from=fork&to=live%3Aa"],
        "a secondary": [["r1", undefined, undefined, "api"], "/runs/r1/review?repo=api"],
        "a secondary and a pair": [["r1", { from: "x" }, undefined, "api"], "/runs/r1/review?repo=api&from=x&to=tip"],
      },
      (args) => refs.reviewUrl(...args),
    );
  });
});

it("the delivery a node offers to review: what it delivered, else its live branch while it works apart", () => {
  const node = (over: object) => ({ node_id: "impl", iter: 2, status: "running", ...over }) as NodeState;
  table<NodeState, string | null>(
    {
      delivered: [node({ status: "completed", delivery: { after: "x" } }), "Review this node's delivery: node:impl:2:before → node:impl:2:after"],
      "delivered, at work again": [node({ delivery: { after: "x" }, isolated_worktree: true }), "Review this node's delivery: node:impl:2:before → node:impl:2:after"],
      "at work apart": [node({ isolated_worktree: true }), "Review live changes: tip → live:impl"],
      "waiting, apart": [node({ status: "awaiting_user", isolated_worktree: true }), "Review live changes: tip → live:impl"],
      "at work in the Run's tree": [node({ isolated_worktree: false }), null],
      "at work, not known": [node({}), null],
      "over, nothing delivered": [node({ status: "completed", isolated_worktree: true }), null],
    },
    (n) => { const target = refs.nodeReviewTarget(n); return target && `${target.label}: ${target.pair.from} → ${target.pair.to}`; },
  );
  const [coder, critic] = REFS.deliveries;
  const of = (from: string, to: string) => refs.deliveryOfPair({ from, to }, REFS)?.node_id ?? null;
  expect([of("node:coder:1:before", "node:coder:1:after"), of("tip", "live:critic"), of("fork", "node:coder:1:after"), of("node:coder:1:before", "tip")]).toEqual(["coder", "critic", null, null]);
  expect([refs.pairOfDelivery(coder), refs.pairOfDelivery(critic), refs.pairOfDelivery({ ...critic, live: undefined })]).toEqual([{ from: "node:coder:1:before", to: "node:coder:1:after" }, { from: "tip", to: "live:critic" }, null]);
  expect([null, undefined, {}, { no_repo: false }, { no_repo: true }].map((run) => refs.runHasDiff(run))).toEqual([false, false, true, true, false]);
  expect([null, "", sha("a"), "pdo/run-r1", "abc"].map((ref) => refs.shortSha(ref))).toEqual(["", "", "aaaaaaa", "pdo/run-r1", "abc"]);
});

it("a change is handed to the diff component as the patch git would write, with the language of its file", () => {
  const file = changed("b.rs", [hunk([" a", "-b", "+c"], [3, 4], "fn x()"), hunk(["+d"], [0, 1])], { old_path: null });
  expect(refs.fileHunks(file)).toEqual(["--- /dev/null\n+++ b/b.rs\n@@ -3,2 +4,2 @@ fn x()\n a\n-b\n+c", "--- /dev/null\n+++ b/b.rs\n@@ -0,0 +1,1 @@\n+d"]);
  expect(refs.fileHunks({ ...file, old_path: "a.rs", new_path: null })[1]).toEqual("--- a/a.rs\n+++ /dev/null\n@@ -0,0 +1,1 @@\n+d");
  const names = ["a.ts", "a.tsx", "a.js", "a.jsx", "a.mjs", "a.rs", "a.py", "a.MD", "a.json", "a.yaml", "a.yml", "a.toml", "a.css", "a.html", "a.sh", "a.bash", "a.sql", "a.go", "a.java", ];
  expect(names.map((name) => refs.langOf(name)).join(" ")).toBe("typescript tsx javascript jsx javascript rust python markdown json yaml yaml toml css html bash bash sql go java");
  expect(["Makefile", "a.lock", "", null].map((name) => refs.langOf(name))).toEqual(["", "", "", ""]);
  const bar = (additions: number, deletions: number, over: Partial<DiffFile> = {}) => refs.miniBar(changed("x", [], { additions, deletions, ...over })).map((b) => b || "-").join("");
  expect([bar(1, 1), bar(9, 1), bar(1, 9), bar(3, 0), bar(5, 5, { binary: true }), bar(0, 0, { status: "renamed" }), bar(1, 0, { status: "renamed" })]).toEqual([
    "aaadd",
    "aaaaa",
    "adddd",
    "aaaaa",
    "-----",
    "-----",
    "aaaaa",
  ]);
});

describe("the tree of the files", () => {
  const draw = (nodes: TreeNode[], depth = 0): string[] => nodes.flatMap((n) => [`${" ".repeat(depth)}${n.name}${n.kind === "dir" ? `/ (${n.path})` : ` #${n.index}`}`, ...(n.kind === "dir" ? draw(n.children, depth + 1) : [])]);
  const paths = ["src/a/b/c.ts", "z.ts", "src/a/b/d/e.ts", "a1.ts", "lib/x/y/z.ts", "a10.ts", "a2.ts"];
  const tree = buildFileTree(paths);

  it("puts folders first, reads the numbers in the names, and joins the folders that hold one another alone", () => {
    expect(draw(tree)).toEqual(["lib/x/y/ (lib/x/y)", " z.ts #4", "src/a/b/ (src/a/b)", " d/ (src/a/b/d)", "  e.ts #2", " c.ts #0", "a1.ts #3", "a2.ts #6", "a10.ts #5", "z.ts #1"]);
    expect(treeOrder(paths, (p) => p)).toEqual(["lib/x/y/z.ts", "src/a/b/d/e.ts", "src/a/b/c.ts", "a1.ts", "a2.ts", "a10.ts", "z.ts"]);
    const pairs: [string, string][] = [["m2", "m10"], ["m02", "m2"], ["m2a", "m2b"], ["m2", "m2"], ["a", "a1"], ["1a", "a"], ["m10b2", "m10b10"], ["m010", "m9"], ["x", "x2y"], ["m0002", "m10"], ["m12", "m13"], ["m2", "m02"]];
    expect(pairs.map(([x, y]) => `${x} ${Math.sign(byNumberRuns(x, y)) < 0 ? "<" : byNumberRuns(x, y) > 0 ? ">" : "="} ${y}`)).toEqual([
      "m2 < m10",
      "m02 < m2",
      "m2a < m2b",
      "m2 = m2",
      "a < a1",
      "1a < a",
      "m10b2 < m10b10",
      "m010 > m9",
      "x < x2y",
      "m0002 < m10",
      "m12 < m13",
      "m2 > m02",
    ]);
  });

  it("shows what is unfolded, or what a filter keeps, whatever is folded", () => {
    const shown = (folded: string[], filter = "") => visibleRows(tree, new Set(folded), filter).map((r) => `${" ".repeat(r.depth)}${r.node.name}${r.node.kind === "dir" ? (r.open ? " v" : " >") : ""}`);
    expect([shown([]), shown(["src/a/b"]), shown(["src/a/b/d", "lib/x/y"]), shown(["src/a/b"], " E.TS "), shown([], "nothing")]).toEqual([
      ["lib/x/y v", " z.ts", "src/a/b v", " d v", "  e.ts", " c.ts", "a1.ts", "a2.ts", "a10.ts", "z.ts"],
      ["lib/x/y v", " z.ts", "src/a/b >", "a1.ts", "a2.ts", "a10.ts", "z.ts"],
      ["lib/x/y >", "src/a/b v", " d >", " c.ts", "a1.ts", "a2.ts", "a10.ts", "z.ts"],
      ["src/a/b v", " d v", "  e.ts"],
      [],
    ]);
    expect(allDirs(tree)).toEqual(["lib/x/y", "src/a/b", "src/a/b/d"]);
    expect(["src/a/b/d/e.ts", "src/a/b/c.ts", "z.ts", "src/a/b", "nowhere/x.ts"].map((path) => ancestorDirs(tree, path))).toEqual([["src/a/b", "src/a/b/d"], ["src/a/b"], [], [], []]);
  });
});

describe("the comments the app counts beside a Run", () => {
  const waiting = comment("a");
  const answered = comment("b", { replies: [reply("agent", "09:40"), reply("agent", "09:41")] as never });
  const proposed = comment("c", { proposal_pending: true, replies: [reply("agent", "09:42")] as never });
  const over = comment("d", { status: "resolved", replies: [reply("agent", "09:43")] as never });

  it("are the ones not resolved, coloured by the most pressing, said on hover", () => {
    table<[ReviewComment[] | undefined, Record<string, number>], unknown[]>(
      {
        "no comment": [[undefined, {}], [0, "pending", "Review"]],
        "all resolved": [[[over], {}], [0, "pending", "Review"]],
        "one waits": [[[waiting, over], {}], [1, "pending", "Review · 1 pending"]],
        "an answer to read": [[[waiting, answered], {}], [2, "unread", "Review · 2 pending, 1 unread reply"]],
        "the answer read": [[[waiting, answered], { b: 2 }], [2, "pending", "Review · 2 pending"]],
        "two to read, one to decide": [[[answered, proposed], { b: 1 }], [2, "proposed", "Review · 2 pending, 2 unread replies, 1 resolution proposed"]],
        "two to decide": [[[proposed, { ...proposed, id: "e" }], { c: 1, e: 1 }], [2, "proposed", "Review · 2 pending, 2 resolutions proposed"]],
      },
      ([comments, seen]) => [status.pendingCount(comments), status.pendingTone(comments, seen), status.reviewQuickAccessTitle(comments, seen)],
    );
  });

  it("are read up to the last answer seen, never less than before", () => {
    expect([allSeen(undefined), allSeen([waiting, answered], { b: 5, z: 1 }), allSeen([answered])]).toEqual([{}, { a: 0, b: 5, z: 1 }, { b: 2 }]);
    const seen = { b: 1 };
    expect([markSeen(seen, answered), markSeen({ b: 2 }, answered), markSeen(seen, waiting) === seen, unreadCommentCount([answered, over], {})]).toEqual([{ b: 2 }, { b: 2 }, true, 1]);
  });
});

it("the list puts the drafts first, then what waits for the reader, then what is open, then what is resolved, each in the order of the diff", () => {
  const sentOn = (id: string, line: number, over = {}) => ({ kind: "sent" as const, anchor: { path: "a.ts", side: "new" as const, line }, comment: comment(id, over) });
  const drafted = (line: number) => ({ kind: "draft" as const, anchor: { path: "a.ts", side: "new" as const, line }, draft: { key: `d${line}` } as never });
  const entries = [sentOn("resolved", 1, { status: "resolved" }), sentOn("open", 2), drafted(3), sentOn("proposed", 4, { proposal_pending: true }), sentOn("open too", 5), drafted(6)];
  expect(status.sortForSidebar(entries).map((e) => (e.kind === "draft" ? `draft ${e.anchor.line}` : e.comment.id))).toEqual(["draft 3", "draft 6", "proposed", "open", "open too", "resolved"]);
  // Each beside the line it speaks of, on the side of that line: the one taken away, or the one written.
  const beside = (side: "old" | "new", line: number, id: string) => ({ kind: "sent" as const, anchor: { path: "a.ts", side, line }, comment: comment(id, id === "done" ? { status: "resolved" } : {}) });
  const drawn = (showResolved: boolean) => {
    const { oldFile, newFile } = extendDataOf([beside("old", 1, "gone"), beside("new", 1, "written"), beside("old", 4, "done")] as never, showResolved);
    return [oldFile, newFile].map((file) => Object.entries(file).map(([line, { data }]) => `${line} ${(data as { comment: { id: string } }).comment.id}`));
  };
  expect([drawn(true), drawn(false)]).toEqual([[["1 gone", "4 done"], ["1 written"]], [["1 gone"], ["1 written"]]]);
  expect([1, 2, 7].map((line) => entryAt(entries, { path: "a.ts", side: "new", line })?.kind ?? null).concat([entryAt(entries, { path: "a.ts", side: "old", line: 1 })?.kind ?? null, entryAt(entries, { path: "b.ts", side: "new", line: 1 })?.kind ?? null])).toEqual([
    "sent",
    "sent",
    null,
    null,
    null,
  ]);
  const at_ = (path: string, side: string, line: number) => ({ key: `${path}:${side}:${line}`, path, side, line, from: "fork", to: "tip" });
  const merged = mergeEntries([at_("b.ts", "new", 9), at_("a.ts", "new", 2), at_("a.ts", "old", 2), at_("b.ts", "new", 5)] as never, [comment("rc-1", { path: "b.ts", line: 5 })], { from: "fork", to: "tip" }, ["a.ts", "b.ts"]);
  expect(merged.map((e) => (e.kind === "draft" ? e.draft.key : e.comment.id))).toEqual(["a.ts:old:2", "a.ts:new:2", "rc-1", "b.ts:new:5", "b.ts:new:9"]);
  expect([...countsByPath(merged)]).toEqual([["a.ts", { drafts: 2, sent: 0 }], ["b.ts", { drafts: 2, sent: 1 }]]);
  const moved = (n: number, gone: number) => remapSummary([drafted(1), sentOn("x", 1), ...Array.from({ length: n }, () => ({ ...sentOn("m", 1), movedFrom: 2 })), ...Array.from({ length: gone }, () => ({ ...sentOn("o", 1), outdated: true }))]);
  expect([moved(0, 0), moved(1, 0), moved(0, 1), moved(2, 3)]).toEqual([null, "1 comment moved", "1 outdated", "2 comments moved · 3 outdated"]);
});

it("nobody can be sent a comment once the Run is archived or its branch gone, and the page says which", () => {
  const gone = { ...REFS, refs: REFS.refs.map((r) => (r.id === "tip" ? { ...r, sha: null } : r)) };
  const why = (run: Parameters<typeof status.sendDisabledReason>[0], of: Parameters<typeof status.sendDisabledReason>[1]) => status.sendDisabledReason(run, of)?.slice(0, 40) ?? null;
  expect([why(null, gone), why(reviewRun(), REFS), why(reviewRun(), null), why(reviewRun(), { ...REFS, refs: [] }), why(reviewRun({ status: "archived" }), null), why(reviewRun(), gone)]).toEqual([
    null,
    null,
    null,
    null,
    "Run archived — branch pdo/run-r1 no long",
    "Run branch pdo/run-r1 no longer exists —",
  ]);
});

it("an author is a person, the manager or a node; a first line is cut to fit a folded thread", () => {
  table<[string, string?], string>(
    {
      you: [["user"], "you"], "you, by another word": [["you"], "you"], "you, named": [["user", "Ada"], "Ada"], manager: [["manager"], "manager"], agent: [["agent"], "manager"],
      "the manager for someone": [["agent", "Ada"], "Ada (agent) · manager"], "a node": [["coder"], "coder"], "a node for someone": [["coder", "Ada"], "Ada (agent) · coder"],
    },
    ([author, name]) => status.authorLabel(author, name),
  );
  const long = "x".repeat(44);
  expect(["\n\n  first \nsecond", long, `${long}y`, "", `${"x".repeat(43)} yy`].map((text) => status.firstWords(text))).toEqual(["first", long, `${long}…`, "", `${"x".repeat(43)}…`]);
});

it("the lines kept with a comment are read back with their numbers, the one it was on marked", () => {
  expect([parseExcerpt(undefined), parseExcerpt("  8 | a | b\n> 9 |\n 100 | \nnoise\n>10|x")]).toEqual([
    [],
    [{ no: 8, text: "a | b", marked: false }, { no: 9, text: "", marked: true }, { no: 100, text: "", marked: false }],
  ]);
});

it("a delivery missed while away is told for the node on display alone, which the Run may no longer hold", () => {
  const holds = (after?: string) => ({ nodes: { impl: { iter: 2, delivery: after ? { before: "a", after } : undefined } } }) as never;
  table<Parameters<typeof deliveredSince>, ReturnType<typeof deliveredSince>>(
    {
      "it delivered": [[holds(), holds("b"), "live:impl"], { nodeId: "impl", iter: 2 }],
      "it had already": [[holds("b"), holds("b"), "live:impl"], null],
      "not a live side": [[holds(), holds("b"), "tip"], null],
      "a node the Run does not hold": [[holds(), holds("b"), "live:gone"], null],
    },
    (args) => deliveredSince(...args),
  );
});

it("the foot of a comment names who acted last on it", () => {
  const alice = { kind: "human", name: "alice" } as never;
  const reply = { author: "agent", text: "x", at: at("09:40"), actor: alice };
  const acted: Record<string, object> = {
    resolved: { status: "resolved", resolved_at: at("09:50"), resolved_by_actor: alice },
    proposed: { proposal_pending: true, replies: [{ ...reply, proposes_resolution: true }] },
    reopened: { reopened_at: at("09:50"), reopened_by_actor: alice, replies: [reply] },
    declined: { reopened_at: at("09:50"), reopened_by_actor: alice, proposal_declined: true, replies: [reply] },
    replied: { replies: [reply] },
  };
  expect(Object.entries(acted).map(([, over]) => status.footerStatus(comment("c", over))).map((foot) => [foot.kind, "actor" in foot && foot.actor])).toEqual(Object.keys(acted).map((kind) => [kind, alice]));
});

it("what a browser keeps of a Review is per Run and per pair, and leaves nothing behind once empty", () => {
  const [here, other, api] = [{ from: "fork", to: "tip" }, { from: "tip", to: "live:a" }, { from: "fork", to: "tip", repo: "api" }];
  writeViewed("r1", here, new Set(["a"]));
  writeViewed("r1", other, new Set(["b", "c"]));
  writeViewed("r1", api, new Set(["d"]));
  expect([here, other, api, { from: "x", to: "y" }].map((pair) => [...readViewed("r1", pair)])).toEqual([["a"], ["b", "c"], ["d"], []]);
  expect([...readViewed("r2", here)]).toEqual([]);
  // One pair written by something else is dropped, the others are kept.
  const kept = JSON.parse(localStorage.getItem(viewedKey("r1"))!) as Record<string, unknown>;
  const [first, second] = Object.keys(kept);
  localStorage.setItem(viewedKey("r1"), JSON.stringify({ ...kept, [first]: "a", [second]: ["b", 3, null, "c"] }));
  expect([here, other, api].map((pair) => [...readViewed("r1", pair)])).toEqual([[], ["b", "c"], ["d"]]);
  for (const pair of [here, other, api]) writeViewed("r1", pair, new Set());
  writeSeen("r1", { a: 1 });
  expect([readSeen("r1"), readSeen("r2")]).toEqual([{ a: 1 }, {}]);
  writeSeen("r1", {});
  writeDrafts("r1", []);
  expect({ ...localStorage }).toEqual({});
  localStorage.setItem("pdo.review.seen.r1", JSON.stringify({ a: 2, b: "3", c: null }));
  expect(readSeen("r1")).toEqual({ a: 2 });
  for (const kept of ["null", "3", "[1, 2]", "{"]) {
    localStorage.setItem("pdo.review.seen.r1", kept);
    expect(readSeen("r1")).toEqual({});
  }
  for (const [kept, view, list] of [[null, "split", true], ["unified", "unified", true], ["closed", "split", false], ["x", "split", true]] as const) {
    localStorage.clear();
    if (kept) for (const key of ["pdo.review.view", "pdo.review.list"]) localStorage.setItem(key, kept);
    expect([refs.readView(), refs.readListOpen()]).toEqual([view, list]);
  }
  const none = { getItem: () => { throw new Error("off"); }, setItem: () => { throw new Error("off"); }, removeItem: () => { throw new Error("off"); } };
  refs.writeView("unified", none);
  refs.writeListOpen(true, none);
  writeSeen("r1", { a: 1 }, none);
  writeViewed("r1", here, new Set(["a"]), none);
  writeDrafts("r1", [], none);
  expect([refs.readView(none), refs.readListOpen(none), readSeen("r1", none), [...readViewed("r1", here, none)], readDrafts("r1", none)]).toEqual(["split", true, {}, [], []]);
});

it("a draft shows on the two refs it was written between, in its repository, and nowhere else", () => {
  const draft = (key: string, from: string, to: string, repo?: string) => ({ key, from, to, ...(repo ? { repo } : {}) }) as never;
  const drafts = [draft("here", "fork", "tip"), draft("same start", "fork", "live:a"), draft("same end", "live:a", "tip"), draft("elsewhere", "fork", "tip", "api")];
  const on = (repo: string | null) => draftsForPair(drafts, { from: "fork", to: "tip", repo }).map((d) => d.key);
  expect([on(null), on("api"), on("web")]).toEqual([["here"], ["elsewhere"], []]);
});

it("a draft has its own key, on a page served over plain HTTP too", () => {
  vi.stubGlobal("crypto", {});
  const keys = [newDraftKey(), newDraftKey()];
  expect([keys.every((key) => /^d-[a-z0-9]+-[a-z0-9]+$/.test(key)), new Set(keys).size]).toEqual([true, 2]);
  vi.stubGlobal("crypto", { randomUUID: () => "uuid" });
  expect(newDraftKey()).toBe("uuid");
});
