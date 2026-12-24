import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import ReviewPage from "../review/components/ReviewPage";
import type { DiffFile } from "../shared/generated/DiffFile";
import type { DiffHunk } from "../shared/generated/DiffHunk";
import type { ReviewComment } from "../shared/generated/ReviewComment";
import type { ReviewRepos } from "../shared/generated/ReviewRepos";
import type { RunRefs } from "../shared/generated/RunRefs";
import type { RunState } from "../shared/generated/RunState";
import type { StructuredDiff } from "../shared/generated/StructuredDiff";
import { resetActorsForTests } from "../shared/actors/store";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { at, setClock } from "./clock";
import { type Asked, fakeDaemon, Status } from "./daemon";
import { settled } from "./hands";
import { seen } from "./seen";

/**
 * The Review page over a daemon in memory, with the real diff component: what the scenarios of
 * `review/*.test.tsx` share. The Run is `r1`, « Nightly », of the pipeline `ship`; Coder has
 * delivered, Critic is at work in its own worktree. It is 10:00 on 1 December 2026.
 */
export { at } from "./clock";
export { click, hint, key, press, settled, tab, type } from "./hands";

export const sha = (letter: string) => letter.repeat(40);

/** A hunk that starts at the lines `from` of both sides: `" kept"`, `"-gone"`, `"+new"`. */
export function hunk(lines: string[], [oldStart, newStart] = [1, 1], header = ""): DiffHunk {
  let [before, after] = [oldStart, newStart];
  const read = lines.map((l) => {
    const kind = l[0] === "+" ? ("add" as const) : l[0] === "-" ? ("del" as const) : ("context" as const);
    return { kind, content: l.slice(1), old_no: kind === "add" ? null : before++, new_no: kind === "del" ? null : after++ };
  });
  return { old_start: oldStart, old_lines: before - oldStart, new_start: newStart, new_lines: after - newStart, header, lines: read };
}
/** A changed file of a diff; its counts are those of its hunks. */
export function changed(path: string, hunks: DiffHunk[] = [hunk([" one", "-two", "+TWO", "+three"])], over: Partial<DiffFile> = {}): DiffFile {
  const count = (kind: string) => hunks.flatMap((h) => h.lines).filter((l) => l.kind === kind).length;
  return { old_path: path, new_path: path, status: "modified", binary: false, additions: count("add"), deletions: count("del"), hunks, ...over };
}
export const diffOf = (files: DiffFile[], over: Partial<StructuredDiff> = {}): StructuredDiff => ({
  from_ref: "fork", to_ref: "tip", from_sha: sha("a"), to_sha: sha("b"), three_dot: true, files,
  additions: files.reduce((n, f) => n + f.additions, 0), deletions: files.reduce((n, f) => n + f.deletions, 0), files_changed: files.length, ...over,
});

export const REFS: RunRefs = {
  default_from: "fork", default_to: "tip",
  refs: [
    { id: "fork", kind: "fork", label: "Fork point", git_ref: sha("a"), sha: sha("a") },
    { id: "node:coder:1:before", kind: "before", label: "Coder · iter 1 · before", git_ref: sha("a"), sha: sha("a"), node_id: "coder", node_name: "Coder", iter: 1 },
    { id: "node:coder:1:after", kind: "after", label: "Coder · iter 1 · after", git_ref: sha("b"), sha: sha("b"), node_id: "coder", node_name: "Coder", iter: 1 },
    { id: "live:critic", kind: "live", label: "Critic · iter 1 · live", git_ref: "pdo/sub-r1-critic", sha: null, node_id: "critic", node_name: "Critic", iter: 1 },
    { id: "tip", kind: "tip", label: "Run tip", git_ref: "pdo/run-r1", sha: sha("b") },
  ],
  deliveries: [
    { node_id: "coder", node_name: "Coder", iter: 1, status: "delivered", before: "node:coder:1:before", after: "node:coder:1:after" },
    { node_id: "critic", node_name: "Critic", iter: 1, status: "running", before: "tip", live: "live:critic" },
  ],
};

export const reviewRun = (over: Partial<RunState> = {}): RunState =>
  ({
    run_id: "r1", name: "Nightly", pipeline_name: "ship", status: "completed", input: null, started_at: at("08:00"), completed_at: at("09:00"),
    nodes: {}, node_defs: [], edges: [], loop_states: {}, sandbox: "none", ...over,
  }) as unknown as RunState;

/** A comment sent on `src/main.tsx`, line 2 of the new side. */
export const comment = (id: string, over: Partial<ReviewComment> = {}): ReviewComment => ({
  id, path: "src/main.tsx", side: "new", line: 2, from_ref: "fork", to_ref: "tip", from_sha: sha("a"), to_sha: sha("b"),
  text: `Remark ${id}`, excerpt: "", author: "user", sent_at: at("09:30"), status: "sent", ...over,
});

/** What the daemon holds. A diff is under `repo|from|to`, else under `*`; a file under `ref:path`. */
export interface Held {
  run: RunState;
  refs: Record<string, RunRefs>;
  repos: ReviewRepos;
  diffs: Record<string, StructuredDiff | Status>;
  files: Record<string, string>;
  /** What the daemon says of a comment on the displayed pair, by id. */
  mapped: Record<string, { outdated: boolean; mapped_line?: number; moved?: boolean }>;
  denied: Record<string, string>;
}
export let review: ReturnType<typeof stand>;

function stand(held: Partial<Held>, routes: Parameters<typeof fakeDaemon>[0] = {}) {
  const state: Held = {
    run: reviewRun(), refs: { "": REFS },
    repos: { repos: [{ id: null, name: "shop", role: "primary", path: "/repos/shop", files: 2, comments: 0 }], read_only: [] },
    diffs: { "*": diffOf([changed("src/main.tsx"), changed("docs/guide.md", [hunk(["+# Guide"], [0, 1])], { status: "added", old_path: null })]) },
    files: {}, mapped: {}, denied: {}, ...held,
  };
  return Object.assign(fakeDaemon({
    "GET /ext": [], "GET /runs": [], "GET /projects": [], "GET /projects/deleted": [],
    "GET /runs/*": () => state.run,
    "GET /runs/*/refs": ({ query }: Asked) => state.refs[query.repo ?? ""] ?? new Status(404, { error: "no such repository" }),
    "GET /runs/*/review/repos": () => state.repos,
    "GET /runs/*/diff/structured": ({ query }: Asked) => state.diffs[[query.repo ?? "", query.from ?? "", query.to ?? ""].join("|")] ?? state.diffs["*"],
    "GET /runs/*/file": ({ query }: Asked) => state.files[`${query.ref}:${query.path}`] ?? "",
    "GET /runs/*/review/comments": () => ({ comments: (state.run.review_comments ?? []).map((c) => ({ ...c, ...state.mapped[c.id] })) }),
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { verb: string | { action: string } }[] }).operations.map(({ verb }) => {
        const sentence = state.denied[typeof verb === "string" ? verb : verb.action];
        return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
      }),
    }),
    ...routes,
  }), { state });
}

/** What is on screen: `see(el)` brings an element in view, `see(el, false)` takes it out. The file cards are, unless `far`. */
export let eyes: ReturnType<typeof openEyes>;
function openEyes() {
  const watched = new Map<object, [IntersectionObserverCallback, Set<Element>]>();
  const sizes = new Map<object, [() => void, Set<Element>]>();
  const tell = (of: object, target: Element, isIntersecting: boolean) => act(() => watched.get(of)?.[0]([{ target, isIntersecting } as IntersectionObserverEntry], of as IntersectionObserver));
  const state = { far: false, /** Where an element is on screen, for the scenarios that scroll. */ rect: (() => undefined) as (el: Element) => Partial<DOMRect> | undefined };
  // A column of the diff is 500 px wide: below 1, the component draws no comment in it.
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const wide = this.matches("[class*=diff-table-wrapper], [class*=diff-table-scroll-container], .diff-view-wrapper *");
    return { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, height: 0, width: wide ? 500 : 0, toJSON: () => ({}), ...state.rect(this) } as DOMRect;
  });
  vi.stubGlobal("IntersectionObserver", class {
    constructor(heard: IntersectionObserverCallback) { watched.set(this, [heard, new Set()]); }
    observe(el: Element) {
      watched.get(this)?.[1].add(el);
      if (!state.far && el.matches("[data-testid=review-file]")) setTimeout(() => watched.get(this)?.[0]([{ target: el, isIntersecting: true } as unknown as IntersectionObserverEntry], this as never));
    }
    unobserve(el: Element) { watched.get(this)?.[1].delete(el); }
    disconnect() { watched.delete(this); }
  });
  vi.stubGlobal("ResizeObserver", class {
    constructor(heard: () => void) { sizes.set(this, [heard, new Set()]); }
    observe(el: Element) { sizes.get(this)?.[1].add(el); }
    unobserve(el: Element) { sizes.get(this)?.[1].delete(el); }
    disconnect() { sizes.delete(this); }
  });
  return Object.assign(state, {
    see: (el: Element, on = true) => { for (const [of, [, els]] of [...watched]) if (els.has(el)) tell(of, el, on); },
    /** An element changed size: whoever watches it hears so. */
    resized: (el: Element) => act(() => { for (const [heard, els] of [...sizes.values()]) if (els.has(el)) heard(); }),
  });
}

export function aroundEachReview() {
  const { scrollIntoView } = Element.prototype;
  beforeEach(() => {
    localStorage.clear();
    sessionStorage.clear();
  });
  afterEach(() => {
    cleanup();
    resetToasts();
    resetExtensions();
    resetActorsForTests();
    Element.prototype.scrollIntoView = scrollIntoView;
    window.history.replaceState(null, "", "/");
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(review.unknown.join()).toBe("");
  });
}

/** A part of the review alone on screen, given the Run the daemon holds. */
export async function openPart(ui: (run: RunState) => ReactElement, held: Partial<Held> = {}, routes?: Parameters<typeof fakeDaemon>[0]) {
  cleanup();
  review = stand(held, routes);
  eyes = openEyes();
  setClock();
  const view = render(ui(review.state.run));
  await settled();
  return { ...view, show: async (run: RunState) => ((review.state.run = run), view.rerender(ui(run)), settled()) };
}

/** Open the page at its address, `?…` in `search`, the daemon holding `held`; one that was open is closed. `far`: the files are off screen. */
export async function openReview(search = "", held: Partial<Held> = {}, routes?: Parameters<typeof fakeDaemon>[0], far = false) {
  cleanup();
  window.history.replaceState(null, "", `/runs/r1/review${search}`);
  review = stand(held, routes);
  eyes = openEyes();
  eyes.far = far;
  // The diff component draws again until its number is new: one number for all would keep it there for ever.
  let drawn = 0;
  vi.spyOn(Math, "random").mockImplementation(() => (drawn = (drawn + 0.1234567) % 1));
  // It measures its line numbers on a canvas, which jsdom has not: 8 px a character.
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ measureText: (text: string) => ({ width: text.length * 8 }) } as never);
  setClock();
  const page = render(<ReviewPage runId="r1" />);
  await settled();
  await settled();
  return page;
}

export const look = (el: Element, titles = false) => seen(el, { titles });
/** What a part of the page says, its hovers with `titles`. */
export const part = (testId: string, titles = false) => {
  const el = screen.queryByTestId(testId);
  return el ? look(el, titles) : [`(no ${testId})`];
};
export const sent = () => review.asked(/^(POST|PUT|DELETE) (?!\/authorize|\/actors)/);
/** What the page asked of the diff and of the comments' places. */
export const reads = () => review.asked(/structured|comments/);
export const card = (path = "src/main.tsx") => document.querySelector<HTMLElement>(`[data-testid="review-file"][data-path="${path}"]`)!;
/** The line of a file, on one side: its row, as the diff draws it. */
export const line = (n: number, side: "old" | "new" = "new", path = "src/main.tsx") =>
  (card(path).querySelector(`td.diff-line-${side}-num > span[data-line-num="${n}"]`) ?? card(path).querySelector(`span[data-line-${side}-num="${n}"]`))?.closest("tr");
/** Open the editor of a line by its « + ». */
export const plus = async (n: number, side: "old" | "new" = "new", path = "src/main.tsx") => (fireEvent.mouseDown(line(n, side, path)!.querySelector("[data-add-widget] button")!), settled());
export const threads = (titles = false) => screen.queryAllByTestId("review-comment").map((el) => look(el, titles));
export const thread = (id: string) => document.querySelector<HTMLElement>(`[data-comment-id="${id}"]`)!;
export const inThread = async (id: string, name: string | RegExp) => (fireEvent.click(within(thread(id)).getByRole("button", { name })), settled());
