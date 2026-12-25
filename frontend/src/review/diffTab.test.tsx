import { fireEvent, screen, within } from "@testing-library/react";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import type { RunState } from "../shared/generated/RunState";
import { later, Status } from "../test/daemon";
import { aroundEachReview, changed, click, comment, diffOf, hunk, look, openPart, part, press, reads, review, reviewRun, settled } from "../test/reviewPage";
import DiffTab from "./components/DiffTab";

/** The Diff tab of a Run: what it changed, read in the app's own panel, the Review page one click away. */
aroundEachReview();

/** As the app keeps it: the folds outlive the tab. */
function Tab({ run }: { run: RunState }) {
  const [folds, setFolds] = useState<Set<string> | null>(null);
  const [shown, setShown] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setShown((on) => !on)}>
        Info
      </button>
      {shown && <DiffTab run={run} collapsed={folds} onCollapsedChange={setFolds} />}
    </>
  );
}
const open = (files = [changed("src/main.tsx"), changed("docs/guide.md", [hunk(["+# Guide"], [0, 1])], { status: "added", old_path: null })], run = reviewRun(), held: object = {}, routes = {}) =>
  openPart((r) => <Tab run={r} />, { diffs: { "*": diffOf(files) }, run, ...held }, routes);
const head = (titles = false) => part("diff-summary", titles).join(" ");
const folds = () => screen.getAllByTestId("diff-file").map((el) => (el.dataset.collapsed === "true" ? "-" : "o")).join("");
/** The lines of a file as they are drawn: their numbers, their sign, the words that changed in brackets. */
const lines = (path: string) =>
  [...document.querySelectorAll(`[data-path="${path}"] tr`)].map((row) => {
    const copy = row.cloneNode(true) as HTMLElement;
    for (const word of copy.querySelectorAll("[data-testid=diff-word]")) word.replaceWith(`[${word.textContent}]`);
    return `${(row as HTMLElement).dataset.kind ?? "hunk"} ${[...copy.children].map((cell) => cell.textContent).join("|")}`;
  });

it("lists the files, then draws each change, the words that differ marked", async () => {
  await open([
    changed("src/main.tsx", [hunk([" const a = 1;", "-let total = price;", "-gone", "+let total = cost;", "+other words here", "+more", " end"], [4, 4], "function pay()"), hunk(["-x", " y", "+z"], [20, 21])]),
    changed("docs/guide.md", [hunk(["+# Guide"], [0, 1])], { status: "added", old_path: null }),
    changed("old.ts", [hunk(["-x"], [1, 0])], { status: "deleted", new_path: null }),
    changed("lib/a-very-long-name-of-a-file.ts", [], { status: "renamed", old_path: "lib/name.ts" }),
    changed("lib/twin.ts", [], { status: "copied", old_path: "lib/one.ts" }),
    changed("logo.png", [], { binary: true }),
  ]);
  expect([head(true), look(screen.getByTestId("diff-ledger"), true), screen.getAllByTestId("diff-file-header").map((el) => look(el, true).join(" ")), folds()]).toEqual([
    "+5 −4 6 files aaaaaaa → bbbbbbb‹fork → tip› [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right>‹Review page›",
    [
      "[<file-diff> main.tsx‹main.tsx› src/ +4 −3 M‹modified›]‹src/main.tsx› [<file-plus> guide.md‹guide.md› docs/ +1 −0 A‹added›]‹docs/guide.md› [<file-minus> old.ts‹old.ts› +0 −1 D‹deleted›]‹old.ts› [<file-symlink> a-very-long-name-of -a-file.ts‹a-very-long-name-of-a-file.ts› lib/name.ts → lib/ +0 −0 R‹renamed›]‹lib/a-very-long-name-of-a-file.ts› [<file-symlink> twin.ts‹twin.ts› lib/one.ts → lib/ +0 −0 C‹copied›]‹lib/twin.ts› [<file-diff> logo.png‹logo.png› +0 −0 M‹modified›]‹logo.png›",
    ],
    [
      "[<chevron-down> main.tsx‹main.tsx› src/ +4 −3 M‹modified›]‹src/main.tsx›",
      "[<chevron-down> guide.md‹guide.md› docs/ new +1 −0 A‹added›]‹docs/guide.md›",
      "[<chevron-down> old.ts‹old.ts› deleted +0 −1 D‹deleted›]‹old.ts›",
      "[<chevron-down> a-very-long-name-of -a-file.ts‹a-very-long-name-of-a-file.ts› lib/name.ts → lib/ renamed +0 −0 R‹renamed›]‹lib/name.ts → lib/a-very-long-name-of-a-file.ts›",
      "[<chevron-down> twin.ts‹twin.ts› lib/one.ts → lib/ copied +0 −0 C‹copied›]‹lib/one.ts → lib/twin.ts›",
      "[<chevron-right> logo.png‹logo.png› binary +0 −0 M‹modified›]‹logo.png›",
    ],
    "ooooo-",
  ]);
  // What became of each file has its colour, on its letter and on its icon.
  expect([...document.querySelectorAll<HTMLElement>("[data-testid=diff-file-header]")].map((el) => [el.querySelector<HTMLElement>(".pi-dfile__st")?.textContent, el.querySelector<HTMLElement>(".pi-dfile__st")?.style.color])).toEqual([
    ["M", "var(--color-st-await)"],
    ["A", "var(--color-st-done)"],
    ["D", "var(--color-st-failed)"],
    ["R", "var(--color-st-running)"],
    ["C", "var(--color-st-running)"],
    ["M", "var(--color-st-await)"],
  ]);
  expect([...screen.getByTestId("diff-ledger").querySelectorAll("svg")].map((el) => /--color-st-(\w+)/.exec(el.getAttribute("stroke")!)?.[1])).toEqual(["await", "done", "failed", "running", "running", "await"]);
  // The end of the long name is the part that is never cut.
  expect([...document.querySelectorAll(".pi-dfile__tail")].map((el) => el.textContent)).toContain("-a-file.ts");
  expect([lines("src/main.tsx"), lines("old.ts"), [...document.querySelectorAll("a")].map((a) => a.getAttribute("href"))]).toEqual([
    [
      "hunk |@@ -4,4 +4,5 @@ function pay()↕ expand",
      "context 4|4| |const a = 1;",
      "del 5||−|let total = [price];",
      "del 6||−|gone",
      "add |5|+|let total = [cost];",
      "add |6|+|other words here",
      "add |7|+|more",
      "context 7|8| |end",
      "hunk |@@ -20,2 +21,2 @@↕ expand",
      "del 20||−|x",
      "context 21|21| |y",
      "add |22|+|z",
    ],
    ["hunk |@@ -1,1 +0,0 @@↕ expand", "del 1||−|x"],
    ["/runs/r1/review", "/runs/r1/review", "/runs/r1/review", "/runs/r1/review", "/runs/r1/review"],
  ]);
});

it("folds a file or all of them, a binary staying folded; the folds outlive the tab", async () => {
  await open([changed("a.ts"), changed("b.ts"), changed("logo.png", [], { binary: true })]);
  const steps = [folds()];
  fireEvent.click(screen.getAllByTestId("diff-file-header")[0]);
  await settled();
  steps.push(folds());
  for (const all of ["Collapse all", "Expand all"]) {
    await press(all);
    steps.push(folds());
  }
  fireEvent.click(screen.getAllByTestId("diff-file-header")[1]);
  fireEvent.click(screen.getAllByTestId("diff-file-header")[0]);
  fireEvent.click(screen.getAllByTestId("diff-file-header")[0]);
  await press("Info");
  await press("Info");
  steps.push(folds());
  expect(steps).toEqual(["oo-", "-o-", "---", "oo-", "o--"]);
  const open_ = screen.getAllByTestId("diff-file").map((el) => [el.querySelector("[aria-expanded]")!.getAttribute("aria-expanded"), el.querySelectorAll("tr").length > 0]);
  expect(open_).toEqual([["true", true], ["false", false], ["false", false]]);
});

it("a large diff opens folded, a long file is cut, both at the reader's demand after", async () => {
  await open(Array.from({ length: 26 }, (_, i) => changed(`f${i}.ts`)));
  expect([folds(), part("diff-large-banner", true)]).toEqual(["-".repeat(26), ["collapsed‹Large diff: files collapsed›"]]);
  await open(Array.from({ length: 25 }, (_, i) => changed(`f${i}.ts`)));
  expect([folds(), part("diff-large-banner")]).toEqual(["o".repeat(25), ["(no diff-large-banner)"]]);
  const long = (n: number) => hunk(Array.from({ length: n }, (_, i) => `+line ${i}`), [0, 1]);
  await open([changed("a.ts", [long(300)]), changed("b.ts", [long(200), long(150)])]);
  const drawn = () => ["a.ts", "b.ts"].map((path) => lines(path).length);
  const before = [drawn(), part("diff-show-more")];
  await click("diff-show-more");
  expect([before, drawn(), part("diff-show-more")]).toEqual([[[301, 302], ["[Show 50 more lines]"]], [301, 352], ["(no diff-show-more)"]]);
});

it("the bar follows the reader: the file on screen, the way back to the list, a file reached from it", async () => {
  await open([changed("src/one.ts"), changed("two.ts"), changed("three.ts")]);
  const tab = screen.getByTestId("diff-tab");
  const tops = new Map<Element, number>([...screen.getAllByTestId("diff-file-header")].map((el, i) => [el.parentElement!, 100 + 200 * i]));
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) { return tops.get(this) ?? 0; });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) { return this.dataset.testid === "diff-ledger" ? 90 : this.dataset.testid === "diff-summary" ? 40 : 0; });
  const went: unknown[] = [];
  tab.scrollTo = ((to: ScrollToOptions) => went.push(to.top)) as never;
  const steps: unknown[] = [];
  for (const top of [90, 91, 256, 255, 500]) {
    tab.scrollTop = top;
    fireEvent.scroll(tab);
    steps.push([top, part("diff-summary-current", true).join(), part("diff-summary-refs").join(), screen.getAllByTestId("diff-ledger-row").findIndex((el) => el.getAttribute("aria-current"))]);
  }
  expect(steps).toEqual([
    [90, "(no diff-summary-current)", "aaaaaaa → bbbbbbb", -1],
    [91, "one.ts · 1 / 3‹src/one.ts›", "(no diff-summary-refs)", 0],
    [256, "two.ts · 2 / 3‹two.ts›", "(no diff-summary-refs)", 1],
    [255, "one.ts · 1 / 3‹src/one.ts›", "(no diff-summary-refs)", 0],
    [500, "three.ts · 3 / 3‹three.ts›", "(no diff-summary-refs)", 2],
  ]);
  fireEvent.click(screen.getAllByTestId("diff-ledger-row")[2]);
  await click("diff-files-button");
  expect(went).toEqual([460, 0]);
});

it("a Run that moves does not move the reader: the diff is read again when asked", async () => {
  const run = (after?: string) => reviewRun({ status: "running", nodes: { coder: { node_id: "coder", ...(after ? { delivery: { after } } : {}) } } as never, review_comments: [comment("rc-1"), comment("rc-2", { status: "resolved" })] });
  const { show } = await open(undefined, run());
  const bar = () => [head(true).replace(/.*bbbbbbb› /, ""), reads().length];
  const steps = [bar()];
  await show(reviewRun({ ...run(), name: "Renamed" }));
  steps.push(bar());
  await show(run("s1"));
  steps.push(bar());
  const slow = later(diffOf([changed("new.ts")]));
  review.on("GET /runs/*/diff/structured", slow.answer);
  await click("diff-changed-reload");
  steps.push(bar());
  slow.release();
  await settled();
  steps.push(bar());
  expect(steps).toEqual([
    ["+3 −1 2 files aaaaaaa → bbbbbbb‹fork → tip› [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right> 1‹Review page · 1 comment(s) pending›", 1],
    ["+3 −1 2 files aaaaaaa → bbbbbbb‹fork → tip› [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right> 1‹Review page · 1 comment(s) pending›", 1],
    ["+3 −1 2 files aaaaaaa → bbbbbbb‹fork → tip› [<refresh-cw>Diff changed · Reload] [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right> 1‹Review page · 1 comment(s) pending›", 1],
    ["+3 −1 2 files aaaaaaa → bbbbbbb‹fork → tip› <loader-circle> updating [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right> 1‹Review page · 1 comment(s) pending›", 2],
    ["+2 −1 1 file aaaaaaa → bbbbbbb‹fork → tip› [<list-collapse> Collapse all] [<list-tree> Expand all] <square-arrow-out-up-right> 1‹Review page · 1 comment(s) pending›", 2],
  ]);
});

it("says when there is nothing to read: on its way, no change, unreadable, archived", async () => {
  const said: Record<string, unknown> = {};
  const now = (name: string) => (said[name] = [look(document.body, true).slice(1), reads().length]);
  const slow = later(diffOf([changed("a.ts")]));
  await open(undefined, undefined, {}, { "GET /runs/*/diff/structured": slow.answer });
  now("on its way");
  expect(screen.getByTestId("diff-loading")).toHaveAttribute("aria-busy", "true");
  slow.release();
  await open([]);
  now("no change");
  await open(undefined, undefined, { diffs: { "*": new Status(500, { error: "git is broken" }) } });
  now("unreadable");
  review.state.diffs = { "*": diffOf([changed("a.ts")]) };
  await press("Retry");
  expect(folds()).toBe("o");
  await open(undefined, reviewRun({ status: "archived" }));
  now("archived");
  expect(said).toEqual({
    "on its way": [[], 1],
    "no change": [["<check> No changes", "‹Fork point and run tip are identical›"], 1],
    "unreadable": [["<circle-alert> Diff unavailable‹git is broken› [Retry]"], 1],
    "archived": [["<archive> Diff not preserved", "‹The run branch was deleted at cleanup›"], 0],
  });
});

it("of several repositories, one is chosen; its Review is the one it leads to (CORE-384)", async () => {
  const repos = { repos: [{ id: null, name: "shop", role: "primary", path: "/repos/shop", files: 1, comments: 0 }, { id: "api", name: "api", role: "secondary", path: "/repos/api", files: 0, comments: 0 }], read_only: [] };
  await open([changed("a.ts")], undefined, { repos, diffs: { "*": diffOf([changed("a.ts")]), "api||": diffOf([]) } });
  const first = [part("review-repo"), screen.getByTestId("diff-review-button").getAttribute("href")];
  fireEvent.click(within(screen.getByTestId("review-repo")).getByRole("button"));
  await settled();
  fireEvent.click(screen.getByRole("option", { name: /api/ }));
  await settled();
  expect([first, look(document.body).slice(1), reads()]).toEqual([
    [["[<folder-git2> shop 1/2 <chevron-down>]"], "/runs/r1/review"],
    ["[<folder-git2> api 2/2 <chevron-down>]", "<check> No changes"],
    ["GET /runs/r1/diff/structured", "GET /runs/r1/diff/structured?repo=api"],
  ]);
  review.state.diffs = { "*": diffOf([changed("b.ts")]) };
  await open([changed("b.ts")], undefined, { repos });
  fireEvent.click(within(screen.getByTestId("review-repo")).getByRole("button"));
  await settled();
  fireEvent.click(screen.getByRole("option", { name: /api/ }));
  await settled();
  expect([screen.getByTestId("diff-review-button").getAttribute("href"), [...document.querySelectorAll(".pi-expand")].map((a) => a.getAttribute("href"))]).toEqual(["/runs/r1/review?repo=api", ["/runs/r1/review?repo=api"]]);
});
