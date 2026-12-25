import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { ReviewRepos } from "../shared/generated/ReviewRepos";
import { type Asked, later, settle, Status } from "../test/daemon";
import { aroundEachReview, at, card, changed, click, comment, diffOf, eyes, hint, hunk, key, look, openReview, part, plus, press, reads, REFS, review, reviewRun, sent, settled, sha, type } from "../test/reviewPage";

/** The Review page (ADR-0067): which two refs it compares, the files between them, and how one goes through them. */
aroundEachReview();

const address = () => location.pathname + location.search;
const list = () => [...screen.queryAllByRole("tree")].flatMap((tree) => [...tree.querySelectorAll<HTMLElement>(".rv-row")]).map((el) => `${"  ".repeat((parseInt(el.style.paddingLeft) - 6) / 12)}${look(el).join(" ")}${el.dataset.current === "true" ? " <-" : ""}`);
const heads = (titles = false) => screen.queryAllByTestId("review-file-header").map((el) => look(el, titles).join(" "));
const pickers = () => [part("review-from").join(), part("review-to").join()];
const pair = (from: string, to: string) => `?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`;
/** What the page says of the delivery it compares, but the pair it goes back to. */
const chip = () => part("review-delivery-chip").map((l) => l.replace(/ \(\w+ → \w+\)\]$/, "]"));
const asked = (of: RegExp) => review.asked(of).map((r) => r.replace("GET /runs/r1/", ""));

it("opens on the whole Run: its facts, its files as a tree, the change of each, and nothing asked twice", async () => {
  await openReview("", { run: reviewRun({ source_branch: "main" } as never), files: { "fork:src/main.tsx": "one\ntwo\n", "tip:src/main.tsx": "one\nTWO\nthree\n", "tip:docs/guide.md": "# Guide\n" } });
  expect([look(screen.getByTestId("review-page"), true), document.title, address(), review.asked(/^GET \/runs\/r1/)]).toEqual([
    [
      "<icon>Review",
      "[Nightly ship · r1]‹Back to the Run · ship · r1› <git-branch>main‹Source branch› <file-diff> 2 files +3 −1 [off <message-square> 0 comments]‹Jump to the next comment ( c / C )› [<x> Back to the app]",
      "[on <panel-left> Hide file list]",
      "[Fork point aaaaaaa <chevron-down>]",
      "[<arrow-left-right> Swap source and destination]",
      "[Run tip bbbbbbb <chevron-down>]",
      "0/2 viewed‹Files marked Viewed in this browser›",
      "[on <columns2> Split] [<rows3> Unified]‹Remembered on this browser›",
      "[<chevrons-down-up> Collapse all / expand all] <square-arrow-out-up-right>‹Open in a new tab — the URL carries the pair›",
      "[<panel-left-close> Hide file list]",
      "<search> {Filter files (/): (Filter files)}‹Filter files (/)›",
      "2‹Files› [<chevrons-down-up> Collapse all folders]",
      "[<chevron-down> <folder-open> docs]‹docs/› [A guide.md +1 −0]‹docs/guide.md› [<chevron-down> <folder-open> src]‹src/› [M main.tsx +2 −1]‹src/main.tsx›",
      "Comments",
      "None yet",
      "[<chevron-down> A‹Added› docs/ guide.md‹docs/guide.md›] +1 −0 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref›",
      "{Viewed docs/guide.md}Viewed‹Viewed (v)›",
      "old line number old line content",
      "new line number new line content",
      "[+]",
      "1",
      "+ # Guide",
      "[<chevron-down> M‹Modified› src/ main.tsx‹src/main.tsx›] +2 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref›",
      "{Viewed src/main.tsx}Viewed‹Viewed (v)›",
      "old line number old line content",
      "[+]",
      "1",
      "one",
      "[+]",
      "2",
      "- two",
      "new line number new line content",
      "[+]",
      "1",
      "one",
      "[+]",
      "2",
      "+ TWO",
      "[+]",
      "3",
      "+ three",
    ],
    "Review · ship · r1",
    "/runs/r1/review",
    [
      "GET /runs/r1",
      "GET /runs/r1/refs",
      "GET /runs/r1/review/repos",
      "GET /runs/r1",
      "GET /runs/r1/diff/structured",
      "GET /runs/r1/file?path=docs/guide.md&ref=tip",
      "GET /runs/r1/file?path=src/main.tsx&ref=fork",
      "GET /runs/r1/file?path=src/main.tsx&ref=tip",
    ],
  ]);
});

it("each kind of change has its card: added, deleted, renamed, copied, binary, empty; the tree sorts folders first, numbers as numbers", async () => {
  const one = [hunk([" kept", "-gone", "+new"])];
  const files = [
    changed("src/m10/a.ts", one), changed("src/m2/a.ts", one), changed("src/m2/deep/er/b.ts", [hunk(["+x"], [0, 1])], { status: "added", old_path: null }),
    changed("old.ts", [hunk(["-x"], [1, 0])], { status: "deleted", new_path: null }), changed("lib/new-name.ts", [], { status: "renamed", old_path: "lib/name.ts" }),
    changed("lib/both.ts", one, { status: "renamed", old_path: "lib/was.ts" }), changed("lib/twin.ts", one, { status: "copied", old_path: "lib/one.ts" }), changed("logo.png", [], { binary: true }), changed("mode.sh", []),
  ];
  await openReview("", { diffs: { "*": diffOf(files) } });
  expect([list(), heads(true), part("review-stats"), [...document.querySelectorAll<HTMLElement>("[data-testid=review-file-row]:not([data-path='mode.sh']) .rv-mbar")].map((bar) => [...bar.children].map((i) => (i as HTMLElement).dataset.k).join(" "))]).toEqual([
    [
      "[<chevron-down> <folder-open> lib]",
      "  [R both.ts +1 −1] <-",
      "  [R new-name.ts →]",
      "  [A twin.ts +1 −1]",
      "[<chevron-down> <folder-open> src]",
      "  [<chevron-down> <folder-open> m2]",
      "    [<chevron-down> <folder-open> deep/er]",
      "      [A b.ts +1 −0]",
      "    [M a.ts +1 −1]",
      "  [<chevron-down> <folder-open> m10]",
      "    [M a.ts +1 −1]",
      "[M logo.png bin]",
      "[M mode.sh +0 −0]",
      "[D old.ts +0 −1]",
    ],
    [
      "[<chevron-down> R‹Renamed› lib/was.ts → lib/ both.ts‹lib/was.ts → lib/both.ts›] +1 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed lib/both.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> R‹Renamed› lib/name.ts → lib/ new-name.ts‹lib/name.ts → lib/new-name.ts›] renamed [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed lib/new-name.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> A‹Added› lib/ twin.ts‹lib/twin.ts›] +1 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed lib/twin.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> A‹Added› src/m2/deep/er/ b.ts‹src/m2/deep/er/b.ts›] +1 −0 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed src/m2/deep/er/b.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> M‹Modified› src/m2/ a.ts‹src/m2/a.ts›] +1 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed src/m2/a.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> M‹Modified› src/m10/ a.ts‹src/m10/a.ts›] +1 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed src/m10/a.ts}Viewed‹Viewed (v)›",
      "[<chevron-down> M‹Modified› logo.png‹logo.png›] binary [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed logo.png}Viewed‹Viewed (v)›",
      "[<chevron-down> M‹Modified› mode.sh‹mode.sh›] +0 −0 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed mode.sh}Viewed‹Viewed (v)›",
      "[<chevron-down> D‹Deleted› old.ts‹old.ts›] +0 −1 [<copy> Copy path]‹Copy path› {Viewed old.ts}Viewed‹Viewed (v)›",
    ],
    ["<file-diff> 9 files +5 −5"],
    ["a a a d d", "    ", "a a a d d", "a a a a a", "a a a d d", "a a a d d", "    ", "d d d d d"],
  ]);
  expect([...document.querySelectorAll<HTMLElement>("[data-testid=review-file]")].map((el) => [el.dataset.path, el.dataset.collapsed, el.dataset.content, look(el.querySelector("[data-testid=review-file-body]") ?? document.createElement("p")).filter((l) => !/line number/.test(l)).join(" | ")])).toEqual([
    ["lib/both.ts", "false", "ready", "[+] | 1 | kept | [+] | 2 | - gone | [+] | 1 | kept | [+] | 2 | + new"],
    ["lib/new-name.ts", "false", "idle", "Renamed without changes"],
    ["lib/twin.ts", "false", "ready", "[+] | 1 | kept | [+] | 2 | - gone | [+] | 1 | kept | [+] | 2 | + new"],
    ["src/m2/deep/er/b.ts", "false", "ready", "[+] | 1 | + x"],
    ["src/m2/a.ts", "false", "ready", "[+] | 1 | kept | [+] | 2 | - gone | [+] | 1 | kept | [+] | 2 | + new"],
    ["src/m10/a.ts", "false", "ready", "[+] | 1 | kept | [+] | 2 | - gone | [+] | 1 | kept | [+] | 2 | + new"],
    ["logo.png", "false", "idle", "Binary file, not shown"],
    ["mode.sh", "false", "idle", "No content changes"],
    ["old.ts", "false", "ready", "[+] | 1 | - x"],
  ]);
  expect(asked(/file\?/)).toEqual([
    "file?path=lib/was.ts&ref=fork",
    "file?path=lib/both.ts&ref=tip",
    "file?path=lib/one.ts&ref=fork",
    "file?path=lib/twin.ts&ref=tip",
    "file?path=src/m2/deep/er/b.ts&ref=tip",
    "file?path=src/m2/a.ts&ref=fork",
    "file?path=src/m2/a.ts&ref=tip",
    "file?path=src/m10/a.ts&ref=fork",
    "file?path=src/m10/a.ts&ref=tip",
    "file?path=old.ts&ref=fork",
  ]);
  // A folder among others folds alone, and comes back as it was.
  const whole = list();
  const m2 = () => fireEvent.click(screen.getAllByTestId("review-dir-row").find((el) => el.dataset.path === "src/m2")!);
  m2();
  await settled();
  const folded = list();
  m2();
  await settled();
  expect([folded, list()]).toEqual([[...whole.slice(0, 5), "  [<chevron-right> <folder> m2]", ...whole.slice(9)], whole]);
  // All of them at once: those inside go with the one that holds them.
  await click("review-dirs-toggle");
  expect(list()).toEqual(["[<chevron-right> <folder> lib]", "[<chevron-right> <folder> src]", ...whole.slice(11)]);
});

it("the unchanged lines around a change unfold once the two versions of the file are read, on either side", async () => {
  const lines = (word: string) => Array.from({ length: 60 }, (_, i) => (i === 29 ? word : `line ${i + 1}`)).join("\n");
  const file = changed("a.ts", [hunk([" line 29", "-old", "+new", " line 31"], [29, 29])]);
  const rows = () => [...card("a.ts").querySelectorAll("tr[data-line]")].map((row) => row.textContent!.replace("+", ""));
  const steps: unknown[] = [];
  for (const view of ["split", "unified"]) {
    localStorage.clear();
    await openReview("", { diffs: { "*": diffOf([file]) }, files: { "fork:a.ts": lines("old"), "tip:a.ts": lines("new") } });
    if (view === "unified") await press("Unified");
    const unfold = () => [...card("a.ts").querySelectorAll<HTMLElement>("[data-title^=Expand]")].map((el) => el.dataset.title);
    steps.push([view, unfold(), rows()]);
    for (const title of ["Expand Up", "Expand Down"]) {
      fireEvent.click(card("a.ts").querySelector(`[data-title="${title}"]`)!);
      await settled();
      steps.push([rows().length, rows()[0], rows().at(-2), unfold()]);
    }
  }
  expect(steps).toEqual([
    ["split", ["Expand Up", "Expand Down"], ["@@ -29,3 29,3 @@", "29 line 29", "30-old", "31 line 31", "", " ", "29 line 29", "30+new", "31 line 31", " "]],
    [64, "1 line 1", "31 line 31", ["Expand Down"]],
    [120, "1 line 1", "59 line 59", []],
    ["unified", ["Expand Up", "Expand Down"], ["@@ -29,3 29,3 @@", "2929 line 29", "30-old", "30+new", "3131 line 31", ""]],
    [33, "11 line 1", "3131 line 31", ["Expand Down"]],
    [61, "11 line 1", "5959 line 59", []],
  ]);
});

it("says why there is nothing to read: the same ref, no change, no repository, archived, gone, or an error one may try again", async () => {
  const screens: Record<string, unknown> = {};
  const now = (name: string) => (screens[name] = [part("review-main"), asked(/^GET \/runs\/r1\/(diff|refs|review)/), part("review-bar").length]);
  await openReview(pair("tip", "tip"));
  now("the same ref");
  await openReview("", { diffs: { "*": diffOf([]) } });
  now("no change");
  await openReview("", { run: reviewRun({ no_repo: true }) });
  now("no repository");
  await openReview("", { run: reviewRun({ status: "archived" }) });
  now("archived");
  expect(look(screen.getByTestId("review-refpair").parentElement!).join(" ")).toEqual("[on <panel-left> Hide file list] [off Fork point aaaaaaa <chevron-down>] [off <arrow-left-right> Swap source and destination] [off Run tip bbbbbbb <chevron-down>] [on <columns2> Split] [<rows3> Unified] [off <chevrons-down-up> Collapse all / expand all] <square-arrow-out-up-right>");
  await openReview("", { diffs: { "*": new Status(404, { error: "no branch" }) } });
  now("gone");
  await openReview("", { diffs: { "*": new Status(500, { error: "git is broken" }) } });
  now("an error");
  review.state.diffs = { "*": diffOf([changed("a.ts")]) };
  await press("Retry");
  now("tried again");
  const slow = later(diffOf([changed("a.ts")]));
  await openReview("", {}, { "GET /runs/*/diff/structured": slow.answer });
  now("on its way");
  slow.release();
  expect(screens).toEqual({
    "the same ref": [["≡", "Nothing to compare", "Source and destination are the same ref. Pick another destination."], ["refs", "review/repos"], 7],
    "no change": [["≡", "No changes", "The two refs have identical trees."], ["refs", "review/repos", "diff/structured"], 6],
    "no repository": [["<folder-x>", "This Run has no repository", "It worked in a scratch folder: no branch, no diff to review. Its artifacts are on the Run."], [], 1],
    "archived": [["<archive>", "Diff not preserved for archived runs", "The run branch was deleted at cleanup."], ["refs", "review/repos"], 6],
    "gone": [["Run branch not found", "no branch", "[Retry]"], ["refs", "review/repos", "diff/structured"], 6],
    "an error": [["Could not load the diff", "git is broken", "[Retry]"], ["refs", "review/repos", "diff/structured"], 6],
    "tried again": [
      [
        "[<chevron-down> M a.ts] +2 −1 [<copy> Copy path] <square-arrow-out-up-right>",
        "{Viewed a.ts}Viewed",
        "old line number old line content",
        "[+]",
        "1",
        "one",
        "[+]",
        "2",
        "- two",
        "new line number new line content",
        "[+]",
        "1",
        "one",
        "[+]",
        "2",
        "+ TWO",
        "[+]",
        "3",
        "+ three",
      ],
      ["refs", "review/repos", "diff/structured", "refs", "review/repos", "diff/structured"],
      7,
    ],
    "on its way": [["Loading diff…"], ["refs", "review/repos", "diff/structured"], 6],
  });

  await openReview("", {}, { "GET /runs/*": new Status(404, { error: "no run r1" }) });
  expect(look(screen.getByTestId("review-page"))).toEqual(["Run not found", "no run r1", "Back to the app"]);
});

it("a Run whose branch is gone is still read, and says it cannot be answered", async () => {
  const refs = { "": { ...REFS, refs: REFS.refs.map((r) => (r.id === "tip" ? { ...r, sha: null } : r)) } };
  await openReview("", { refs, run: reviewRun({ review_comments: [comment("rc-1", { delivery: { state: "exited" } as never })] }) });
  expect([part("review-branch-gone"), look(screen.getByTestId("review-comment-delivery"), true)]).toEqual([
    ["⚠ Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled."],
    ["<circle-alert> The manager exited before answering. Open the Run [off <rotate-cw> Send again]"],
  ]);
  await click("review-comment-resend");
  await plus(3);
  expect([part("review-toast"), sent(), part("review-comment-editor", true).at(-1)]).toEqual([
    ["(no review-toast)"],
    [],
    "[Cancel]‹Cancel (Esc)› [off Send now]‹Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled.› [off Save draft]‹Save as draft (Ctrl+Enter); Markdown›",
  ]);
  // A draft may still be written; it is sent by none of its buttons.
  await type(screen.getByTestId("review-editor-text"), "Late");
  await click("review-editor-save");
  expect([look(screen.getAllByTestId("review-comment").at(-1)!, true).at(-1), part("review-send-bar", true)]).toEqual([
    "Only in this browser until sent.‹Only in this browser until sent.› [off <send> Send to manager]‹Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled.›",
    [
      "1 draft 1 already sent [main.tsx:R3]‹Late› Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled.‹Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled.› [off <send> Send all to manager]‹Run branch pdo/run-r1 no longer exists — nothing for the manager to act on. Comments stay readable; sending is disabled.›",
    ],
  ]);
});

it("the two refs are picked from the Run's own and from what each node delivered; the address keeps them", async () => {
  await openReview();
  const from = () => part("review-ref-popover-from", true);
  await click("review-from");
  expect([from(), pickers(), await hint(screen.getByTestId("review-from"))]).toEqual([
    [
      "<search> {Filter refs by node or sha…: (Filter refs by node or sha…)}",
      "Run",
      "[on <check> Fork point aaaaaaa]‹aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa›",
      "[off Run tip · pdo/run-r1 bbbbbbb]‹Already used on the other side›",
      "Deliveries",
      "[Coder coder iter 1 delivered]‹Review this delivery: before → after›",
      "[beforeaaaaaaa]‹node:coder:1:before›",
      "[afterbbbbbbb]‹node:coder:1:after›",
      "[Critic critic iter 1 running]‹Review the live branch: Run tip → live›",
      "[off beforebbbbbbb]‹Already used on the other side›",
      "[livepdo/sub-r1-critic]‹live:critic›",
    ],
    ["[Fork point aaaaaaa <chevron-down>]", "[Run tip bbbbbbb <chevron-down>]"],
    ["Fork point · aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"],
  ]);
  expect(document.activeElement).toBe(screen.getByTestId("review-ref-filter-from"));
  const said = [];
  for (const words of ["CRITIC", "bbbb", "zz"]) {
    await type(screen.getByTestId("review-ref-filter-from"), words);
    said.push(from().filter((l) => l.startsWith("[") || /iter/.test(l)));
  }
  expect(said).toEqual([
    ["[Critic critic iter 1 running]‹Review the live branch: Run tip → live›", "[off beforebbbbbbb]‹Already used on the other side›", "[livepdo/sub-r1-critic]‹live:critic›"],
    ["[off Run tip · pdo/run-r1 bbbbbbb]‹Already used on the other side›"],
    [],
  ]);
  // Closed by Escape, by a click elsewhere, by its own button; it opens blank again.
  await key({ key: "Escape" }, document.activeElement!);
  const closed = [from()];
  await click("review-from");
  closed.push([from()[0]]);
  fireEvent.mouseDown(document.body);
  await settled();
  closed.push(from());
  await click("review-from");
  await click("review-from");
  closed.push(from());
  expect(closed).toEqual([["(no review-ref-popover-from)"], ["<search> {Filter refs by node or sha…: (Filter refs by node or sha…)}"], ["(no review-ref-popover-from)"], ["(no review-ref-popover-from)"]]);

  await click("review-from");
  await click("review-ref-option-node:coder:1:after");
  expect([from(), address(), pickers(), reads(), part("review-reset", true), screen.getByTestId("review-reset").getAttribute("aria-label")]).toEqual([
    ["(no review-ref-popover-from)"],
    "/runs/r1/review?from=node%3Acoder%3A1%3Aafter&to=tip",
    ["[node Coder · iter 1 · after bbbbbbb <chevron-down>]", "[Run tip bbbbbbb <chevron-down>]"],
    ["GET /runs/r1/diff/structured", "GET /runs/r1/diff/structured?from=node:coder:1:after&to=tip"],
    ["[<rotate-ccw>Fork point → Run tip]"],
    "Back to the default pair · Fork point → Run tip",
  ]);
  await click("review-to");
  await click("review-ref-option-node:coder:1:after");
  await click("review-ref-option-live:critic");
  expect(reads().at(-1)).toEqual("GET /runs/r1/diff/structured?from=node:coder:1:after&to=live:critic");
  expect([address(), pickers(), await hint(screen.getByTestId("review-to")), chip(), screen.getByTestId("review-open-new-tab").getAttribute("href")]).toEqual([
    "/runs/r1/review?from=node%3Acoder%3A1%3Aafter&to=live%3Acritic",
    ["[node Coder · iter 1 · after bbbbbbb <chevron-down>]", "[node Critic · iter 1 · live pdo/sub-r1-critic <chevron-down>]"],
    ["Critic · iter 1 · live"],
    ["(no review-delivery-chip)"],
    "/runs/r1/review?from=node%3Acoder%3A1%3Aafter&to=live%3Acritic",
  ]);
  await press("Swap source and destination");
  expect([address(), pickers()]).toEqual([
    "/runs/r1/review?from=live%3Acritic&to=node%3Acoder%3A1%3Aafter",
    ["[node Critic · iter 1 · live pdo/sub-r1-critic <chevron-down>]", "[node Coder · iter 1 · after bbbbbbb <chevron-down>]"],
  ]);
  await click("review-reset");
  expect([address(), pickers(), part("review-reset"), screen.getByTestId("review-open-new-tab").getAttribute("href")]).toEqual([
    "/runs/r1/review",
    ["[Fork point aaaaaaa <chevron-down>]", "[Run tip bbbbbbb <chevron-down>]"],
    ["(no review-reset)"],
    "/runs/r1/review",
  ]);
  // A delivery taken whole, then the whole Run again.
  await click("review-to");
  fireEvent.click(within(screen.getByTestId("review-ref-popover-to")).getByText("Critic").closest("button")!);
  await settled();
  expect(part("review-ref-popover-to")).toEqual(["(no review-ref-popover-to)"]);
  expect([address(), chip(), reads().at(-1)]).toEqual([
    "/runs/r1/review?from=tip&to=live%3Acritic",
    ["◈ Reviewing the delivery of Critic · iter 1(live sub-worktree, not merged back yet) [Whole Run instead]"],
    "GET /runs/r1/diff/structured?from=tip&to=live:critic",
  ]);
  await click("review-whole-run");
  expect(address()).toBe("/runs/r1/review");
});

it("the remote source branch leads the refs when the Run has one, and is what the page opens on (#835, CORE-380)", async () => {
  const upstream = { id: "upstream", kind: "upstream" as const, label: "origin/main", git_ref: "origin/main", sha: sha("c") };
  const worktree = { id: "worktree", kind: "worktree" as const, label: "Working tree", git_ref: "pdo/run-r1", sha: null };
  const refs = { "": { ...REFS, default_from: "upstream", default_to: "worktree", refs: [...REFS.refs, worktree, upstream], deliveries: [] } };
  await openReview("", { refs, run: reviewRun({ status: "running" }) });
  expect([address(), reads(), pickers(), await hint(screen.getByTestId("review-from")), part("review-worktree-note")]).toEqual([
    "/runs/r1/review",
    ["GET /runs/r1/diff/structured?from=upstream&to=worktree"],
    ["[origin/main ccccccc <chevron-down>]", "[Working tree <chevron-down>]"],
    ["origin/main at the time of the Review · default referenceThe fork point stays in this list"],
    ["Working tree as of load — commits and uncommitted edits of the running Run ·[Reload]"],
  ]);
  await click("review-from");
  expect(part("review-ref-popover-from", true)).toEqual([
    "<search> {Filter refs by node or sha…: (Filter refs by node or sha…)}",
    "origin/main at the time of the Review · default reference",
    "The fork point stays in this list",
    "[on <check> origin/main ccccccc]‹origin/main at the time of the Review›",
    "Other",
    "[Fork point aaaaaaa]‹aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa›",
    "[Run tip · pdo/run-r1 bbbbbbb]‹pdo/run-r1›",
    "[off Working tree · pdo/run-r1]‹Already used on the other side›",
    "Deliveries",
    "No node has delivered yet.",
  ]);
  expect(screen.getAllByRole("option").map((el) => el.getAttribute("aria-selected"))).toEqual(["true", "false", "false", "false"]);
  await key({ key: "Escape" }, document.activeElement!);
  // The tree moves under the Run: read again on demand.
  await press("Reload");
  expect(reads()).toHaveLength(2);
  await openReview(pair("fork", "tip"), { refs });
  expect([address(), reads(), part("review-reset", true)]).toEqual(["/runs/r1/review?from=fork&to=tip", ["GET /runs/r1/diff/structured?from=fork&to=tip"], ["[<rotate-ccw>origin/main → Working tree]"]]);
  // Back on the Run's own pair, by its two refs: the address says nothing of it, the way back goes with the second one only.
  const back: Record<string, string[]> = {};
  for (const [side, ref] of [["from", "upstream"], ["to", "worktree"]]) {
    await click(`review-${side}`);
    await click(`review-ref-option-${ref}`);
    back[side] = part("review-reset");
  }
  expect([address(), back]).toEqual(["/runs/r1/review", { from: ["[<rotate-ccw>origin/main → Working tree]"], to: ["(no review-reset)"] }]);
  // A ref the Run has not gives way to its own side, not to the tip.
  await openReview(pair("upstream", "gone"), { refs });
  expect(part("review-notice")).toEqual(["Unknown ref \"gone\" — showing upstream → worktree instead.[✕]"]);
});

it("an address that names a ref the Run has not falls back, and says so; Back and Forward change the pair", async () => {
  await openReview(pair("nowhere", "live:critic"));
  expect([part("review-notice"), address(), pickers()]).toEqual([
    ["Unknown ref \"nowhere\" — showing fork → live:critic instead.[✕]"],
    "/runs/r1/review?from=fork&to=live%3Acritic",
    ["[Fork point aaaaaaa <chevron-down>]", "[node Critic · iter 1 · live pdo/sub-r1-critic <chevron-down>]"],
  ]);
  await press("✕");
  expect(part("review-notice")).toEqual(["(no review-notice)"]);
  await openReview(pair("nowhere", "gone"));
  expect([part("review-notice"), address()]).toEqual([["Unknown refs \"nowhere\", \"gone\" — showing fork → tip instead.[✕]"], "/runs/r1/review"]);
  window.history.replaceState(null, "", `/runs/r1/review${pair("tip", "live:critic")}`);
  act(() => void window.dispatchEvent(new PopStateEvent("popstate")));
  await settled();
  expect([pickers(), reads().at(-1)]).toEqual([["[Run tip bbbbbbb <chevron-down>]", "[node Critic · iter 1 · live pdo/sub-r1-critic <chevron-down>]"], "GET /runs/r1/diff/structured?from=tip&to=live:critic"]);
  // One side alone in the address: the other is the Run's own.
  await openReview("?to=live%3Acritic");
  expect([address(), pickers(), reads()]).toEqual([
    "/runs/r1/review?to=live%3Acritic",
    ["[Fork point aaaaaaa <chevron-down>]", "[node Critic · iter 1 · live pdo/sub-r1-critic <chevron-down>]"],
    ["GET /runs/r1/diff/structured?from=fork&to=live:critic"],
  ]);
  // The refs do not come: the pair of the address is compared all the same.
  await openReview(pair("fork", "node:coder:1:after"), {}, { "GET /runs/*/refs": new Status(500, { error: "git" }) });
  expect([pickers(), reads(), heads().length]).toEqual([["[… <chevron-down>]", "[… <chevron-down>]"], ["GET /runs/r1/diff/structured?from=fork&to=node:coder:1:after"], 2]);
});

it("the list follows the reader, folds, filters, and leads to a file; the keys do the same", async () => {
  const files = ["a/one.ts", "a/two.ts", "b/c/three.ts", "four.ts"].map((path) => changed(path));
  await openReview("", { diffs: { "*": diffOf(files) } });
  const tops: Record<string, number> = { "a/one.ts": 0, "a/two.ts": 300, "b/c/three.ts": 600, "four.ts": 900 };
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) { return tops[this.dataset.path ?? ""] ?? 0; });
  const main = screen.getByTestId("review-main");
  const went: unknown[] = [];
  main.scrollTo = ((to: ScrollToOptions) => (went.push(to.top), (main.scrollTop = to.top!), fireEvent.scroll(main))) as never;
  expect(list()).toEqual(["[<chevron-down> <folder-open> a]", "  [M one.ts +2 −1] <-", "  [M two.ts +2 −1]", "[<chevron-down> <folder-open> b/c]", "  [M three.ts +2 −1]", "[M four.ts +2 −1]"]);
  main.scrollTop = 270;
  fireEvent.scroll(main);
  expect(list().find((l) => l.endsWith("<-"))).toEqual("  [M two.ts +2 −1] <-");
  fireEvent.click(document.querySelector("[data-testid=review-file-row][data-path='four.ts']")!);
  await settled();
  expect([went.splice(0), list().find((l) => l.endsWith("<-"))]).toEqual([[892], "[M four.ts +2 −1] <-"]);
  const current = () => list().find((l) => l.endsWith("<-"))?.trim();
  const steps: unknown[] = [];
  for (const k of ["k", "k", "j", "j", "j", "ArrowLeft", "ArrowRight", "x"]) {
    await key({ key: k }, document.body);
    steps.push([k, current() ?? "hidden", went.splice(0).join()]);
  }
  expect(steps).toEqual([
    ["k", "[M three.ts +2 −1] <-", "592"],
    ["k", "[M two.ts +2 −1] <-", "292"],
    ["j", "[M three.ts +2 −1] <-", "592"],
    ["j", "[M four.ts +2 −1] <-", "892"],
    ["j", "[M four.ts +2 −1] <-", ""],
    ["ArrowLeft", "[M four.ts +2 −1] <-", ""],
    ["ArrowRight", "[M four.ts +2 −1] <-", ""],
    ["x", "[M four.ts +2 −1] <-", ""],
  ]);
  // The files of a folder folded meanwhile are stepped over.
  const folder = () => fireEvent.click(screen.getAllByTestId("review-dir-row").find((el) => el.dataset.path === "b/c")!);
  folder();
  await key({ key: "k" }, document.body);
  const over = current();
  folder();
  for (const k of ["j", "j"]) await key({ key: k }, document.body);
  went.length = 0;
  expect([over, current()]).toEqual(["[M two.ts +2 −1] <-", "[M four.ts +2 −1] <-"]);
  // The folders around the current file fold one after the other; a filter opens what it finds.
  await key({ key: "k" }, document.body);
  await key({ key: "ArrowLeft" }, document.body);
  const folded = list();
  await key({ key: "ArrowRight" }, document.body);
  await click("review-dirs-toggle");
  const all = [list(), part("review-dirs-toggle", true)];
  await click("review-dirs-toggle");
  expect([folded, all, list()]).toEqual([
    ["[<chevron-down> <folder-open> a]", "  [M one.ts +2 −1]", "  [M two.ts +2 −1]", "[<chevron-right> <folder> b/c]", "[M four.ts +2 −1]"],
    [["[<chevron-right> <folder> a]", "[<chevron-right> <folder> b/c]", "[M four.ts +2 −1]"], ["[<chevrons-up-down> Expand all folders]"]],
    ["[<chevron-down> <folder-open> a]", "  [M one.ts +2 −1]", "  [M two.ts +2 −1]", "[<chevron-down> <folder-open> b/c]", "  [M three.ts +2 −1] <-", "[M four.ts +2 −1]"],
  ]);
  await type(screen.getByTestId("review-file-filter"), " THR");
  await key({ key: "ArrowLeft" }, document.body);
  const found = [list(), part("review-file-count")];
  await type(screen.getByTestId("review-file-filter"), "zzz");
  expect([found, list(), look(screen.getByRole("tree"))]).toEqual([[["[<chevron-down> <folder-open> b/c]", "  [M three.ts +2 −1] <-"], ["1"]], [], ["No file matches", "Comments", "None yet"]]);
  // In the field, the keys write; Escape leaves it.
  const filter = screen.getByTestId("review-file-filter");
  act(() => filter.focus());
  await key({ key: "[" }, filter);
  await key({ key: "Escape" }, filter);
  expect(document.activeElement).toBe(document.body);
  await key({ key: "[" }, document.body);
  expect([part("review-file-list"), part("review-list-open", true), localStorage.getItem("pdo.review.list")]).toEqual([["(no review-file-list)"], ["[<panel-left> Show file list]"], "closed"]);
  await key({ key: "/" }, document.body);
  await settle(1);
  expect([document.activeElement === screen.getByTestId("review-file-filter"), localStorage.getItem("pdo.review.list")]).toEqual([true, "open"]);
  await click("review-list-close");
  await openReview();
  expect(part("review-file-list")).toEqual(["(no review-file-list)"]);
  // Hidden, it folds nothing: the arrows only scroll.
  await key({ key: "ArrowLeft" }, document.body);
  await click("review-list-open");
  expect(list()[0]).toContain("<folder-open>");
  await click("review-list-close");
  await click("review-list-open");
  expect(part("review-file-list")).not.toEqual(["(no review-file-list)"]);
});

it("the only folder of a diff is folded from the head of the list too, and still shown", async () => {
  await openReview("", { diffs: { "*": diffOf([changed("src/main.tsx")]) } });
  const steps = [list()];
  await click("review-dirs-toggle");
  steps.push(list());
  expect(steps).toEqual([
    ["[<chevron-down> <folder-open> src]", "  [M main.tsx +2 −1] <-"],
    ["[<chevron-right> <folder> src]"],
  ]);
});

it("a folder folds at a click, and counts what is still open in it as comments come and go", async () => {
  const on = (id: string, path: string, over = {}) => comment(id, { path, ...over });
  const proposal = { proposal_pending: true, replies: [{ author: "agent", text: "Done?", at: at("09:40") }] as never };
  const comments = [on("rc-1", "x/y/one.ts"), on("rc-2", "x/y/one.ts", { line: 3, status: "resolved" }), on("rc-3", "x/two.ts", proposal)];
  localStorage.setItem("pdo.review.drafts.r1", JSON.stringify([{ key: "d1", path: "x/two.ts", side: "new", line: 3, from: "fork", to: "tip", text: "Hm", created_at: at("09:00"), updated_at: at("09:00") }]));
  await openReview("", { diffs: { "*": diffOf(["x/y/one.ts", "x/two.ts", "z.ts"].map((path) => changed(path))) }, run: reviewRun({ has_manager: true, review_comments: comments }) });
  expect(["x/y/one.ts", "x/two.ts"].map((path) => look(card(path).querySelector("[data-testid=review-file-header]")!, true).join(" "))).toEqual([
    "[<chevron-down> M‹Modified› x/y/ one.ts‹x/y/one.ts›] <message-square> 1‹1 open› <circle-check> 1‹1 resolved› +2 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed x/y/one.ts}Viewed‹Viewed (v)›",
    "[<chevron-down> M‹Modified› x/ two.ts‹x/two.ts›] ✎ 1 draft <hourglass> 1‹1 resolution proposed› +2 −1 [<copy> Copy path]‹Copy path› <square-arrow-out-up-right>‹Open file at destination ref› {Viewed x/two.ts}Viewed‹Viewed (v)›",
  ]);
  const dirs = () => screen.getAllByTestId("review-dir-row").map((el) => [look(el, true).join(" "), el.getAttribute("aria-expanded")]);
  const steps: unknown[] = [[list(), dirs(), part("review-needs-you", true), part("review-drafts-pill", true), part("review-sent-pill", true)]];
  const folder = (path: string) => screen.getAllByTestId("review-dir-row").find((el) => el.dataset.path === path)!;
  fireEvent.click(folder("x/y"));
  await settled();
  steps.push([list(), dirs()]);
  review.state.run = { ...review.state.run, review_comments: [...comments.slice(1), on("rc-4", "z.ts"), on("rc-5", "x/y/one.ts"), on("rc-6", "x/y/one.ts", { line: 1 })] };
  await review.emit({ type: "resync" });
  await settled();
  steps.push([list(), dirs()]);
  fireEvent.click(folder("x/y"));
  await settled();
  // The arrows go from the folder that holds the file to the one around it, and back.
  for (const k of ["ArrowLeft", "ArrowLeft", "ArrowLeft", "ArrowRight", "ArrowRight"]) {
    await key({ key: k }, document.body);
    steps.push([k, screen.getAllByTestId("review-dir-row").map((el) => `${el.dataset.path} ${el.getAttribute("aria-expanded")}`)]);
  }
  expect(steps).toEqual([
    [
      [
        "[<chevron-down> <folder-open> x <message-square>3]",
        "  [<chevron-down> <folder-open> y <message-square>1]",
        "    [M one.ts <message-square>1 <circle-check> +2 −1] <-",
        "  [M two.ts 1 <hourglass>1 +2 −1]",
        "[M z.ts +2 −1]",
      ],
      [["[<chevron-down> <folder-open> x <message-square>3‹3 unresolved comments in this folder›]‹x/›", "true"], ["[<chevron-down> <folder-open> y <message-square>1‹1 unresolved comment in this folder›]‹x/y/›", "true"]],
      ["<hourglass>1‹1 needs your decision›"],
      ["<pencil-line> 1 draft‹1 draft not sent yet — the bar at the bottom sends them›"],
      ["<send> 3 sent‹3 sent, awaiting reply›"],
    ],
    [
      ["[<chevron-down> <folder-open> x <message-square>3]", "  [<chevron-right> <folder> y <message-square>1]", "  [M two.ts 1 <hourglass>1 +2 −1]", "[M z.ts +2 −1]"],
      [["[<chevron-down> <folder-open> x <message-square>3‹3 unresolved comments in this folder›]‹x/›", "true"], ["[<chevron-right> <folder> y <message-square>1‹1 unresolved comment in this folder›]‹x/y/›", "false"]],
    ],
    [
      ["[<chevron-down> <folder-open> x <message-square>4]", "  [<chevron-right> <folder> y <message-square>2]", "  [M two.ts 1 <hourglass>1 +2 −1]", "[M z.ts <message-square>1 +2 −1]"],
      [["[<chevron-down> <folder-open> x <message-square>4‹4 unresolved comments in this folder›]‹x/›", "true"], ["[<chevron-right> <folder> y <message-square>2‹2 unresolved comments in this folder›]‹x/y/›", "false"]],
    ],
    ["ArrowLeft", ["x true", "x/y false"]],
    ["ArrowLeft", ["x false"]],
    ["ArrowLeft", ["x false"]],
    ["ArrowRight", ["x true", "x/y false"]],
    ["ArrowRight", ["x true", "x/y true"]],
  ]);
  // The only folder, folded, still shows.
  await openReview("", { diffs: { "*": diffOf([changed("x/one.ts")]) } });
  fireEvent.click(folder("x"));
  await settled();
  expect(look(screen.getByRole("tree"))).toEqual(["[<chevron-right> <folder> x]", "Comments 1 draft · 0 sent", "[✎ two.ts :R3 Hm]"]);
});

it("n and p go from one change to the next, u changes the view, which this browser keeps; a shortcut of the browser is left to it", async () => {
  const before = Array.from({ length: 120 }, (_, i) => `line ${i + 1}`);
  const gone = [10, 40, 90];
  await openReview("", {
    diffs: { "*": diffOf([changed("a.ts", gone.map((n, i) => hunk([` line ${n - 1}`, `-line ${n}`, ` line ${n + 1}`], [n - 1, n - 1 - i])))]) },
    files: { "fork:a.ts": before.join("\n"), "tip:a.ts": before.filter((_, i) => !gone.includes(i + 1)).join("\n") },
  });
  const main = screen.getByTestId("review-main");
  const by: unknown[] = [];
  let scrolled = 0;
  main.scrollBy = ((to: ScrollToOptions) => (by.push(to.top), (scrolled += to.top!))) as never;
  const stops = () => [...main.querySelectorAll("tr[data-state=hunk]")];
  eyes.rect = (el) => (stops().includes(el) ? { top: 200 * stops().indexOf(el) - scrolled } : undefined);
  for (const k of ["n", "n", "p"]) await key({ key: k }, document.body);
  expect([stops().map((el) => look(el).join(" ")), by]).toEqual([["[<icon>] @@ -9,3 +9,2 @@", "[<icon>] @@ -39,3 +38,2 @@", "[<icon>] [<icon>] @@ -89,3 +87,2 @@", "[<icon>]", "", "", "", ""], [152, 200, -200]]);
  const view = () => [screen.getByTestId("review-view-toggle").dataset.view, part("review-view-toggle", true), !!main.querySelector(".unified-diff-view"), !!main.querySelector(".split-diff-view"), localStorage.getItem("pdo.review.view")];
  const views = [view()];
  await key({ key: "u" }, document.body);
  views.push(view());
  await key({ key: "u", ctrlKey: true }, document.body);
  views.push(view());
  await click("review-view-split");
  views.push(view());
  expect(views).toEqual([
    ["split", ["[on <columns2> Split] [<rows3> Unified]‹Remembered on this browser›"], false, true, null],
    ["unified", ["[<columns2> Split] [on <rows3> Unified]‹Remembered on this browser›"], true, false, "unified"],
    ["unified", ["[<columns2> Split] [on <rows3> Unified]‹Remembered on this browser›"], true, false, "unified"],
    ["split", ["[on <columns2> Split] [<rows3> Unified]‹Remembered on this browser›"], false, true, "split"],
  ]);
  await click("review-view-unified");
  await openReview();
  await plus(2);
  expect([screen.getByTestId("review-view-toggle").dataset.view, part("review-comment-editor")[0]]).toEqual(["unified", expect.stringContaining("main.tsx:R2")]);
});

it("a narrow window reads unified, the choice kept", async () => {
  let heard = () => {};
  const query = { matches: true, addEventListener: (_: string, fn: () => void) => (heard = fn), removeEventListener: vi.fn() };
  const asked = vi.fn();
  vi.stubGlobal("matchMedia", (width: string) => (asked(width), query));
  await openReview();
  expect(new Set(asked.mock.calls.flat())).toEqual(new Set(["(max-width: 900px)"]));
  expect([part("review-view-toggle", true), localStorage.getItem("pdo.review.view")]).toEqual([["[<columns2> Split] [on <rows3> Unified]‹Unified on narrow windows; your preference is kept›"], null]);
  query.matches = false;
  act(() => heard());
  expect(screen.getByTestId("review-view-toggle").dataset.view).toBe("split");
});

it("a file marked Viewed folds, on this pair and in this browser, until it is unmarked", async () => {
  const state = () => [part("review-viewed-count"), [...document.querySelectorAll<HTMLElement>("[data-testid=review-file]")].map((el) => `${el.dataset.path} ${el.dataset.viewed === "true" ? "viewed" : "-"} ${el.dataset.collapsed === "true" ? "folded" : "open"}`), localStorage.getItem("pdo.review.viewed.r1")];
  await openReview();
  await key({ key: "v" }, document.body);
  const steps = [state(), part("review-file-row-viewed", true)];
  fireEvent.click(within(card()).getByRole("checkbox"));
  await settled();
  steps.push(state());
  // Read again: folded from the start; unfolded by hand, then unmarked, it stays open.
  await openReview();
  steps.push(state());
  fireEvent.click(within(card()).getByTestId("review-file-header"));
  await settled();
  fireEvent.click(within(card()).getByRole("checkbox"));
  await settled();
  steps.push(state());
  await openReview(pair("tip", "live:critic"));
  steps.push(state());
  expect(steps).toEqual([
    [["1/2 viewed"], ["docs/guide.md viewed folded", "src/main.tsx - open"], "{\"fork..tip\":[\"docs/guide.md\"]}"],
    ["<circle-check: Viewed>‹Viewed›"],
    [["2/2 viewed"], ["docs/guide.md viewed folded", "src/main.tsx viewed folded"], "{\"fork..tip\":[\"docs/guide.md\",\"src/main.tsx\"]}"],
    [["2/2 viewed"], ["docs/guide.md viewed folded", "src/main.tsx viewed folded"], "{\"fork..tip\":[\"docs/guide.md\",\"src/main.tsx\"]}"],
    [["1/2 viewed"], ["docs/guide.md viewed folded", "src/main.tsx - open"], "{\"fork..tip\":[\"docs/guide.md\"]}"],
    [["0/2 viewed"], ["docs/guide.md - open", "src/main.tsx - open"], "{\"fork..tip\":[\"docs/guide.md\"]}"],
  ]);
  localStorage.setItem("pdo.review.viewed.r1", JSON.stringify({ "fork..tip": ["docs/guide.md", 3], x: 1 }));
  await openReview();
  expect(state()[0]).toEqual(["1/2 viewed"]);
  for (const kept of ["{", "[]", "3"]) {
    localStorage.setItem("pdo.review.viewed.r1", kept);
    await openReview();
    expect(state()[0]).toEqual(["0/2 viewed"]);
  }
});

it("the files fold one by one or all together; past 40 files, or 1,500 changed lines in one, they open folded and unread", async () => {
  const folds = () => [...document.querySelectorAll<HTMLElement>("[data-testid=review-file]")].map((el) => (el.dataset.collapsed === "true" ? "-" : "o")).join("");
  await openReview();
  const steps = [folds()];
  fireEvent.click(within(card()).getByTestId("review-file-toggle"));
  await settled();
  steps.push(folds());
  for (let i = 0; i < 2; i++) {
    await click("review-collapse-all");
    steps.push(folds());
  }
  expect(steps).toEqual(["oo", "o-", "--", "oo"]);
  // Chosen in the list, a folded file opens.
  const toggle = () => within(card()).getByTestId("review-file-toggle");
  fireEvent.click(toggle());
  await settled();
  const folded = [folds(), toggle().getAttribute("aria-expanded")];
  fireEvent.click(document.querySelector("[data-testid=review-file-row][data-path='src/main.tsx']")!);
  await settled();
  expect([folded, folds(), toggle().getAttribute("aria-expanded")]).toEqual([["o-", "false"], "oo", "true"]);
  const many = (n: number) => ({ diffs: { "*": diffOf(Array.from({ length: n }, (_, i) => changed(`f${i}.sh`, []))) } });
  await openReview("", many(40));
  expect(folds()).toBe("o".repeat(40));
  await openReview("", many(41));
  expect(folds()).toBe("-".repeat(41));
  const long = (n: number, path: string) => changed(path, [hunk(["+x"], [0, 1])], { additions: n - 1, deletions: 1 });
  await openReview("", { diffs: { "*": diffOf([long(1_500, "a.ts"), long(1_501, "b.ts")]) } });
  expect([folds(), asked(/file\?/)]).toEqual(["o-", ["file?path=a.ts&ref=fork", "file?path=a.ts&ref=tip"]]);
  // Off screen, a file is not read yet.
  await openReview("", {}, {}, true);
  const unread = asked(/file\?/);
  eyes.see(card());
  await settled();
  expect([unread, asked(/file\?/)]).toEqual([[], ["file?path=src/main.tsx&ref=fork", "file?path=src/main.tsx&ref=tip"]]);
  // Its content cannot be read: the change shows, without what is around it.
  await openReview("", {}, { "GET /runs/*/file": new Status(500, { error: "git" }) });
  expect(look(card()).at(-1)).toBe("Full file content unavailable at these refs — context expansion disabled for this file.");
});

it("the path is copied, the file opens at the destination, on the repository shown", async () => {
  const copied: string[] = [];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
  await openReview(pair("tip", "live:critic"), { diffs: { "*": diffOf([changed("src/a b.ts"), changed("gone.ts", [hunk(["-x"], [1, 0])], { status: "deleted", new_path: null })]) } });
  fireEvent.click(within(card("src/a b.ts")).getByTestId("review-copy-path"));
  await settled();
  const at_ = look(within(card("src/a b.ts")).getByTestId("review-copy-path"), true);
  await settle(1_200);
  expect([copied, at_, look(within(card("src/a b.ts")).getByTestId("review-copy-path"), true), card("src/a b.ts").dataset.collapsed, screen.getAllByTestId("review-open-file").map((el) => el.getAttribute("href"))]).toEqual([
    ["src/a b.ts"],
    ["[<check> Copy path]‹Copied›"],
    ["[<copy> Copy path]‹Copy path›"],
    "false",
    ["/runs/r1/file?path=src%2Fa%20b.ts&ref=live%3Acritic"],
  ]);
  navigator.clipboard.writeText = async () => Promise.reject(new Error("denied"));
  delete (navigator as { clipboard?: unknown }).clipboard;
});

it("a link to a file or a folder lands on it, and stays there while the files above grow, until the reader moves", async () => {
  const files = ["a/one.ts", "a/two.ts", "b/three.ts"].map((path) => changed(path));
  const tops: Record<string, number> = { "a/one.ts": 0, "a/two.ts": 300, "b/three.ts": 600 };
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) { return tops[this.dataset.path ?? ""] ?? 0; });
  const main = () => screen.getByTestId("review-main");
  const landed: Record<string, unknown> = {};
  for (const file of ["a/two.ts", "b", "b/", "nowhere", ""]) {
    await openReview(`?file=${encodeURIComponent(file)}`, { diffs: { "*": diffOf(files) } });
    landed[file] = [main().scrollTop, list().find((l) => l.endsWith("<-"))?.trim()];
  }
  expect(landed).toEqual({ "a/two.ts": [292, "[M two.ts +2 −1] <-"], "b": [592, "[M three.ts +2 −1] <-"], "b/": [592, "[M three.ts +2 −1] <-"], "nowhere": [0, "[M one.ts +2 −1] <-"], "": [0, "[M one.ts +2 −1] <-"] });
  await openReview(`?file=${encodeURIComponent("a/c/")}`, { diffs: { "*": diffOf([changed("a/b/one.ts"), changed("a/c/two.ts")]) } });
  expect(list().find((l) => l.endsWith("<-"))?.trim()).toEqual("[M two.ts +2 −1] <-");
  await openReview("?file=b", { diffs: { "*": diffOf(files) } });
  tops["b/three.ts"] = 900;
  eyes.resized(card("a/one.ts"));
  const grown = main().scrollTop;
  fireEvent.wheel(window);
  tops["b/three.ts"] = 1200;
  eyes.resized(card("a/one.ts"));
  expect([grown, main().scrollTop]).toEqual([892, 892]);
});

it("the page hears the Run move: the tip, the node it watches, and what it missed while away", async () => {
  const run = (after: string | null, over = {}) => reviewRun({ status: "running", nodes: { critic: { node_id: "critic", iter: 2, status: "running", ...(after ? { delivery: { after } } : {}) } } as never, ...over });
  await openReview("", { run: run(null) });
  const banners = () => [part("review-tip-moved"), part("review-node-delivered")];
  await review.emit({ type: "event", event: { run_id: "other", kind: "node_completed" } });
  await review.emit({ type: "presence_left", run_id: "r1" });
  const reads0 = asked(/^GET \/runs\/r1$/).length;
  await review.emit({ type: "event", event: { run_id: "r1", kind: "node_started" } });
  await settled();
  const quiet = [asked(/^GET \/runs\/r1$/).length - reads0, banners()];
  review.state.run = run("s1");
  await review.emit({ type: "event", event: { run_id: "r1", kind: "node_delivered", node_id: "critic", iter: 2 } });
  await settled();
  expect([quiet, banners()]).toEqual([
    [1, [["(no review-tip-moved)"], ["(no review-node-delivered)"]]],
    [["The Run tip moved since this diff was loaded ·[Reload] Your scroll position is kept."], ["(no review-node-delivered)"]],
  ]);
  await press("Reload");
  expect([banners(), reads().length]).toEqual([[["(no review-tip-moved)"], ["(no review-node-delivered)"]], 2]);

  // On its live branch: the branch is gone once it has delivered.
  await openReview(pair("tip", "live:critic"), { run: run(null) });
  // Another event of the node says nothing.
  await review.emit({ type: "event", event: { run_id: "r1", kind: "node_question", node_id: "critic", iter: 2 } });
  await settled();
  expect(banners()[1]).toEqual(["(no review-node-delivered)"]);
  // What happens to another Run is not read again here.
  const known = review.asked(/GET \/runs\/r1$/).length;
  await review.emit({ type: "event", event: { run_id: "r2", kind: "node_delivered", node_id: "critic", iter: 2 } });
  await settled();
  expect([review.asked(/GET \/runs\/r1$/).length - known, banners()[1]]).toEqual([0, ["(no review-node-delivered)"]]);
  review.state.run = run("s1");
  await review.emit({ type: "event", event: { run_id: "r1", kind: "node_delivered", node_id: "critic", iter: 2 } });
  await settled();
  const told = banners();
  review.state.refs = { "": { ...REFS, refs: [...REFS.refs, { id: "node:critic:2:before", kind: "before", label: "Critic · iter 2 · before", git_ref: sha("b"), sha: sha("b") }, { id: "node:critic:2:after", kind: "after", label: "Critic · iter 2 · after", git_ref: sha("d"), sha: sha("d") }] } };
  await press("Switch to its after ref");
  expect([told, address(), banners()[1]]).toEqual([
    [["The Run tip moved since this diff was loaded ·[Reload] Your scroll position is kept."], ["Node delivered · its live branch is gone ·[Switch to its after ref]"]],
    "/runs/r1/review?from=node%3Acritic%3A2%3Abefore&to=node%3Acritic%3A2%3Aafter",
    ["(no review-node-delivered)"],
  ]);
  // The event was missed while the stream was away.
  await openReview(pair("tip", "live:critic"), { run: run(null) });
  review.state.run = run("s1");
  await review.emit({ type: "resync" });
  await settled();
  expect(banners()).toEqual([["The Run tip moved since this diff was loaded ·[Reload] Your scroll position is kept."], ["Node delivered · its live branch is gone ·[Switch to its after ref]"]]);
  await press("Switch to its after ref");
  expect(address()).toEqual("/runs/r1/review?from=node%3Acritic%3A2%3Abefore&to=node%3Acritic%3A2%3Aafter");
  // What it delivered on an earlier lap is no news.
  await openReview(pair("tip", "live:critic"), { run: run("s0") });
  await review.emit({ type: "resync" });
  await settled();
  expect(banners()[1]).toEqual(["(no review-node-delivered)"]);
});

it("a Run of several repositories is reviewed one at a time, each with its refs, its comments and its address (CORE-384)", async () => {
  const repos: ReviewRepos = { repos: [{ id: null, name: "shop", role: "primary", path: "/repos/shop", files: 2, comments: 1 }, { id: "api", name: "api", role: "secondary", path: "/repos/api", files: 1, comments: 2 }], read_only: ["docs"] } as never;
  const apiRefs = { ...REFS, refs: REFS.refs.map((r) => ({ ...r, label: `${r.label} (api)` })), deliveries: [] };
  const draft = { key: "d1", repo: "api", path: "api.rs", side: "new", line: 1, from: "fork", to: "tip", text: "For api", created_at: at("09:00"), updated_at: at("09:30") };
  localStorage.setItem("pdo.review.drafts.r1", JSON.stringify([draft, { ...draft, key: "d2", repo: "gone" }]));
  await openReview("", { repos, refs: { "": REFS, api: apiRefs }, diffs: { "*": diffOf([changed("src/main.tsx")]), "api|fork|tip": diffOf([changed("api.rs", [hunk(["+x"], [0, 1])])]), "api||": diffOf([changed("api.rs", [hunk(["+x"], [0, 1])])]) }, run: reviewRun({ has_manager: true, review_comments: [comment("rc-1"), comment("rc-2", { repo: "api", path: "api.rs", line: 1 } as never)] }) });
  const rows = () => screen.getAllByTestId("review-comment-row").map((el) => `${look(el, true).join(" / ")}${el.dataset.dim ? " (dim)" : ""}`);
  expect([part("review-repo", true), rows(), part("review-send-bar"), part("review-comment-total", true)]).toEqual([
    ["[<folder-git2> shop 1/2 <chevron-down>]‹Reviewed repository · 2 writable in this Run⏎Read-only ones (docs) are not reviewed›"],
    [
      "[shop · main.tsx:R2 <message-square>‹awaiting reply› Remark rc-1]‹shop · main.tsx:R2⏎Remark rc-1⏎awaiting reply›",
      "[✎ api · api.rs:R1 For api]‹api · api.rs:R1⏎For api› (dim)",
      "[✎ gone · api.rs:R1 For api]‹gone · api.rs:R1⏎For api› (dim)",
      "[api · api.rs:R1 <message-square>‹awaiting reply› Remark rc-2]‹api · api.rs:R1⏎Remark rc-2⏎awaiting reply› (dim)",
    ],
    ["1 draft 1 already sent [api · api.rs:R1] [<send> Send all to manager]"],
    ["<message-square>1/1‹1 comment, 1 open on this pair›"],
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Repository" }));
  await settled();
  expect(look(screen.getByRole("listbox"), true)).toEqual(["[on <check> <folder-git2> shop primary · 2 files · 1 comment]‹/repos/shop›", "[<folder-git2> api secondary · rw · 1 file · 2 comments]‹/repos/api›"]);
  fireEvent.click(screen.getByRole("option", { name: /api/ }));
  await settled();
  await settled();
  expect([address(), asked(/repo=/), list(), pickers(), rows(), part("review-send-bar"), screen.getAllByTestId("review-open-file").map((el) => el.getAttribute("href")), screen.getByTestId("review-open-new-tab").getAttribute("href")]).toEqual([
    "/runs/r1/review?repo=api",
    ["refs?repo=api", "diff/structured?repo=api", "review/comments?from=fork&to=tip&repo=api", "file?path=api.rs&ref=fork&repo=api", "file?path=api.rs&ref=tip&repo=api"],
    ["[M api.rs 1 <message-square>1 +1 −0] <-"],
    ["[Fork point (api) aaaaaaa <chevron-down>]", "[Run tip (api) bbbbbbb <chevron-down>]"],
    [
      "[✎ api · api.rs:R1 For api]‹api · api.rs:R1⏎For api›",
      "[api · api.rs:R1 <message-square>‹awaiting reply› Remark rc-2]‹api · api.rs:R1⏎Remark rc-2⏎awaiting reply›",
      "[✎ gone · api.rs:R1 For api]‹gone · api.rs:R1⏎For api› (dim)",
      "[shop · main.tsx:R2 <message-square>‹awaiting reply› Remark rc-1]‹shop · main.tsx:R2⏎Remark rc-1⏎awaiting reply› (dim)",
    ],
    ["1 draft 1 already sent [api.rs:R1] [<send> Send all to manager]"],
    ["/runs/r1/file?path=api.rs&ref=tip&repo=api"],
    "/runs/r1/review?repo=api",
  ]);
  review.on("POST /runs/*/review/comments/send", { sent: [comment("rc-3")], batch_id: "b", manager_started: false });
  await press("Send all to manager");
  expect(sent()).toEqual(["POST /runs/r1/review/comments/send {\"comments\":[{\"repo\":\"api\",\"path\":\"api.rs\",\"side\":\"new\",\"line\":1,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"For api\"}]}"]);
  // A comment of the other repository opens it, on its pair and its line.
  const went: unknown[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { went.push(`${this.closest<HTMLElement>("[data-path]")!.dataset.path}:${this.getAttribute("data-line")}`); };
  fireEvent.click(screen.getAllByTestId("review-comment-row").find((el) => el.textContent!.includes("shop"))!);
  await settled();
  await settled();
  expect([address(), went, part("review-repo")]).toEqual(["/runs/r1/review?from=fork&to=tip", ["src/main.tsx:2"], ["[<folder-git2> shop 1/2 <chevron-down>]"]]);
  await openReview("?repo=api", { repos, refs: { "": REFS, api: apiRefs } });
  expect([asked(/repo=/), part("review-repo")]).toEqual([
    ["refs?repo=api", "diff/structured?repo=api", "file?path=docs/guide.md&ref=tip&repo=api", "file?path=src/main.tsx&ref=fork&repo=api", "file?path=src/main.tsx&ref=tip&repo=api"],
    ["[<folder-git2> api 2/2 <chevron-down>]"],
  ]);
  // What is written there is kept there.
  await plus(2);
  await type(screen.getByTestId("review-editor-text"), "Written in api");
  await click("review-editor-save");
  expect(JSON.parse(localStorage.getItem("pdo.review.drafts.r1")!).map((d: typeof draft) => [d.text, d.repo])).toEqual([["For api", "gone"], ["Written in api", "api"]]);
  // And the way back to the Run's own repository.
  Element.prototype.scrollIntoView = () => {};
  fireEvent.click(screen.getByRole("button", { name: "Repository" }));
  await settled();
  fireEvent.click(screen.getByRole("option", { name: /shop/ }));
  await settled();
  await settled();
  expect([address(), part("review-repo")]).toEqual(["/runs/r1/review", ["[<folder-git2> shop 1/2 <chevron-down>]"]]);
});

it("the chip of a draft leads to its line, in its repository once that diff is there (CORE-384)", async () => {
  const repos = { repos: [{ id: null, name: "shop", role: "primary", path: "/repos/shop", files: 1, comments: 0 }, { id: "api", name: "api", role: "secondary", path: "/repos/api", files: 1, comments: 0 }], read_only: [] } as ReviewRepos;
  const draft = { key: "d1", path: "src/main.tsx", side: "new", line: 3, from: "fork", to: "tip", text: "Here", created_at: at("09:00"), updated_at: at("09:30") };
  localStorage.setItem("pdo.review.drafts.r1", JSON.stringify([draft, { ...draft, key: "d2", repo: "api", path: "api.rs", line: 1 }]));
  await openReview("", { repos, refs: { "": REFS, api: REFS }, diffs: { "*": diffOf([changed("src/main.tsx")]) } });
  const went: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { if (this.closest("[data-path]")) went.push(`${this.closest<HTMLElement>("[data-path]")!.dataset.path}:${this.getAttribute("data-line")}`); };
  const chips = () => screen.getAllByTestId("review-send-chip").map((el) => el.textContent);
  const steps: unknown[] = [chips()];
  const slow = later(diffOf([changed("api.rs", [hunk(["+x"], [0, 1])])]));
  for (const chip of [0, 1]) {
    if (chip) review.on("GET /runs/*/diff/structured", slow.answer);
    fireEvent.click(screen.getAllByTestId("review-send-chip")[chip]);
    await settled();
    steps.push([address(), went.splice(0)]);
  }
  slow.release();
  await settled();
  await settled();
  steps.push([address(), went.splice(0), chips()]);
  expect(steps).toEqual([
    ["main.tsx:R3", "api · api.rs:R1"],
    ["/runs/r1/review", ["src/main.tsx:3"]],
    ["/runs/r1/review?repo=api&from=fork&to=tip", []],
    ["/runs/r1/review?repo=api&from=fork&to=tip", ["api.rs:1"], ["api.rs:R1", "shop · main.tsx:R3"]],
  ]);
  // Left for elsewhere before its diff came: the page goes nowhere in the one that lands first, though it has that file too, nor later.
  const api = () => changed("api.rs", [hunk(["+x"], [0, 1])]);
  const late = later(diffOf([api()]));
  review.on("GET /runs/*/diff/structured", ({ query }: Asked) => (query.repo ? late.answer() : diffOf([changed("src/main.tsx"), api()])));
  const pick = async (name: RegExp) => (fireEvent.click(screen.getByRole("button", { name: "Repository" })), await settled(), fireEvent.click(screen.getByRole("option", { name })), await settled(), settled());
  await pick(/shop/);
  fireEvent.click(screen.getAllByTestId("review-send-chip")[1]);
  await settled();
  const left = address();
  await pick(/shop/);
  late.release();
  await settled();
  await pick(/api/);
  expect([left, address(), chips(), went]).toEqual(["/runs/r1/review?repo=api&from=fork&to=tip", "/runs/r1/review?repo=api", ["api.rs:R1", "shop · main.tsx:R3"], []]);
});
