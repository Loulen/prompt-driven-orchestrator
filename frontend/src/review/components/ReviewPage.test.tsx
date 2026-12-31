import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, configure, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import ReviewPage from "./ReviewPage";
import type { ReviewComment } from "../../shared/generated/ReviewComment";
import type { RunRefs } from "../../shared/generated/RunRefs";
import type { RunState } from "../../shared/generated/RunState";
import type { StructuredDiff } from "../../shared/generated/StructuredDiff";
import type { DiffFile } from "../../shared/generated/DiffFile";

// The Review page (#749): pair from the URL, refs from the daemon, files from the
// structured diff, the third-party body mocked to a marker (its own rendering is
// the library's business; the e2e FP exercises the real one).

// The page renders a whole diff per test: on a loaded machine the first paint
// alone can take longer than the default second of `waitFor` / `findBy`.
configure({ asyncUtilTimeout: 5000 });

vi.mock("../../run/api/runs", () => ({
  fetchRun: vi.fn(),
}));

vi.mock("../../run/api/artifacts", () => ({
  fetchRunRefs: vi.fn(),
  fetchRunFileAtRef: vi.fn(),
  fetchArtifact: vi.fn(),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
}));
vi.mock("../api/comments", () => ({
  fetchReviewComments: vi.fn(),
  sendReviewComments: vi.fn(),
  resendReviewComments: vi.fn(),
  resolveReviewComment: vi.fn(),
  reopenReviewComment: vi.fn(),
}));
vi.mock("../api/diff", () => ({
  fetchRunStructuredDiff: vi.fn(),
  // CORE-384: one repository unless a test says otherwise — no selector.
  fetchReviewRepos: vi.fn().mockResolvedValue({ repos: [{ id: null, name: "repo", role: "primary", path: "/repo", files: 1, comments: 0 }], read_only: [] }),
}));

// The socket mock hands the test the subscriber, so a `review_comment_replied`
// push can be simulated (#751).
const socketSubscribers: ((msg: unknown) => void)[] = [];
vi.mock("../../run/store/useDaemonSocket", () => ({
  useDaemonSocket: () => ({
    status: "connected",
    subscribe: (fn: (msg: unknown) => void) => {
      socketSubscribers.push(fn);
      return () => {
        const i = socketSubscribers.indexOf(fn);
        if (i >= 0) socketSubscribers.splice(i, 1);
      };
    },
  }),
}));

// The body mock exposes the two seams #750 plugs into: a `+` per side/line that
// opens `renderWidgetLine`, and one extend slot per `extendData` entry rendered
// through `renderExtendLine`. Like the library (0.1.7), a new `data` mounts the
// whole view again, whose rows come in a second render of the same task:
// whatever lives inside is gone (CORE-725).
vi.mock("@git-diff-view/react", async () => {
  const React = await import("react");
  const SplitSide = { old: 1, new: 2 } as const;
  type Slot = { data: unknown };
  type Props = {
    diffViewMode: string;
    data: { hunks: string[]; oldFile: { content: string }; newFile: { content: string } };
    extendData?: { oldFile?: Record<string, Slot>; newFile?: Record<string, Slot> };
    renderWidgetLine?: (a: { side: number; lineNumber: number; diffFile: unknown; onClose: () => void }) => React.ReactNode;
    renderExtendLine?: (a: { side: number; lineNumber: number; data: unknown; diffFile: unknown; onUpdate: () => void }) => React.ReactNode;
  };
  let mounts = 0;
  const DiffView = (props: Props) => {
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new `data` is a new view
    const key = React.useMemo(() => (mounts += 1), [props.data]);
    return <View key={key} {...props} />;
  };
  const View = (props: Props) => {
    const [built, setBuilt] = React.useState(false);
    React.useLayoutEffect(() => setBuilt(true), []);
    const [widget, setWidget] = React.useState<{ side: number; line: number } | null>(null);
    const slots: React.ReactNode[] = [];
    for (const [sideName, side] of [["old", SplitSide.old], ["new", SplitSide.new]] as const) {
      const rec = props.extendData?.[sideName === "old" ? "oldFile" : "newFile"] ?? {};
      for (const [line, slot] of Object.entries(rec)) {
        slots.push(
          <div key={`${sideName}-${line}`} data-testid="mock-extend" data-side={sideName} data-line={line}>
            {props.renderExtendLine?.({ side, lineNumber: Number(line), data: slot.data, diffFile: null, onUpdate: () => {} })}
          </div>,
        );
      }
    }
    return (
      <div
        data-testid="mock-diff-view"
        data-diff-mode={props.diffViewMode}
        data-hunks={props.data.hunks.length}
        data-has-content={Boolean(props.data.oldFile.content || props.data.newFile.content)}
      >
        <button type="button" data-testid="mock-add-new-2" onClick={() => setWidget({ side: SplitSide.new, line: 2 })} />
        {/* A line of context unfolded by hand: on screen, in no hunk. */}
        <button type="button" data-testid="mock-add-new-60" onClick={() => setWidget({ side: SplitSide.new, line: 60 })} />
        <button type="button" data-testid="mock-add-old-2" onClick={() => setWidget({ side: SplitSide.old, line: 2 })} />
        {widget && (
          <div data-testid="mock-widget">
            {props.renderWidgetLine?.({ side: widget.side, lineNumber: widget.line, diffFile: null, onClose: () => setWidget(null) })}
          </div>
        )}
        {built && slots}
      </div>
    );
  };
  return { DiffModeEnum: { Split: "split", Unified: "unified" }, SplitSide, DiffView };
});

// CORE-205: the page asks once which gestures the caller may not make; all
// allowed unless a test says otherwise.
vi.mock("../../shared/authorization/api", async (orig) => ({
  ...(await orig<typeof import("../../shared/authorization/api")>()),
  askAuthorization: vi.fn(),
}));

import { askAuthorization, type OperationQuestion } from "../../shared/authorization/api";
import { fetchRun } from "../../run/api/runs";
import { fetchRunFileAtRef, fetchRunRefs } from "../../run/api/artifacts";
import { fetchReviewComments, sendReviewComments, resendReviewComments, resolveReviewComment, reopenReviewComment } from "../api/comments";
import { fetchReviewRepos, fetchRunStructuredDiff } from "../api/diff";

const mockedRun = vi.mocked(fetchRun);
const mockedList = vi.mocked(fetchReviewComments);
const mockedRefs = vi.mocked(fetchRunRefs);
const mockedDiff = vi.mocked(fetchRunStructuredDiff);
const mockedFile = vi.mocked(fetchRunFileAtRef);
const mockedSend = vi.mocked(sendReviewComments);
const mockedResend = vi.mocked(resendReviewComments);
const mockedResolve = vi.mocked(resolveReviewComment);
const mockedReopen = vi.mocked(reopenReviewComment);
const mockedAsk = vi.mocked(askAuthorization);
const allowAll = (ops: OperationQuestion[]) => Promise.resolve(ops.map(() => ({ decision: "allow" as const })));

const RUN_ID = "20260909-125942-c7e2c65";

function makeRun(overrides: Partial<RunState> = {}): RunState {
  return {
    collection_states: {},
    switch_states: {},
    sandbox: "off",
    sessions_spawned: 0,
    run_id: RUN_ID,
    status: "completed",
    pipeline_name: "implement-loop",
    input: "x",
    started_at: "2026-09-09T00:00:00Z",
    completed_at: "2026-09-09T01:00:00Z",
    nodes: {},
    edges: [],
    node_defs: [],
    start_node: undefined,
    end_node: undefined,
    loop_states: {},
    foreach_states: {},
    ...overrides,
  };
}

const REFS: RunRefs = {
  default_from: "fork",
  default_to: "tip",
  refs: [
    { id: "fork", kind: "fork", label: "Fork point", git_ref: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
    { id: "node:impl:1:before", kind: "before", label: "implement · iter 1 · before", git_ref: "a", sha: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", node_id: "impl", node_name: "implement", iter: 1 },
    { id: "node:impl:1:after", kind: "after", label: "implement · iter 1 · after", git_ref: "b", sha: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", node_id: "impl", node_name: "implement", iter: 1 },
    { id: "tip", kind: "tip", label: "Run tip", git_ref: `pdo/run-${RUN_ID}`, sha: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" },
  ],
  deliveries: [
    { node_id: "impl", node_name: "implement", iter: 1, status: "delivered", before: "node:impl:1:before", after: "node:impl:1:after" },
  ],
};

function file(overrides: Partial<DiffFile> & { path: string }): DiffFile {
  const { path, ...rest } = overrides;
  return {
    old_path: path,
    new_path: path,
    status: "modified",
    binary: false,
    additions: 2,
    deletions: 1,
    hunks: [
      {
        old_start: 1,
        old_lines: 2,
        new_start: 1,
        new_lines: 3,
        header: "",
        lines: [
          { kind: "context", content: "a", old_no: 1, new_no: 1 },
          { kind: "del", content: "b", old_no: 2, new_no: null },
          { kind: "add", content: "B", old_no: null, new_no: 2 },
          { kind: "add", content: "C", old_no: null, new_no: 3 },
        ],
      },
    ],
    ...rest,
  };
}

function diff(files: DiffFile[], extra: Partial<StructuredDiff> = {}): StructuredDiff {
  return {
    from_ref: "fork",
    to_ref: "tip",
    from_sha: "a",
    to_sha: "b",
    three_dot: true,
    files,
    additions: files.reduce((s, f) => s + f.additions, 0),
    deletions: files.reduce((s, f) => s + f.deletions, 0),
    files_changed: files.length,
    ...extra,
  };
}

const TWO = diff([file({ path: "src/main.tsx" }), file({ path: "web/adr/0068.md", status: "added", old_path: null, deletions: 0 })]);

function goto(search = "") {
  window.history.replaceState(null, "", `/runs/${RUN_ID}/review${search}`);
}

beforeEach(() => {
  vi.clearAllMocks();
  socketSubscribers.length = 0;
  localStorage.clear();
  sessionStorage.clear();
  mockedRun.mockResolvedValue(makeRun());
  // #752: by default the daemon maps nothing (no `outdated` field) — comments show where written.
  mockedList.mockResolvedValue({ comments: [] });
  mockedRefs.mockResolvedValue(REFS);
  mockedDiff.mockResolvedValue(TWO);
  mockedFile.mockResolvedValue("a\nB\nC\n");
  mockedAsk.mockImplementation(allowAll);
  goto();
});

describe("ReviewPage (#749)", () => {
  it("loads fork → tip by default: file list, stats, both pickers labelled", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, undefined);
    expect(screen.getByTestId("review-stats")).toHaveTextContent("2 files");
    expect(screen.getByTestId("review-stats")).toHaveTextContent("+4");
    expect(screen.getByTestId("review-stats")).toHaveTextContent("−1");
    await waitFor(() => expect(screen.getByTestId("review-from")).toHaveTextContent("Fork point"));
    expect(screen.getByTestId("review-to")).toHaveTextContent("Run tip");
    expect(screen.getByTestId("review-to")).toHaveTextContent("bbbbbbb");
    // Left list: a folder tree (CORE-84), +/- per row.
    const rows = screen.getAllByTestId("review-file-row");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent("main.tsx");
    expect(rows[0]).toHaveTextContent("+2");
    expect(rows[0]).toHaveTextContent("−1");
    expect(screen.getAllByTestId("review-dir-row").map((r) => r.textContent)).toEqual(["src", "web/adr"]);
    // Default pair: no reset, no delivery chip.
    expect(screen.queryByTestId("review-reset")).toBeNull();
    expect(screen.queryByTestId("review-delivery-chip")).toBeNull();
    // Split is the default; the body gets it.
    expect(screen.getByTestId("review-view-toggle")).toHaveAttribute("data-view", "split");
    expect(screen.getAllByTestId("mock-diff-view")[0]).toHaveAttribute("data-diff-mode", "split");
    expect(screen.getByTestId("review-back")).toHaveTextContent("implement-loop");
  });

  it("follows the daemon's default: fork → working tree while the Run's worktree exists (#835)", async () => {
    const WT_REFS: RunRefs = {
      ...REFS,
      default_to: "worktree",
      refs: [
        ...REFS.refs,
        { id: "worktree", kind: "worktree", label: "Working tree", git_ref: `.pdo/runs/${RUN_ID}/worktree`, sha: "7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7" },
      ],
    };
    mockedRefs.mockResolvedValue(WT_REFS);
    mockedRun.mockResolvedValue(makeRun({ status: "running", completed_at: null }));
    mockedDiff.mockResolvedValue(diff([file({ path: "README.md" })], { to_ref: "worktree", to_sha: "7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7ee7" }));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(1));
    // One fetch, the daemon's default (no pair) — never a tip fetch first.
    expect(mockedDiff).toHaveBeenCalledTimes(1);
    expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, undefined);
    expect(screen.getByTestId("review-to")).toHaveTextContent("Working tree");
    expect(screen.getByTestId("review-to")).toHaveTextContent("7ee7ee7");
    expect(window.location.search).toBe("");
    expect(screen.queryByTestId("review-reset")).toBeNull();
    expect(screen.getByTestId("review-worktree-note")).toHaveTextContent("uncommitted");
    // The context expansion reads the new side at the worktree ref.
    await waitFor(() => expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "README.md", "worktree"));
    // Tip stays one click away, and is then explicit in the URL; the reset goes back to the default.
    fireEvent.click(screen.getByTestId("review-to"));
    fireEvent.click(screen.getByTestId("review-ref-option-tip"));
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, { from: "fork", to: "tip" }));
    expect(window.location.search).toBe("?from=fork&to=tip");
    expect(screen.getByTestId("review-reset")).toHaveTextContent("Fork point → Working tree");
    // An action named as one, not read as the pair on display (CORE-380 FP).
    expect(screen.getByTestId("review-reset")).toHaveAccessibleName("Back to the default pair · Fork point → Working tree");
    fireEvent.click(screen.getByTestId("review-reset"));
    await waitFor(() => expect(window.location.search).toBe(""));
    expect(screen.getByTestId("review-to")).toHaveTextContent("Working tree");
  });

  it("leads the picker with the remote source, the rest under one « Other » (CORE-380)", async () => {
    const UP_REFS: RunRefs = {
      ...REFS,
      default_from: "upstream",
      // The daemon lists the fork first: the picker still leads with the remote.
      refs: [
        REFS.refs[0],
        { id: "upstream", kind: "upstream", label: "origin/main", git_ref: "origin/main", sha: "cccccccccccccccccccccccccccccccccccccccc" },
        { id: "source", kind: "source", label: "main (local)", git_ref: "main", sha: "dddddddddddddddddddddddddddddddddddddddd" },
        ...REFS.refs.slice(1),
      ],
    };
    mockedRefs.mockResolvedValue(UP_REFS);
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-from")).toHaveTextContent("origin/main"));
    fireEvent.click(screen.getByTestId("review-from"));
    const pop = screen.getByTestId("review-ref-popover-from");
    const options = within(pop)
      .getAllByRole("option")
      .map((o) => o.getAttribute("data-testid"))
      .filter((id) => !id?.startsWith("review-ref-option-node:"));
    expect(options).toEqual([
      "review-ref-option-upstream",
      "review-ref-option-fork",
      "review-ref-option-source",
      "review-ref-option-tip",
    ]);
    expect(within(pop).getAllByText("Other")).toHaveLength(1);
    // The remote source said at the top of the list, never as a native title (CORE-380 FP).
    expect(screen.getByTestId("review-ref-note-from")).toHaveTextContent(
      "origin/main at the time of the Review · default reference",
    );
    expect(screen.getByTestId("review-ref-note-from")).toHaveTextContent("The fork point stays in this list");
    expect(screen.getByTestId("review-from")).not.toHaveAttribute("title");
    // The fork point is named alone: its SHA is on the right, short.
    expect(screen.getByTestId("review-ref-option-fork")).not.toHaveTextContent("aaaaaaaaaaaaaaaaaaaa");
  });

  it("fetches the full content at both refs for context expansion, only for existing sides", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    await waitFor(() => expect(mockedFile).toHaveBeenCalledTimes(3));
    // Modified file: both sides at their ref ids.
    expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "src/main.tsx", "fork");
    expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "src/main.tsx", "tip");
    // Added file: only the new side.
    expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "web/adr/0068.md", "tip");
    await waitFor(() =>
      expect(screen.getAllByTestId("mock-diff-view")[0]).toHaveAttribute("data-has-content", "true"),
    );
  });

  it("opens a delivery pair from the URL: chip, reset, two-dot fetch by ids", async () => {
    goto("?from=node%3Aimpl%3A1%3Abefore&to=node%3Aimpl%3A1%3Aafter");
    mockedDiff.mockResolvedValue(diff([file({ path: "src/main.tsx" })], { three_dot: false }));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(1));
    expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, { from: "node:impl:1:before", to: "node:impl:1:after" });
    await waitFor(() => expect(screen.getByTestId("review-delivery-chip")).toBeInTheDocument());
    expect(screen.getByTestId("review-delivery-chip")).toHaveTextContent("Reviewing the delivery of implement · iter 1");
    expect(screen.getByTestId("review-from")).toHaveTextContent("implement · iter 1 · before");
    expect(screen.getByTestId("review-to")).toHaveTextContent("implement · iter 1 · after");
    expect(screen.getByTestId("review-reset")).toBeInTheDocument();

    // "Whole Run instead" goes back to the default pair and the short URL.
    fireEvent.click(screen.getByTestId("review-whole-run"));
    await waitFor(() => expect(mockedDiff).toHaveBeenLastCalledWith(RUN_ID, undefined));
    expect(window.location.search).toBe("");
  });

  it("picking a delivery row in a picker sets both sides and the URL", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-from")).toHaveTextContent("Fork point"));
    fireEvent.click(screen.getByTestId("review-to"));
    const pop = screen.getByTestId("review-ref-popover-to");
    expect(within(pop).getByTestId("review-ref-option-fork")).toBeDisabled(); // used on the other side
    fireEvent.click(within(pop).getByTestId("review-delivery-impl-1"));
    await waitFor(() =>
      expect(mockedDiff).toHaveBeenLastCalledWith(RUN_ID, { from: "node:impl:1:before", to: "node:impl:1:after" }),
    );
    expect(window.location.search).toBe("?from=node%3Aimpl%3A1%3Abefore&to=node%3Aimpl%3A1%3Aafter");
    expect(screen.queryByTestId("review-ref-popover-to")).toBeNull();
  });

  it("picking one side only changes that side; swap exchanges them", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-from")).toHaveTextContent("Fork point"));
    fireEvent.click(screen.getByTestId("review-to"));
    fireEvent.click(within(screen.getByTestId("review-ref-popover-to")).getByTestId("review-ref-option-node:impl:1:after"));
    await waitFor(() => expect(mockedDiff).toHaveBeenLastCalledWith(RUN_ID, { from: "fork", to: "node:impl:1:after" }));
    fireEvent.click(screen.getByTestId("review-swap"));
    await waitFor(() => expect(mockedDiff).toHaveBeenLastCalledWith(RUN_ID, { from: "node:impl:1:after", to: "fork" }));
  });

  it("shows « Nothing to compare » for the same ref twice, without fetching", async () => {
    goto("?from=tip&to=tip");
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-empty")).toHaveTextContent("Nothing to compare"));
    expect(mockedDiff).not.toHaveBeenCalled();
  });

  it("shows « No changes » for identical trees", async () => {
    mockedDiff.mockResolvedValue(diff([]));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-empty")).toHaveTextContent("No changes"));
  });

  it("falls back to the default side for an unknown ref in the URL, with a notice", async () => {
    goto("?from=node%3Aghost%3A1%3Abefore&to=tip");
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-notice")).toBeInTheDocument());
    expect(screen.getByTestId("review-notice")).toHaveTextContent('Unknown ref "node:ghost:1:before"');
    await waitFor(() => expect(screen.getByTestId("review-from")).toHaveTextContent("Fork point"));
    expect(window.location.search).toBe("");
  });

  it("remembers the Split | Unified toggle on this browser", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("mock-diff-view")).toHaveLength(2));
    fireEvent.click(screen.getByTestId("review-view-unified"));
    expect(localStorage.getItem("pdo.review.view")).toBe("unified");
    expect(screen.getByTestId("review-view-toggle")).toHaveAttribute("data-view", "unified");
    expect(screen.getAllByTestId("mock-diff-view")[0]).toHaveAttribute("data-diff-mode", "unified");
  });

  it("starts unified when the browser remembers it", async () => {
    localStorage.setItem("pdo.review.view", "unified");
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("mock-diff-view")).toHaveLength(2));
    expect(screen.getAllByTestId("mock-diff-view")[0]).toHaveAttribute("data-diff-mode", "unified");
  });

  it("collapses and expands a file from its header; the list click scrolls and expands", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    const card = screen.getAllByTestId("review-file")[0];
    fireEvent.click(within(card).getByTestId("review-file-header"));
    expect(card).toHaveAttribute("data-collapsed", "true");
    expect(within(card).queryByTestId("review-file-body")).toBeNull();
    fireEvent.click(screen.getAllByTestId("review-file-row")[0]);
    expect(card).toHaveAttribute("data-collapsed", "false");
    // Collapse all, then expand all.
    fireEvent.click(screen.getByTestId("review-collapse-all"));
    for (const c of screen.getAllByTestId("review-file")) expect(c).toHaveAttribute("data-collapsed", "true");
    fireEvent.click(screen.getByTestId("review-collapse-all"));
    for (const c of screen.getAllByTestId("review-file")) expect(c).toHaveAttribute("data-collapsed", "false");
  });

  it("folds a card from its toggle, a button that holds no other control, the file name apart from its folders", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    const card = screen.getAllByTestId("review-file")[0];
    const toggle = within(card).getByTestId("review-file-toggle");
    expect(toggle.tagName).toBe("BUTTON");
    expect(toggle.querySelector("button, a, input, [role='button']")).toBeNull();
    expect(within(card).getByTestId("review-file-header")).not.toHaveAttribute("role");
    expect(toggle.querySelector(".rv-fc__base")?.textContent).not.toContain("/");
    expect(toggle).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(toggle);
    expect(card).toHaveAttribute("data-collapsed", "true");
    expect(within(card).getByTestId("review-file-toggle")).toHaveAttribute("aria-expanded", "false");
  });

  it("marks a file « Viewed »: its card folds, the bar counts it, the tree checks it, and it stays across a reload", async () => {
    const { unmount } = render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    expect(screen.getByTestId("review-viewed-count")).toHaveTextContent("0/2 viewed");
    const card = screen.getAllByTestId("review-file")[0];
    fireEvent.click(within(card).getByRole("checkbox", { name: /^Viewed / }));
    expect(card).toHaveAttribute("data-viewed", "true");
    expect(card).toHaveAttribute("data-collapsed", "true");
    expect(screen.getByTestId("review-viewed-count")).toHaveTextContent("1/2 viewed");
    expect(within(screen.getAllByTestId("review-file-row")[0]).getByTestId("review-file-row-viewed")).toBeInTheDocument();
    unmount();

    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    const again = screen.getAllByTestId("review-file")[0];
    expect(again).toHaveAttribute("data-viewed", "true");
    // A viewed file opens folded.
    expect(again).toHaveAttribute("data-collapsed", "true");
    // Unmarked, the card unfolds again.
    fireEvent.click(within(again).getByRole("checkbox", { name: /^Viewed / }));
    expect(again).toHaveAttribute("data-viewed", "false");
    expect(again).toHaveAttribute("data-collapsed", "false");
    expect(screen.getByTestId("review-viewed-count")).toHaveTextContent("0/2 viewed");
  });

  it("toggles « Viewed » on the current file with v", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    // The page binds its keys in effects: let the render that showed the files
    // settle first, so the key is not handled by the listener of an older render
    // (on a loaded machine, the full suite made this flaky).
    await act(async () => {});
    fireEvent.keyDown(window, { key: "v" });
    await waitFor(() => expect(screen.getAllByTestId("review-file")[0]).toHaveAttribute("data-viewed", "true"));
    expect(screen.getByTestId("review-viewed-count")).toHaveTextContent("1/2 viewed");
  });

  it("filters the file list", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file-row")).toHaveLength(2));
    fireEvent.change(screen.getByTestId("review-file-filter"), { target: { value: "adr" } });
    expect(screen.getAllByTestId("review-file-row")).toHaveLength(1);
    expect(screen.getByTestId("review-file-count")).toHaveTextContent("1");
  });

  it("says the diff is not preserved for an archived Run and disables the pickers", async () => {
    mockedRun.mockResolvedValue(makeRun({ status: "archived" }));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-archived")).toBeInTheDocument());
    expect(screen.getByText("Diff not preserved for archived runs")).toBeInTheDocument();
    expect(screen.getByTestId("review-from")).toBeDisabled();
    expect(screen.getByTestId("review-to")).toBeDisabled();
  });

  it("says a Run sans dépôt has nothing to review, without asking for a diff (CORE-383)", async () => {
    mockedRun.mockResolvedValue(makeRun({ no_repo: true }));
    mockedDiff.mockClear();
    mockedRefs.mockClear();
    vi.mocked(fetchReviewRepos).mockClear();
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-no-repo")).toHaveTextContent("This Run has no repository"));
    expect(screen.queryByTestId("review-error")).toBeNull();
    expect(mockedDiff).not.toHaveBeenCalled();
    // Nothing a Run sans dépôt would refuse is asked (no 409 in the console), and
    // no control of a diff is left on the bar: no pair, no swap, no Split/Unified (CORE-383 FP).
    expect(mockedRefs).not.toHaveBeenCalled();
    expect(fetchReviewRepos).not.toHaveBeenCalled();
    expect(screen.queryByTestId("review-refpair")).toBeNull();
    expect(screen.queryByTestId("review-swap")).toBeNull();
    expect(screen.queryByTestId("review-view-toggle")).toBeNull();
  });

  it("renders binary and pure-rename bodies as words, not tables", async () => {
    mockedDiff.mockResolvedValue(
      diff([
        file({ path: "img.png", status: "added", old_path: null, binary: true, additions: 0, deletions: 0, hunks: [] }),
        file({ path: "b.ts", status: "renamed", old_path: "a.ts", additions: 0, deletions: 0, hunks: [] }),
      ]),
    );
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    expect(screen.getByText("Binary file, not shown")).toBeInTheDocument();
    expect(screen.getByText("Renamed without changes")).toBeInTheDocument();
    expect(screen.queryByTestId("mock-diff-view")).toBeNull();
    expect(mockedFile).not.toHaveBeenCalled();
  });

  it("shows an error with Retry when the diff endpoint fails", async () => {
    mockedDiff.mockRejectedValueOnce(Object.assign(new Error("run branch not found"), { status: 404 }));
    mockedDiff.mockResolvedValueOnce(TWO);
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getByTestId("review-error")).toHaveTextContent("Run branch not found"));
    fireEvent.click(screen.getByText("Retry"));
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
  });

  it("carries the pair in the open-in-new-tab link; the comments pill is a disabled counter without comments", async () => {
    goto("?from=fork&to=node%3Aimpl%3A1%3Aafter");
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    expect(screen.getByTestId("review-open-new-tab")).toHaveAttribute(
      "href",
      `/runs/${RUN_ID}/review?from=fork&to=node%3Aimpl%3A1%3Aafter`,
    );
    expect(screen.getByTestId("review-comments-pill")).toBeDisabled();
    expect(screen.getByTestId("review-comments-pill")).toHaveTextContent("0 comments");
    expect(screen.queryByTestId("review-send-bar")).toBeNull();
  });
});

// --- #750: review comments ---------------------------------------------------

function sentComment(overrides: Partial<ReviewComment> = {}): ReviewComment {
  return { excerpt: "",
    id: "rc-001",
    path: "src/main.tsx",
    side: "new",
    line: 3,
    from_ref: "fork",
    to_ref: "tip",
    text: "Sent remark",
    author: "user",
    sent_at: "2026-09-09T00:30:00Z",
    status: "sent",
    ...overrides,
  };
}

/**
 * Waits for the text of the unfolded files: until it is in, each arrival mounts
 * the diff views again, and an element held by the test is no longer the one on
 * screen.
 */
async function textIsIn() {
  await waitFor(() => {
    const cards = screen.getAllByTestId("review-file").filter((c) => c.dataset.collapsed === "false");
    for (const c of cards) expect(c).toHaveAttribute("data-content", "ready");
  });
}
async function openPage() {
  const view = render(<ReviewPage runId={RUN_ID} />);
  await textIsIn();
  return view;
}

async function openEditorAndSave(text: string, testId = "mock-add-new-2") {
  await textIsIn();
  fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId(testId));
  const editor = await screen.findByTestId("review-comment-editor");
  fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: text } });
  fireEvent.click(within(editor).getByTestId("review-editor-save"));
}

// CORE-84: `src` holds two folders (kept apart), `lib/x/y` is a chain of
// single-folder folders (one row), CHANGELOG.md sits at the root — listed first
// by the patch, last by the tree.
const NESTED = diff([
  file({ path: "CHANGELOG.md" }),
  file({ path: "lib/x/y/z.ts" }),
  file({ path: "src/core/a.ts" }),
  file({ path: "src/core/b.ts" }),
  file({ path: "src/ui/c.tsx" }),
]);

const dirRow = (path: string) => screen.getAllByTestId("review-dir-row").find((r) => r.dataset.path === path)!;
const fileRows = () => screen.getAllByTestId("review-file-row").map((r) => r.dataset.path);
const currentRow = () => screen.getAllByTestId("review-file-row").find((r) => r.dataset.current === "true")?.dataset.path;

describe("ReviewPage — file tree (CORE-84)", () => {
  beforeEach(() => {
    mockedDiff.mockResolvedValue(NESTED);
  });

  it("nests the files in folders, compresses single-child chains, and orders the cards like the tree", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(5));
    expect(screen.getAllByTestId("review-dir-row").map((r) => r.textContent)).toEqual(["lib/x/y", "src", "core", "ui"]);
    expect(fileRows()).toEqual(["lib/x/y/z.ts", "src/core/a.ts", "src/core/b.ts", "src/ui/c.tsx", "CHANGELOG.md"]);
    expect(screen.getAllByTestId("review-file").map((c) => c.dataset.path)).toEqual(fileRows());
    expect(dirRow("src/core")).toHaveAttribute("data-open", "true");
  });

  it("folds and unfolds a folder; the fold survives picking another file; the button folds them all", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file-row")).toHaveLength(5));
    fireEvent.click(dirRow("src/core"));
    expect(dirRow("src/core")).toHaveAttribute("data-open", "false");
    expect(dirRow("src/core")).toHaveAttribute("aria-expanded", "false");
    expect(fileRows()).toEqual(["lib/x/y/z.ts", "src/ui/c.tsx", "CHANGELOG.md"]);
    // The cards stay: folding is the list's business.
    expect(screen.getAllByTestId("review-file")).toHaveLength(5);
    fireEvent.click(screen.getAllByTestId("review-file-row").find((r) => r.dataset.path === "src/ui/c.tsx")!);
    expect(currentRow()).toBe("src/ui/c.tsx");
    expect(fileRows()).toEqual(["lib/x/y/z.ts", "src/ui/c.tsx", "CHANGELOG.md"]);
    fireEvent.click(dirRow("src/core"));
    expect(fileRows()).toHaveLength(5);

    fireEvent.click(screen.getByTestId("review-dirs-toggle"));
    expect(screen.getByTestId("review-dirs-toggle")).toHaveAttribute("data-collapsed", "true");
    expect(fileRows()).toEqual(["CHANGELOG.md"]);
    // The counter keeps counting the folded files.
    expect(screen.getByTestId("review-file-count")).toHaveTextContent("5");
    expect(screen.getAllByTestId("review-dir-row").map((r) => r.dataset.path)).toEqual(["lib/x/y", "src"]);
    fireEvent.click(screen.getByTestId("review-dirs-toggle"));
    expect(fileRows()).toHaveLength(5);
  });

  it("counts a folder's unresolved comments, drafts included, resolved left out", async () => {
    mockedRun.mockResolvedValue(
      makeRun({
        review_comments: [
          sentComment({ id: "rc-001", path: "src/core/a.ts" }),
          sentComment({ id: "rc-002", path: "src/core/b.ts", status: "resolved", resolved_by: "user", resolved_at: "2026-09-09T00:50:00Z" }),
          sentComment({ id: "rc-003", path: "src/ui/c.tsx", replies: [REPLY_NODE_PROPOSES], proposal_pending: true }),
        ],
      }),
    );
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(3));
    const count = (path: string) => within(dirRow(path)).queryByTestId("review-dir-comments")?.textContent ?? null;
    expect(count("src")).toBe("2");
    expect(count("src/core")).toBe("1");
    expect(count("src/ui")).toBe("1");
    expect(count("lib/x/y")).toBeNull();
    // A draft counts too.
    await openEditorAndSave("a draft on z");
    await waitFor(() => expect(count("lib/x/y")).toBe("1"));
  });

  it("← / → fold and unfold the folders around the current file; j / k skip a folded folder's files", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file-row")).toHaveLength(5));
    // The first file becomes the current one once the page settled: `j` moves from it.
    await waitFor(() => expect(currentRow()).toBe("lib/x/y/z.ts"));
    fireEvent.keyDown(window, { key: "j" });
    expect(currentRow()).toBe("src/core/a.ts");
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(dirRow("src/core")).toHaveAttribute("data-open", "false");
    fireEvent.keyDown(window, { key: "j" });
    expect(currentRow()).toBe("src/ui/c.tsx");
    fireEvent.keyDown(window, { key: "k" });
    expect(currentRow()).toBe("lib/x/y/z.ts");
    fireEvent.keyDown(window, { key: "j" });
    expect(currentRow()).toBe("src/ui/c.tsx");
    // Innermost open folder first, then its parent.
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(dirRow("src/ui")).toHaveAttribute("data-open", "false");
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(screen.getAllByTestId("review-dir-row").map((r) => r.dataset.path)).toEqual(["lib/x/y", "src"]);
    // Outermost folded folder first.
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(dirRow("src")).toHaveAttribute("data-open", "true");
    expect(dirRow("src/ui")).toHaveAttribute("data-open", "false");
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(currentRow()).toBe("src/ui/c.tsx");
    // A hidden list folds nothing.
    fireEvent.keyDown(window, { key: "[" });
    fireEvent.keyDown(window, { key: "ArrowLeft" });
    fireEvent.keyDown(window, { key: "[" });
    expect(dirRow("src/ui")).toHaveAttribute("data-open", "true");
  });

  it("a diff whose only folder is folded shows the folder, not « No file matches »", async () => {
    mockedDiff.mockResolvedValue(diff([file({ path: "src/a.ts" }), file({ path: "src/b.ts" })]));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file-row")).toHaveLength(2));
    fireEvent.click(screen.getByTestId("review-dirs-toggle"));
    expect(screen.queryByTestId("review-file-row")).toBeNull();
    expect(screen.getByTestId("review-file-list")).not.toHaveTextContent("No file matches");
    expect(screen.getByTestId("review-file-count")).toHaveTextContent("2");
  });

  it("the filter keeps the tree and opens the folders holding a match, then gives the folds back", async () => {
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(screen.getAllByTestId("review-file-row")).toHaveLength(5));
    fireEvent.click(dirRow("src"));
    fireEvent.change(screen.getByTestId("review-file-filter"), { target: { value: "c.tsx" } });
    expect(screen.getAllByTestId("review-dir-row").map((r) => [r.dataset.path, r.dataset.open])).toEqual([
      ["src", "true"],
      ["src/ui", "true"],
    ]);
    expect(fileRows()).toEqual(["src/ui/c.tsx"]);
    expect(screen.getByTestId("review-file-count")).toHaveTextContent("1");
    fireEvent.change(screen.getByTestId("review-file-filter"), { target: { value: "" } });
    expect(dirRow("src")).toHaveAttribute("data-open", "false");
  });
});

describe("ReviewPage — review comments (#750)", () => {
  it("opens the inline editor from +, saves a draft that renders markdown under the line and persists across a reload", async () => {
    const { unmount } = await openPage();
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-2"));
    const editor = await screen.findByTestId("review-comment-editor");
    expect(editor).toHaveTextContent("New comment");
    expect(editor).toHaveTextContent("main.tsx:R2 · destination side");
    expect(within(editor).getByTestId("review-editor-save")).toBeDisabled();
    fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: "Use `const` here" } });
    // The half-typed text survives a reload (sessionStorage).
    expect(sessionStorage.getItem(`pdo.review.wip.${RUN_ID}|src/main.tsx|new|2|fork|tip`)).toBe("Use `const` here");
    fireEvent.click(within(editor).getByTestId("review-editor-preview"));
    expect(within(editor).getByTestId("review-editor-preview-body").querySelector("code")).toHaveTextContent("const");
    fireEvent.click(within(editor).getByTestId("review-editor-write"));
    fireEvent.click(within(editor).getByTestId("review-editor-save"));

    const card = await screen.findByTestId("review-comment");
    expect(card).toHaveAttribute("data-state", "draft");
    expect(card).toHaveAttribute("data-anchor", "main.tsx:R2");
    expect(card.querySelector("code")).toHaveTextContent("const");
    expect(card).toHaveTextContent("Only in this browser until sent.");
    expect(screen.getByTestId("review-toast")).toHaveTextContent("Draft saved");
    expect(screen.queryByTestId("review-comment-editor")).toBeNull();
    expect(sessionStorage.getItem(`pdo.review.wip.${RUN_ID}|src/main.tsx|new|2|fork|tip`)).toBeNull();
    // Chrome: pill, footer bar with a chip, header + sidebar badges, Comments section.
    expect(screen.getByTestId("review-drafts-pill")).toHaveTextContent("1 draft");
    expect(screen.getByTestId("review-send-bar")).toHaveTextContent("1 draft");
    expect(screen.getByTestId("review-send-chip")).toHaveTextContent("main.tsx:R2");
    expect(screen.getAllByTestId("review-file")[0]).toHaveAttribute("data-drafts", "1");
    expect(screen.getAllByTestId("review-comment-row")).toHaveLength(1);
    expect(screen.getByTestId("review-comments-count")).toHaveTextContent("1 draft · 0 sent");

    // Reload: the draft is still there.
    unmount();
    await openPage();
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveAttribute("data-state", "draft"));
  });

  it("edits and deletes a draft; + on a drafted line re-opens that draft (one comment per line)", async () => {
    await openPage();
    await openEditorAndSave("first");
    // + again on the same line: edit, not a second comment.
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-2"));
    const editor = await screen.findByTestId("review-comment-editor");
    expect(editor).toHaveTextContent("Edit draft");
    expect(within(editor).getByTestId("review-editor-text")).toHaveValue("first");
    fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: "second" } });
    fireEvent.keyDown(within(editor).getByTestId("review-editor-text"), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveTextContent("second"));
    expect(screen.getAllByTestId("review-comment")).toHaveLength(1);
    expect(JSON.parse(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`)!)[0].text).toBe("second");
    // Esc cancels an edit without touching the text.
    fireEvent.click(screen.getByTestId("review-comment-edit"));
    fireEvent.keyDown(await screen.findByTestId("review-editor-text"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("review-comment-editor")).toBeNull());
    expect(screen.getByTestId("review-comment")).toHaveTextContent("second");
    // Delete.
    fireEvent.click(screen.getByTestId("review-comment-delete"));
    await waitFor(() => expect(screen.queryByTestId("review-comment")).toBeNull());
    expect(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`)).toBeNull();
    expect(screen.queryByTestId("review-send-bar")).toBeNull();
  });

  it("Send all posts every draft of the pair as one batch, drops them and shows the sent cards from the projected state", async () => {
    await openPage();
    await openEditorAndSave("one");
    await openEditorAndSave("two", "mock-add-old-2");
    expect(screen.getAllByTestId("review-comment")).toHaveLength(2);
    expect(screen.getByTestId("review-send-bar")).toHaveTextContent("2 drafts");
    expect(screen.getByTestId("review-send-bar-note")).toHaveTextContent("starts the manager first");

    const sent = [sentComment({ id: "rc-001", side: "new", line: 2, text: "one" }), sentComment({ id: "rc-002", side: "old", line: 2, text: "two" })];
    mockedSend.mockResolvedValue({ sent, batch_id: "b1", manager_started: true });
    mockedRun.mockResolvedValue(makeRun({ has_manager: true, review_comments: sent }));
    fireEvent.click(screen.getByTestId("review-send-all"));

    await waitFor(() => expect(mockedSend).toHaveBeenCalledTimes(1));
    expect(mockedSend).toHaveBeenCalledWith(RUN_ID, [
      { path: "src/main.tsx", side: "new", line: 2, from: "fork", to: "tip", text: "one" },
      { path: "src/main.tsx", side: "old", line: 2, from: "fork", to: "tip", text: "two" },
    ]);
    await waitFor(() => expect(screen.getAllByTestId("review-comment").every((c) => c.dataset.state === "sent")).toBe(true));
    expect(screen.getAllByTestId("review-comment")).toHaveLength(2);
    expect(screen.getByTestId("review-toast")).toHaveTextContent("2 comments sent as one message — manager started");
    expect(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`)).toBeNull();
    expect(screen.queryByTestId("review-send-bar")).toBeNull();
    // #751: the header counts by state — two open, nothing proposed / resolved.
    expect(screen.getByTestId("review-comments-pill")).toHaveTextContent("2");
    expect(screen.queryByTestId("review-proposed-pill")).toBeNull();
    expect(screen.queryByTestId("review-resolved-pill")).toBeNull();
    // Sent card: id, pair, lock, no edit/delete.
    const first = screen.getAllByTestId("review-comment").find((c) => c.dataset.commentId === "rc-001")!;
    expect(within(first).getByTestId("review-comment-id")).toHaveTextContent("rc-001");
    expect(first).toHaveTextContent("Fork point → Run tip");
    expect(first).toHaveTextContent("Awaiting manager reply");
    expect(within(first).getByTestId("review-comment-lock")).toBeInTheDocument();
    expect(within(first).queryByTestId("review-comment-edit")).toBeNull();
    expect(within(first).queryByTestId("review-comment-delete")).toBeNull();
    // + on a sent line: nothing opens, a toast explains.
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-2"));
    await waitFor(() => expect(screen.getByTestId("review-toast")).toHaveTextContent("already has a sent comment"));
    expect(screen.queryByTestId("review-comment-editor")).toBeNull();
  });

  // CORE-239: never « Awaiting manager reply » for ever.
  it("says a held comment waits on the manager's trust prompt, and how to unblock it", async () => {
    const held = sentComment({
      id: "rc-001",
      line: 2,
      delivery: { state: "blocked", reason: "The manager's agent asks whether to trust this folder.", at: "2026-09-09T00:31:00Z" },
    });
    mockedRun.mockResolvedValue(makeRun({ has_manager: true, review_comments: [held] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    const notice = within(card).getByTestId("review-comment-delivery");
    expect(notice).toHaveAttribute("data-kind", "blocked");
    expect(notice).toHaveTextContent("asks whether to trust this folder");
    expect(within(notice).getByTestId("review-comment-open-run")).toHaveAttribute("href", `/#/runs/${RUN_ID}`);
    expect(within(notice).queryByTestId("review-comment-resend")).toBeNull();
    expect(within(card).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "blocked");
    expect(card).not.toHaveTextContent("Awaiting manager reply");
  });

  it("says the manager exited before answering, and Send again hands every unanswered comment over as written", async () => {
    const lost = [
      sentComment({ id: "rc-001", line: 2, delivery: { state: "exited", at: "2026-09-09T00:31:00Z" } }),
      sentComment({ id: "rc-002", side: "old", line: 2 }),
      sentComment({ id: "rc-003", path: "web/adr/0068.md", line: 2, replies: [{ author: "manager", text: "done", at: "2026-09-09T00:32:00Z" }] }),
    ];
    // No manager runs: rc-002 too was left unanswered (a daemon restart no longer follows it).
    mockedRun.mockResolvedValue(makeRun({ has_manager: false, review_comments: lost }));
    await openPage();
    await waitFor(() => expect(screen.getAllByTestId("review-comment-delivery")).toHaveLength(2));
    const first = screen.getAllByTestId("review-comment").find((c) => c.dataset.commentId === "rc-001")!;
    expect(within(first).getByTestId("review-comment-delivery-reason")).toHaveTextContent("The manager exited before answering.");
    const answered = screen.getAllByTestId("review-comment").find((c) => c.dataset.commentId === "rc-003")!;
    expect(within(answered).queryByTestId("review-comment-delivery")).toBeNull();

    mockedResend.mockResolvedValue({ resent: ["rc-001", "rc-002"], manager_started: true });
    mockedRun.mockResolvedValue(
      makeRun({ has_manager: true, review_comments: lost.map((c) => ({ ...c, delivery: undefined })) }),
    );
    fireEvent.click(within(first).getByTestId("review-comment-resend"));
    await waitFor(() => expect(mockedResend).toHaveBeenCalledWith(RUN_ID, ["rc-001", "rc-002"]));
    await waitFor(() => expect(screen.queryByTestId("review-comment-delivery")).toBeNull());
    expect(screen.getByTestId("review-toast")).toHaveTextContent("2 comments sent again — manager started");
    expect(first).toHaveTextContent("Awaiting manager reply");
  });

  it("keeps the drafts when the send fails and says so", async () => {
    await openPage();
    await openEditorAndSave("one");
    mockedSend.mockRejectedValue(new Error("the manager tmux session did not come up"));
    fireEvent.click(screen.getByTestId("review-comment-send"));
    await waitFor(() => expect(screen.getByTestId("review-toast")).toHaveAttribute("data-error", "true"));
    expect(screen.getByTestId("review-toast")).toHaveTextContent("did not come up");
    expect(screen.getByTestId("review-comment")).toHaveAttribute("data-state", "draft");
    expect(JSON.parse(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`)!)).toHaveLength(1);
  });

  it("Send now from the editor saves and sends that one comment", async () => {
    await openPage();
    const sent = [sentComment({ id: "rc-001", line: 2, text: "quick" })];
    mockedSend.mockResolvedValue({ sent, batch_id: "b1", manager_started: false });
    mockedRun.mockResolvedValue(makeRun({ has_manager: true, review_comments: sent }));
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-2"));
    const editor = await screen.findByTestId("review-comment-editor");
    fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: "quick" } });
    fireEvent.click(within(editor).getByTestId("review-editor-send"));
    await waitFor(() => expect(mockedSend).toHaveBeenCalledWith(RUN_ID, [expect.objectContaining({ text: "quick", line: 2 })]));
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveAttribute("data-state", "sent"));
    expect(screen.getByTestId("review-toast")).toHaveTextContent("1 comment sent as one message.");
  });

  it("shows sent comments from the projected state on load and greys those of another pair in the sidebar", async () => {
    mockedRun.mockResolvedValue(
      makeRun({
        review_comments: [sentComment(), sentComment({ id: "rc-002", from_ref: "node:impl:1:before", to_ref: "node:impl:1:after", line: 1 })],
      }),
    );
    await openPage();
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(1));
    expect(screen.getAllByTestId("review-file")[0]).toHaveAttribute("data-sent", "1");
    const rows = screen.getAllByTestId("review-comment-row");
    expect(rows).toHaveLength(2);
    expect(rows[1]).toHaveAttribute("data-other-pair", "true");
    expect(rows[1]).toHaveTextContent("at implement · iter 1 · before → implement · iter 1 · after");
    expect(screen.getByTestId("review-comments-pill")).toHaveTextContent("1");
  });

  it("disables every send gesture with the reason when the Run branch is gone", async () => {
    mockedRefs.mockResolvedValue({ ...REFS, refs: REFS.refs.map((r) => (r.id === "tip" ? { ...r, sha: null } : r)) });
    await openPage();
    await waitFor(() => expect(screen.getByTestId("review-branch-gone")).toHaveTextContent(`pdo/run-${RUN_ID} no longer exists`));
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-2"));
    const editor = await screen.findByTestId("review-comment-editor");
    fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: "late" } });
    expect(within(editor).getByTestId("review-editor-send")).toBeDisabled();
    expect(within(editor).getByTestId("review-editor-send")).toHaveAttribute("title", expect.stringContaining("no longer exists"));
    fireEvent.click(within(editor).getByTestId("review-editor-save"));
    await screen.findByTestId("review-comment");
    expect(screen.getByTestId("review-comment-send")).toBeDisabled();
    expect(screen.getByTestId("review-send-all")).toBeDisabled();
    expect(screen.getByTestId("review-send-bar-note")).toHaveTextContent("no longer exists");
    expect(mockedSend).not.toHaveBeenCalled();
  });
});

// --- CORE-703: what is on screen is what is sent ------------------------------

describe("ReviewPage — a sending takes the text on screen and keeps what changes meanwhile (CORE-703)", () => {
  type Answer = Awaited<ReturnType<typeof sendReviewComments>>;
  const DRAFTS_KEY = `pdo.review.drafts.${RUN_ID}`;
  const stored = (): string[] => JSON.parse(localStorage.getItem(DRAFTS_KEY) ?? "[]").map((d: { text: string }) => d.text);
  const posted = () => mockedSend.mock.calls.map(([, inputs]) => inputs.map((i) => i.text));
  const at = (testId: string, anchor: string) => screen.queryAllByTestId(testId).find((el) => el.dataset.anchor === anchor);
  const card = (anchor: string) => at("review-comment", anchor)!;
  const editorAt = (anchor: string) => at("review-comment-editor", anchor)!;
  const plus = (file: number, testId = "mock-add-new-2") =>
    fireEvent.click(within(screen.getAllByTestId("review-file")[file]).getByTestId(testId));

  /** Every sending waits for the test to answer it, in the order they left. */
  function holdSends() {
    const answers: { ok: () => Promise<void>; fail: () => Promise<void> }[] = [];
    mockedSend.mockImplementation(
      () =>
        new Promise<Answer>((resolve, reject) => {
          answers.push({
            ok: () => act(async () => resolve({ sent: [], batch_id: "b", manager_started: false })),
            fail: () => act(async () => reject(new Error("no manager"))),
          });
        }),
    );
    return answers;
  }
  async function open() {
    return openPage();
  }
  /** Types in the editor open at `anchor`. */
  async function type(anchor: string, text: string) {
    await waitFor(() => expect(editorAt(anchor)).toBeDefined());
    fireEvent.change(within(editorAt(anchor)).getByTestId("review-editor-text"), { target: { value: text } });
  }
  const press = (anchor: string, button: "save" | "send") =>
    fireEvent.click(within(editorAt(anchor)).getByTestId(`review-editor-${button}`));
  async function save(anchor: string, text: string) {
    await type(anchor, text);
    press(anchor, "save");
    await waitFor(() => expect(card(anchor)).toBeDefined());
  }
  const edit = (anchor: string) => fireEvent.click(within(card(anchor)).getByTestId("review-comment-edit"));
  const sendCard = (anchor: string) => fireEvent.click(within(card(anchor)).getByTestId("review-comment-send"));
  const MAIN_NEW = "main.tsx:R2";
  const MAIN_OLD = "main.tsx:L2";
  const ADR_NEW = "0068.md:R2";

  it("Send now on a draft being edited sends the text on screen", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "OLD");
    const answers = holdSends();
    edit(MAIN_NEW);
    await type(MAIN_NEW, "NEW");
    press(MAIN_NEW, "send");
    expect(posted()).toEqual([["NEW"]]);
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "sending");
    expect(card(MAIN_NEW)).toHaveTextContent("NEW");
    await answers[0].ok();
    expect(localStorage.getItem(DRAFTS_KEY)).toBeNull();
  });

  it("Send now does the same on a draft whose line changed", async () => {
    const ts = "2026-12-01T00:00:00Z";
    localStorage.setItem(
      DRAFTS_KEY,
      JSON.stringify([{ key: "d-60", path: "src/main.tsx", side: "new", line: 60, from: "fork", to: "tip", text: "OLD", created_at: ts, updated_at: ts }]),
    );
    await open();
    const group = await screen.findByTestId("review-orphan-drafts");
    const answers = holdSends();
    fireEvent.click(within(group).getByTestId("review-comment-edit"));
    await type("main.tsx:R60", "NEW");
    press("main.tsx:R60", "send");
    expect(posted()).toEqual([["NEW"]]);
    await answers[0].ok();
    expect(localStorage.getItem(DRAFTS_KEY)).toBeNull();
  });

  it("Send all sends the text on screen of the draft being edited, and shows it on its way", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "first OLD");
    plus(0, "mock-add-old-2");
    await save(MAIN_OLD, "second");
    const answers = holdSends();
    edit(MAIN_NEW);
    await type(MAIN_NEW, "first NEW");
    fireEvent.click(screen.getByTestId("review-send-all"));
    expect(posted()).toEqual([["first NEW", "second"]]);
    expect(editorAt(MAIN_NEW)).toBeUndefined();
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "sending");
    expect(card(MAIN_NEW)).toHaveTextContent("first NEW");
    await answers[0].ok();
    expect(stored()).toEqual([]);
  });

  it("Send all leaves out a draft whose editor was emptied: it stays open, its saved text untouched", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "kept");
    plus(0, "mock-add-old-2");
    await save(MAIN_OLD, "second");
    const answers = holdSends();
    edit(MAIN_NEW);
    await type(MAIN_NEW, "  ");
    fireEvent.click(screen.getByTestId("review-send-all"));
    expect(posted()).toEqual([["second"]]);
    await answers[0].ok();
    expect(within(editorAt(MAIN_NEW)).getByTestId("review-editor-text")).toHaveValue("  ");
    expect(stored()).toEqual(["kept"]);
    // The only draft left: nothing to send.
    fireEvent.click(screen.getByTestId("review-send-all"));
    expect(mockedSend).toHaveBeenCalledTimes(1);
    expect(editorAt(MAIN_NEW)).toBeDefined();
  });

  it("keeps the drafts saved, changed and deleted while a sending is under way", async () => {
    const { unmount } = await open();
    plus(0);
    await save(MAIN_NEW, "sent one");
    plus(0, "mock-add-old-2");
    await save(MAIN_OLD, "other OLD");
    plus(1, "mock-add-old-2");
    await save("0068.md:L2", "to delete");
    const answers = holdSends();
    sendCard(MAIN_NEW);
    plus(1);
    await save(ADR_NEW, "saved meanwhile");
    edit(MAIN_OLD);
    await save(MAIN_OLD, "other CHANGED");
    fireEvent.click(within(card("0068.md:L2")).getByTestId("review-comment-delete"));
    await answers[0].ok();

    const holds = () => {
      expect(stored()).toEqual(["other CHANGED", "saved meanwhile"]);
      expect(screen.getAllByTestId("review-comment")).toHaveLength(2);
      expect(card(MAIN_OLD)).toHaveTextContent("other CHANGED");
      expect(card(ADR_NEW)).toHaveTextContent("saved meanwhile");
    };
    holds();
    unmount();
    await open();
    await waitFor(holds);
  });

  it("a draft changed while it is being sent stays, with its new text", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "being sent");
    const answers = holdSends();
    sendCard(MAIN_NEW);
    plus(0);
    await save(MAIN_NEW, "CHANGED while sending");
    await answers[0].ok();
    expect(posted()).toEqual([["being sent"]]);
    expect(stored()).toEqual(["CHANGED while sending"]);
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "draft");
  });

  it("a text still in the editor of a draft being sent is kept when the answer comes", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "being sent");
    const answers = holdSends();
    sendCard(MAIN_NEW);
    plus(0);
    await type(MAIN_NEW, "not saved yet");
    // The sent card takes the line, and with it the place of the editor.
    mockedRun.mockResolvedValue(makeRun({ review_comments: [sentComment({ line: 2, text: "being sent" })] }));
    await answers[0].ok();
    await waitFor(() => expect(card(MAIN_NEW)).toHaveAttribute("data-state", "sent"));
    expect(stored()).toEqual(["not saved yet"]);
  });

  it("two overlapping sendings: each card waits for its own answer, no sent draft comes back", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "one");
    plus(0, "mock-add-old-2");
    await save(MAIN_OLD, "two");
    const answers = holdSends();
    sendCard(MAIN_NEW);
    sendCard(MAIN_OLD);
    expect(posted()).toEqual([["one"], ["two"]]);
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "sending");
    expect(card(MAIN_OLD)).toHaveAttribute("data-state", "sending");
    await answers[0].ok();
    expect(card(MAIN_NEW)).toBeUndefined();
    expect(card(MAIN_OLD)).toHaveAttribute("data-state", "sending");
    await answers[1].ok();
    expect(screen.queryByTestId("review-comment")).toBeNull();
    expect(stored()).toEqual([]);
  });

  it("a draft being sent is not sent twice with the same text; changed, it waits for its own answer", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "one");
    const answers = holdSends();
    sendCard(MAIN_NEW);
    plus(0);
    await waitFor(() => expect(editorAt(MAIN_NEW)).toBeDefined());
    press(MAIN_NEW, "send");
    expect(posted()).toEqual([["one"]]);
    plus(0);
    await type(MAIN_NEW, "two");
    press(MAIN_NEW, "send");
    expect(posted()).toEqual([["one"], ["two"]]);
    await answers[0].ok();
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "sending");
    expect(stored()).toEqual(["two"]);
    await answers[1].ok();
    expect(stored()).toEqual([]);
  });

  it.each(["Send now", "Send all"])("a failed %s keeps the draft with the text on screen, also after a reload", async (gesture) => {
    const { unmount } = await open();
    plus(0);
    await save(MAIN_NEW, "OLD");
    const answers = holdSends();
    edit(MAIN_NEW);
    await type(MAIN_NEW, "NEW");
    if (gesture === "Send now") press(MAIN_NEW, "send");
    else fireEvent.click(screen.getByTestId("review-send-all"));
    await answers[0].fail();
    expect(card(MAIN_NEW)).toHaveAttribute("data-state", "draft");
    expect(card(MAIN_NEW)).toHaveTextContent("NEW");
    unmount();
    await open();
    await waitFor(() => expect(card(MAIN_NEW)).toHaveTextContent("NEW"));
  });

  it("a text taken by Send all leaves nothing half-typed behind on its line", async () => {
    await open();
    plus(0);
    await save(MAIN_NEW, "OLD");
    const answers = holdSends();
    edit(MAIN_NEW);
    await type(MAIN_NEW, "NEW");
    fireEvent.click(screen.getByTestId("review-send-all"));
    await answers[0].fail();
    fireEvent.click(within(card(MAIN_NEW)).getByTestId("review-comment-delete"));
    plus(0);
    await waitFor(() => expect(editorAt(MAIN_NEW)).toHaveTextContent("New comment"));
    expect(within(editorAt(MAIN_NEW)).getByTestId("review-editor-text")).toHaveValue("");
  });
});

// --- #751: the conversation ---------------------------------------------------

const REPLY_MANAGER = { author: "manager", text: "Done: renamed it (commit `7f2b0d1`).", at: "2026-09-09T00:40:00Z" };
const REPLY_NODE_PROPOSES = { author: "xuTJYLUa", text: "Handled, test added.", at: "2026-09-09T00:41:00Z", proposes_resolution: true };

function pushEvent(kind: string) {
  for (const fn of [...socketSubscribers]) fn({ type: "event", event: { run_id: RUN_ID, kind, ts: "2026-09-09T00:45:00Z" } });
}

describe("ReviewPage — review conversation (#751)", () => {
  it("shows a reply inline with its author, an unread dot and the bell; opening marks everything seen for the Diff badge", async () => {
    const c = sentComment({ replies: [REPLY_MANAGER] });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [c] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    expect(card).toHaveAttribute("data-review-state", "open");
    expect(card).toHaveAttribute("data-unread", "1");
    const reply = within(card).getByTestId("review-reply");
    expect(reply).toHaveAttribute("data-author", "manager");
    expect(reply).toHaveAttribute("data-unread", "true");
    expect(within(reply).getByTestId("review-reply-body").querySelector("code")).toHaveTextContent("7f2b0d1");
    expect(within(card).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "replied");
    // A plain reply: the human can still resolve; no Reopen.
    expect(within(card).getByTestId("review-comment-resolve")).toBeInTheDocument();
    expect(within(card).queryByTestId("review-comment-reopen")).toBeNull();
    // Opening the Review wrote "seen" for this browser — the Diff tab badge reads 0 now.
    await waitFor(() => expect(JSON.parse(localStorage.getItem(`pdo.review.seen.${RUN_ID}`)!)).toEqual({ "rc-001": 1 }));
    // The bell counts the unread card; clicking it marks the card seen.
    expect(screen.getByTestId("review-unread-pill")).toHaveTextContent("1");
    fireEvent.click(screen.getByTestId("review-unread-pill"));
    await waitFor(() => expect(screen.queryByTestId("review-unread-pill")).toBeNull());
    expect(screen.getByTestId("review-comment")).not.toHaveAttribute("data-unread");
    expect(within(screen.getByTestId("review-comment")).queryByTestId("review-reply-unread")).toBeNull();
  });

  it("a reply landing over the WebSocket appears live, flashes the card and re-arms the bell", async () => {
    mockedRun.mockResolvedValue(makeRun({ review_comments: [sentComment()] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    expect(within(card).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "awaiting");
    expect(screen.queryByTestId("review-unread-pill")).toBeNull();
    mockedRun.mockResolvedValue(makeRun({ review_comments: [sentComment({ replies: [REPLY_MANAGER] })] }));
    pushEvent("review_comment_replied");
    await waitFor(() => expect(screen.getByTestId("review-reply")).toBeInTheDocument());
    expect(screen.getByTestId("review-comment").className).toContain("pdo-review-flash");
    expect(screen.getByTestId("review-reply")).toHaveAttribute("data-unread", "true");
    expect(screen.getByTestId("review-unread-pill")).toHaveTextContent("1");
    // Hovering the card is enough to mark it seen.
    fireEvent.mouseEnter(screen.getByTestId("review-comment"));
    await waitFor(() => expect(screen.queryByTestId("review-unread-pill")).toBeNull());
  });

  it("a proposal shows Resolve / Reopen; Resolve collapses the card to one line with Reopen; the header click expands it", async () => {
    const proposed = sentComment({ replies: [REPLY_NODE_PROPOSES], proposal_pending: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [proposed] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    expect(card).toHaveAttribute("data-review-state", "proposed");
    expect(within(card).getByTestId("review-state-proposed")).toBeInTheDocument();
    expect(within(card).getByTestId("review-reply")).toHaveAttribute("data-author", "xuTJYLUa");
    expect(within(card).getByTestId("review-reply")).toHaveTextContent("xuTJYLUa");
    expect(within(card).getByTestId("review-reply-proposes")).toBeInTheDocument();
    expect(within(card).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "proposed");
    expect(within(card).getByTestId("review-comment-reopen")).toHaveAttribute("title", expect.stringContaining("Decline the proposal"));
    // Header + sidebar: 1 proposed, "needs you".
    expect(screen.getByTestId("review-proposed-pill")).toHaveTextContent("1");
    expect(screen.queryByTestId("review-comments-pill")).toBeNull();
    expect(screen.getByTestId("review-needs-you")).toHaveTextContent("1");
    expect(screen.getAllByTestId("review-file")[0]).toHaveAttribute("data-proposed", "1");

    const resolved = sentComment({ ...proposed, status: "resolved", proposal_pending: false, resolved_by: "user", resolved_at: "2026-09-09T00:50:00Z" });
    mockedResolve.mockResolvedValue({ comment: resolved, changed: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [resolved] }));
    fireEvent.click(within(card).getByTestId("review-comment-resolve"));
    await waitFor(() => expect(mockedResolve).toHaveBeenCalledWith(RUN_ID, "rc-001"));
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveAttribute("data-review-state", "resolved"));
    const done = screen.getByTestId("review-comment");
    expect(done).toHaveAttribute("data-collapsed", "true");
    expect(within(done).getByTestId("review-comment-summary")).toHaveTextContent("“Sent remark”");
    expect(within(done).getByTestId("review-comment-summary")).toHaveTextContent("1");
    expect(within(done).getByTestId("review-comment-resolved-by")).toHaveAttribute("title", "Resolved by you");
    expect(within(done).queryByTestId("review-comment-body")).toBeNull();
    expect(screen.getByTestId("review-toast")).toHaveTextContent("rc-001 resolved");
    expect(screen.getByTestId("review-resolved-pill")).toHaveTextContent("1");
    expect(screen.queryByTestId("review-proposed-pill")).toBeNull();
    // Expand: body, thread and the Reopen footer come back.
    fireEvent.click(within(done).getByTestId("review-comment-header"));
    expect(done).not.toHaveAttribute("data-collapsed");
    expect(within(done).getByTestId("review-comment-body")).toBeInTheDocument();
    expect(within(done).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "resolved");
    expect(within(done).getByTestId("review-comment-reopen")).toBeInTheDocument();
    expect(within(done).queryByTestId("review-comment-resolve")).toBeNull();

    // Reopen → back to sent, footer "Reopened by you".
    const reopened = sentComment({ ...proposed, proposal_pending: false, reopened_by: "user", reopened_at: "2026-09-09T00:55:00Z" });
    mockedReopen.mockResolvedValue({ comment: reopened, changed: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [reopened] }));
    fireEvent.click(within(done).getByTestId("review-comment-reopen"));
    await waitFor(() => expect(mockedReopen).toHaveBeenCalledWith(RUN_ID, "rc-001"));
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveAttribute("data-review-state", "open"));
    expect(within(screen.getByTestId("review-comment")).getByTestId("review-comment-status")).toHaveAttribute("data-kind", "reopened");
    expect(screen.getByTestId("review-toast")).toHaveTextContent("reopened");
  });

  it("Reopen on a proposal declines it: the comment stays open for the agent", async () => {
    const proposed = sentComment({ replies: [REPLY_NODE_PROPOSES], proposal_pending: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [proposed] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    const declined = sentComment({ ...proposed, proposal_pending: false, proposal_declined: true, reopened_by: "user", reopened_at: "2026-09-09T00:55:00Z" });
    mockedReopen.mockResolvedValue({ comment: declined, changed: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [declined] }));
    fireEvent.click(within(card).getByTestId("review-comment-reopen"));
    await waitFor(() => expect(screen.getByTestId("review-comment")).toHaveAttribute("data-review-state", "open"));
    const status = within(screen.getByTestId("review-comment")).getByTestId("review-comment-status");
    expect(status).toHaveAttribute("data-kind", "declined");
    expect(status.querySelector("[title]")).toHaveAttribute("title", expect.stringContaining("Proposal declined by you"));
    expect(screen.getByTestId("review-toast")).toHaveTextContent("proposal declined");
    expect(screen.getByTestId("review-comments-pill")).toHaveTextContent("1");
  });

  it("agent-resolved comments read « Resolved by <node> », the eye toggle hides resolved cards, and the sidebar sorts proposed → open → resolved", async () => {
    const byAgent = sentComment({
      id: "rc-001",
      line: 1,
      status: "resolved",
      resolved_by: "xuTJYLUa",
      resolved_at: "2026-09-09T00:50:00Z",
      replies: [REPLY_NODE_PROPOSES],
    });
    const open = sentComment({ id: "rc-002", line: 2, text: "open one" });
    const proposed = sentComment({ id: "rc-003", line: 3, side: "old", text: "proposed one", replies: [REPLY_NODE_PROPOSES], proposal_pending: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [byAgent, open, proposed] }));
    await openPage();
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(3));
    const agentCard = screen.getAllByTestId("review-comment").find((c) => c.dataset.commentId === "rc-001")!;
    expect(agentCard).toHaveAttribute("data-collapsed", "true");
    expect(within(agentCard).getByTestId("review-comment-resolved-by")).toHaveAttribute("title", "Resolved by xuTJYLUa");
    // Not counted as unread-needing-action: the bell counts the proposed one only.
    expect(screen.getByTestId("review-unread-pill")).toHaveTextContent("1");
    // Sidebar order and dimming.
    const rows = screen.getAllByTestId("review-comment-row");
    expect(rows.map((r) => r.dataset.reviewState)).toEqual(["proposed", "open", "resolved"]);
    expect(rows[2]).toHaveAttribute("data-dim", "true");
    expect(screen.getByTestId("review-comments-count")).toHaveTextContent("0 drafts · 3 sent");
    // Eye toggle: the resolved card leaves the diff, the pill stays.
    fireEvent.click(screen.getByTestId("review-toggle-resolved"));
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(2));
    expect(screen.getByTestId("review-resolved-pill")).toHaveTextContent("1");
    expect(localStorage.getItem("pdo.review.showResolved")).toBe("false");
    fireEvent.click(screen.getByTestId("review-toggle-resolved"));
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(3));
  });

  it("reports a failed decision and keeps the card as it was", async () => {
    const proposed = sentComment({ replies: [REPLY_NODE_PROPOSES], proposal_pending: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [proposed] }));
    await openPage();
    const card = await screen.findByTestId("review-comment");
    mockedResolve.mockRejectedValue(new Error("daemon unreachable"));
    fireEvent.click(within(card).getByTestId("review-comment-resolve"));
    await waitFor(() => expect(screen.getByTestId("review-toast")).toHaveAttribute("data-error", "true"));
    expect(screen.getByTestId("review-toast")).toHaveTextContent("Resolve failed — daemon unreachable");
    expect(screen.getByTestId("review-comment")).toHaveAttribute("data-review-state", "proposed");
  });
});

// #752 (ADR-0067 §5): reported / outdated comments — the daemon maps on read,
// the page places, groups and toggles.
describe("ReviewPage — reported / outdated comments (#752)", () => {
  it("places a reported comment at its mapped line with a `from` chip only when the number differs", async () => {
    const same = sentComment({ id: "rc-001", line: 1 });
    const moved = sentComment({ id: "rc-002", line: 2, text: "moved one" });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [same, moved] }));
    mockedList.mockResolvedValue({
      comments: [
        { ...same, outdated: false, mapped_line: 1 },
        { ...moved, outdated: false, mapped_line: 3, moved: true },
      ],
    });
    await openPage();
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(2));
    await waitFor(() => expect(mockedList).toHaveBeenCalledWith(RUN_ID, { from: "fork", to: "tip" }));
    const slots = await screen.findAllByTestId("mock-extend");
    await waitFor(() => expect(screen.getAllByTestId("mock-extend").map((s) => s.getAttribute("data-line"))).toEqual(["1", "3"]));
    void slots;
    const cards = screen.getAllByTestId("review-comment");
    expect(within(cards[0]).queryByTestId("review-comment-moved-from")).toBeNull();
    expect(cards[1]).toHaveAttribute("data-moved-from", "2");
    expect(within(cards[1]).getByTestId("review-comment-moved-from")).toHaveTextContent("from R2");
    expect(cards[1]).toHaveAttribute("data-anchor", "main.tsx:R3");
    // The header notes the re-map for a moment.
    expect(screen.getByTestId("review-remap-note")).toHaveTextContent("1 comment moved");
    expect(screen.queryByTestId("review-toggle-outdated")).toBeNull();
  });

  it("groups an outdated comment at the top of its file, collapsed, with its original hunk; it stays resolvable and hideable", async () => {
    const stale = sentComment({
      id: "rc-001",
      line: 2,
      to_sha: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      excerpt: "  1 | a\n> 2 | b\n  3 | c",
      replies: [REPLY_MANAGER],
    });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [stale] }));
    mockedList.mockResolvedValue({ comments: [{ ...stale, outdated: true }] });
    mockedResolve.mockResolvedValue({ comment: { ...stale, status: "resolved", resolved_by: "user", resolved_at: "2026-09-09T02:00:00Z" }, changed: true });
    await openPage();
    // The group waits on the whole load chain (run, diff, re-mapped comments):
    // under a loaded `make test` it takes longer than findBy's default 1 s.
    const group = await screen.findByTestId("review-outdated-group", {}, { timeout: 5000 });
    expect(group).toHaveTextContent("1 outdated comment");
    expect(screen.queryAllByTestId("mock-extend")).toHaveLength(0);
    const card = within(group).getByTestId("review-comment");
    expect(card).toHaveAttribute("data-outdated", "true");
    expect(card).toHaveAttribute("data-collapsed", "true");
    expect(within(card).getByTestId("review-comment-written-on")).toHaveTextContent("R2 on Run tip · bbbbbbb");
    expect(within(card).getByTestId("review-comment-summary")).toHaveTextContent("Sent remark");
    expect(await screen.findByTestId("review-remap-note")).toHaveTextContent("1 outdated");
    // The file header and the sidebar row carry the history glyph; counts stay by state.
    expect(screen.getByTestId("review-file-outdated")).toHaveTextContent("1");
    expect(screen.getByTestId("review-file-row-outdated")).toBeInTheDocument();
    expect(screen.getByTestId("review-comments-pill")).toHaveTextContent("1");
    // Expand: original hunk first, marked line, then body, reply, footer with Resolve.
    fireEvent.click(within(card).getByTestId("review-comment-header"));
    const hunk = within(card).getByTestId("review-comment-original-hunk");
    expect(hunk).toHaveTextContent("Original hunk");
    const lines = within(hunk).getAllByTestId("review-original-line");
    expect(lines.map((l) => l.textContent)).toEqual(["1a", "2b", "3c"]);
    expect(lines[1]).toHaveAttribute("data-marked", "true");
    expect(within(card).getByTestId("review-reply")).toBeInTheDocument();
    fireEvent.click(within(card).getByTestId("review-comment-resolve"));
    await waitFor(() => expect(mockedResolve).toHaveBeenCalledWith(RUN_ID, "rc-001"));
    // Show outdated toggle hides the card, keeps the group's count.
    const toggle = screen.getByTestId("review-toggle-outdated");
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(toggle);
    expect(screen.getByTestId("review-outdated-group")).toHaveAttribute("data-hidden", "true");
    expect(within(screen.getByTestId("review-outdated-group")).queryByTestId("review-comment")).toBeNull();
    expect(screen.getByTestId("review-file-outdated")).toHaveTextContent("1");
    expect(localStorage.getItem("pdo.review.showOutdated")).toBe("false");
  });

  it("re-maps when the destination changes, and a comment whose file is not in the diff is listed under other pairs", async () => {
    const c = sentComment({ id: "rc-001", line: 1, path: "elsewhere.ts", from_ref: "node:impl:1:before", to_ref: "node:impl:1:after" });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [c] }));
    mockedList.mockResolvedValue({ comments: [{ ...c, outdated: false, mapped_line: 1 }] });
    await openPage();
    await waitFor(() => expect(mockedList).toHaveBeenCalledWith(RUN_ID, { from: "fork", to: "tip" }));
    expect(screen.queryByTestId("review-comment")).toBeNull();
    const row = await screen.findByTestId("review-comment-row");
    expect(row).toHaveAttribute("data-other-pair", "true");
    expect(row).toHaveTextContent("implement · iter 1 · before → implement · iter 1 · after");
    // The anchor splits like a folded thread: the file name truncates, the line stays.
    const anchor = within(row).getByTestId("review-comment-row-anchor");
    expect(anchor).toHaveAttribute("title", "elsewhere.ts:R1");
    expect(Array.from(anchor.children).map((c) => c.textContent)).toEqual(["elsewhere.ts", ":R1"]);
    // Switching the destination asks the daemon again for that pair.
    fireEvent.click(row);
    await waitFor(() => expect(mockedList).toHaveBeenCalledWith(RUN_ID, { from: "node:impl:1:before", to: "node:impl:1:after" }));
  });
});

// CORE-695: the daemon maps onto the refs as they are now, the page onto the diff it shows.
describe("ReviewPage — a comment keeps its line until the reviewer reloads (CORE-695)", () => {
  const first = sentComment({ id: "rc-001", line: 3, text: "first" });
  const second = sentComment({ id: "rc-002", line: 2, text: "second" });
  const lines = () => screen.getAllByTestId("mock-extend").map((s) => s.getAttribute("data-line"));

  /** `first` is on screen; the worktree changes; `second` is sent, and the answer speaks of the new state. */
  async function sendAfterTheWorktreeChanged(mapping: { outdated: boolean; mapped_line?: number; moved?: boolean }) {
    mockedRun.mockResolvedValue(makeRun({ review_comments: [first] }));
    mockedList.mockResolvedValue({ from_sha: "a", to_sha: "b", comments: [{ ...first, outdated: false, mapped_line: 3 }] });
    await openPage();
    await waitFor(() => expect(lines()).toEqual(["3"]));
    expect(screen.queryByTestId("review-tip-moved")).toBeNull();

    mockedList.mockResolvedValue({
      from_sha: "a",
      to_sha: "c",
      comments: [
        { ...first, ...mapping },
        { ...second, outdated: false, mapped_line: 2 },
      ],
    });
    mockedSend.mockResolvedValue({ sent: [second], batch_id: "b1", manager_started: false });
    await openEditorAndSave("second");
    mockedRun.mockResolvedValue(makeRun({ review_comments: [first, second] }));
    fireEvent.click(screen.getByTestId("review-send-all"));
    await screen.findByTestId("review-tip-moved");
    await waitFor(() => expect(lines()).toEqual(["2", "3"]));
  }

  it("a line deleted since: its comment stays under it, Reload is offered, then says it is outdated", async () => {
    await sendAfterTheWorktreeChanged({ outdated: true });
    expect(screen.queryByTestId("review-outdated-group")).toBeNull();
    expect(screen.queryByTestId("review-remap-note")).toBeNull();
    expect(screen.queryByTestId("review-toggle-outdated")).toBeNull();
    const banner = screen.getByTestId("review-tip-moved");
    expect(banner).toHaveTextContent("The Run tip moved since this diff was loaded");

    mockedDiff.mockResolvedValue({ ...TWO, to_sha: "c" });
    fireEvent.click(within(banner).getByRole("button", { name: "Reload" }));
    expect(await screen.findByTestId("review-outdated-group")).toHaveTextContent("1 outdated comment");
    expect(lines()).toEqual(["2"]);
    expect(screen.queryByTestId("review-tip-moved")).toBeNull();
    expect(screen.getByTestId("review-remap-note")).toHaveTextContent("1 outdated");
  });

  it("a line shifted since: its comment stays under the line it is about, without a `from` chip", async () => {
    await sendAfterTheWorktreeChanged({ outdated: false, mapped_line: 1, moved: true });
    expect(screen.queryByTestId("review-comment-moved-from")).toBeNull();
    expect(screen.queryByTestId("review-remap-note")).toBeNull();
  });
});

// --- CORE-205: a gesture the caller may not make stays, greyed ---------------

describe("ReviewPage — gestures the caller may not make (CORE-205)", () => {
  const WHY = "You can't comment on this Run. Ask an administrator of Shop.";
  /** The tooltip a keyboard focus opens on `el`. */
  const tooltipOf = async (el: HTMLElement) => {
    act(() => el.focus());
    const tip = await screen.findByRole("tooltip");
    act(() => el.blur());
    return tip;
  };
  /** Refuse the Operations `refused` picks, allow the rest. */
  const refuse = (refused: (op: OperationQuestion) => boolean) =>
    mockedAsk.mockImplementation((ops) =>
      Promise.resolve(
        ops.map((op) =>
          refused(op) ? { decision: "deny" as const, reason: "no_role", sentence: WHY } : { decision: "allow" as const },
        ),
      ),
    );

  it("asks once for the send on the Run and the resolve / reopen of each comment", async () => {
    mockedRun.mockResolvedValue(makeRun({ review_comments: [sentComment()] }));
    await openPage();
    await waitFor(() =>
      expect(mockedAsk).toHaveBeenCalledWith([
        { resource: "review_comment", verb: "create", target: RUN_ID },
        { resource: "review_comment", verb: { action: "resolve" }, target: `${RUN_ID}/rc-001` },
        { resource: "review_comment", verb: { action: "reopen" }, target: `${RUN_ID}/rc-001` },
      ]),
    );
  });

  it("a refused send greys Send to manager, Send all and Send now with the sentence; a click sends nothing", async () => {
    refuse((op) => op.verb === "create");
    await openPage();
    await openEditorAndSave("one");
    await waitFor(() => expect(screen.getByTestId("review-send-all")).toHaveAttribute("aria-disabled", "true"));
    const sendAll = screen.getByTestId("review-send-all");
    expect(sendAll).not.toBeDisabled();
    expect(await tooltipOf(sendAll)).toHaveTextContent(WHY);
    const sendOne = screen.getByTestId("review-comment-send");
    expect(sendOne).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(sendAll);
    fireEvent.click(sendOne);
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-old-2"));
    const editor = await screen.findByTestId("review-comment-editor");
    fireEvent.change(within(editor).getByTestId("review-editor-text"), { target: { value: "two" } });
    expect(within(editor).getByTestId("review-editor-send")).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(within(editor).getByTestId("review-editor-send"));
    expect(mockedSend).not.toHaveBeenCalled();
    expect(screen.getAllByTestId("review-comment").every((c) => c.dataset.state !== "sent")).toBe(true);
  });

  it("an allowed send leaves the Send buttons active", async () => {
    await openPage();
    await openEditorAndSave("one");
    await waitFor(() => expect(mockedAsk).toHaveBeenCalled());
    expect(screen.getByTestId("review-send-all")).not.toHaveAttribute("aria-disabled");
    expect(screen.getByTestId("review-comment-send")).not.toHaveAttribute("aria-disabled");
  });

  it("a refused resolution greys Resolve with the sentence and a click resolves nothing; Reopen stays active", async () => {
    const proposed = sentComment({ replies: [REPLY_NODE_PROPOSES], proposal_pending: true });
    mockedRun.mockResolvedValue(makeRun({ review_comments: [proposed] }));
    refuse((op) => typeof op.verb === "object" && op.verb.action === "resolve");
    await openPage();
    const card = await screen.findByTestId("review-comment");
    await waitFor(() => expect(within(card).getByTestId("review-comment-resolve")).toHaveAttribute("aria-disabled", "true"));
    const resolve = within(card).getByTestId("review-comment-resolve");
    expect(await tooltipOf(resolve)).toHaveTextContent(WHY);
    fireEvent.click(resolve);
    expect(mockedResolve).not.toHaveBeenCalled();
    expect(within(card).getByTestId("review-comment-reopen")).not.toHaveAttribute("aria-disabled");
  });
});

describe("ReviewPage — several repositories (CORE-384)", () => {
  const REPOS = {
    repos: [
      { id: null, name: "core", role: "primary" as const, path: "/w/core", files: 2, comments: 1 },
      { id: "ext", name: "ext", role: "secondary" as const, path: "/w/ext", files: 1, comments: 1 },
    ],
    read_only: ["infra"],
  };
  const mockedRepos = () => vi.mocked(fetchReviewRepos);
  const ONE = { repos: [REPOS.repos[0]], read_only: [] };

  it("shows no selector for a Run of one repository", async () => {
    mockedRepos().mockResolvedValue(ONE);
    await openPage();
    expect(screen.queryByTestId("review-repo")).toBeNull();
  });

  it("lists the writable repositories, and choosing one loads its refs and its diff", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    await openPage();
    const picker = await screen.findByTestId("review-repo");
    const trigger = within(picker).getByRole("button", { name: "Repository" });
    expect(trigger).toHaveTextContent("core");
    expect(trigger).toHaveTextContent("1/2");
    expect(trigger.getAttribute("title")).toContain("2 writable in this Run");
    expect(trigger.getAttribute("title")).toContain("Read-only ones (infra) are not reviewed");
    fireEvent.click(trigger);
    const options = screen.getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual([
      expect.stringContaining("primary · 2 files · 1 comment"),
      expect.stringContaining("secondary · rw · 1 file · 1 comment"),
    ]);
    mockedDiff.mockResolvedValue(diff([file({ path: "ext.rs" })]));
    fireEvent.click(options[1]);
    await waitFor(() => expect(mockedRefs).toHaveBeenCalledWith(RUN_ID, "ext"));
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, undefined, "ext"));
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(1));
    expect(window.location.search).toBe("?repo=ext");
    expect(screen.getByTestId("review-repo")).toHaveAttribute("data-repo", "ext");
    // The context expansion reads the secondary's files.
    await waitFor(() => expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "ext.rs", "fork", "ext"));
  });

  it("names each comment's repository, greys the other one's, and counts the displayed one's", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    mockedRun.mockResolvedValue(
      makeRun({
        review_comments: [
          sentComment({ id: "rc-001", line: 2, text: "here" }),
          sentComment({ id: "rc-002", repo: "ext", path: "ext.rs", line: 1, text: "there" }),
        ],
      }),
    );
    await openPage();
    await screen.findByTestId("review-repo");
    await waitFor(() => expect(screen.getAllByTestId("review-comment-row-repo")).toHaveLength(2));
    const lines = screen.getAllByTestId("review-comment-row-repo").map((l) => l.textContent);
    expect(lines).toEqual(["core · main.tsx:R2", "ext · ext.rs:R1"]);
    const rows = screen.getAllByTestId("review-comment-row");
    expect(rows[0]).not.toHaveAttribute("data-other-repo");
    expect(rows[1]).toHaveAttribute("data-other-repo", "true");
    expect(rows[1]).toHaveAttribute("data-dim", "true");
    // The header counts the comments of the repository on display.
    expect(screen.getByTestId("review-comment-total")).toHaveTextContent("1/1");
  });

  it("an old comment, without repository, sits on the primary", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    mockedRun.mockResolvedValue(makeRun({ review_comments: [sentComment({ id: "rc-001", line: 2, text: "old" })] }));
    await openPage();
    await screen.findByTestId("review-repo");
    await waitFor(() => expect(screen.getAllByTestId("review-comment-row")).toHaveLength(1));
    expect(screen.getByTestId("review-comment-row")).not.toHaveAttribute("data-dim");
  });

  it("a draft written in a secondary is kept in that repository", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    goto("?repo=ext");
    await openPage();
    await waitFor(() => expect(mockedRefs).toHaveBeenCalledWith(RUN_ID, "ext"));
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    await openEditorAndSave("in the secondary");
    const stored = JSON.parse(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`) ?? "[]");
    expect(stored).toHaveLength(1);
    expect(stored[0].repo).toBe("ext");
  });

  it("Send all also sends the drafts of the other repository; its chip names it and opens it", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    const extDraft = {
      key: "d-ext",
      repo: "ext",
      path: "src/main.tsx",
      side: "new",
      line: 2,
      from: "fork",
      to: "tip",
      text: "in the secondary",
      created_at: "2026-11-30T00:00:00Z",
      updated_at: "2026-11-30T00:00:00Z",
    };
    localStorage.setItem(`pdo.review.drafts.${RUN_ID}`, JSON.stringify([extDraft]));
    await openPage();
    await screen.findByTestId("review-repo");
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    await openEditorAndSave("in the primary");
    expect(screen.getByTestId("review-send-bar")).toHaveTextContent("2 drafts");
    expect(screen.getByTestId("review-drafts-pill")).toHaveTextContent("2 drafts");
    const chips = screen.getAllByTestId("review-send-chip");
    expect(chips.map((c) => c.textContent)).toEqual(["main.tsx:R2", "ext · main.tsx:R2"]);
    expect(chips[1]).toHaveAttribute("data-repo", "ext");

    mockedSend.mockResolvedValue({ sent: [], batch_id: "b1", manager_started: false });
    fireEvent.click(screen.getByTestId("review-send-all"));
    await waitFor(() => expect(mockedSend).toHaveBeenCalledTimes(1));
    expect(mockedSend).toHaveBeenCalledWith(RUN_ID, [
      // In the order they were written.
      { repo: "ext", path: "src/main.tsx", side: "new", line: 2, from: "fork", to: "tip", text: "in the secondary" },
      { path: "src/main.tsx", side: "new", line: 2, from: "fork", to: "tip", text: "in the primary" },
    ]);
  });

  it("a chip of the other repository's draft opens that repository, then reaches its line once that diff is loaded", async () => {
    mockedRepos().mockResolvedValue(REPOS);
    const scrollTo = vi.fn();
    Object.defineProperty(HTMLElement.prototype, "scrollTo", { value: scrollTo, configurable: true, writable: true });
    localStorage.setItem(
      `pdo.review.drafts.${RUN_ID}`,
      JSON.stringify([
        {
          key: "d-ext",
          repo: "ext",
          path: "src/main.tsx",
          side: "new",
          line: 2,
          from: "fork",
          to: "tip",
          text: "in the secondary",
          created_at: "2026-11-30T00:00:00Z",
          updated_at: "2026-11-30T00:00:00Z",
        },
      ]),
    );
    await openPage();
    await screen.findByTestId("review-repo");
    fireEvent.click(await screen.findByTestId("review-send-chip"));
    await waitFor(() => expect(mockedRefs).toHaveBeenCalledWith(RUN_ID, "ext"));
    await waitFor(() => expect(screen.getByTestId("review-repo")).toHaveAttribute("data-repo", "ext"));
    // On its repository, the draft is back in the diff body.
    await waitFor(() => expect(screen.getAllByTestId("review-comment")).toHaveLength(1));
    expect(screen.getByTestId("review-send-chip").textContent).toBe("main.tsx:R2");
    // The jump waits for the secondary's diff, then scrolls to the draft's file.
    await waitFor(() => expect(scrollTo).toHaveBeenCalledWith(expect.objectContaining({ behavior: "smooth" })));
    expect(mockedDiff).toHaveBeenCalledWith(RUN_ID, undefined, "ext");
    delete (HTMLElement.prototype as { scrollTo?: unknown }).scrollTo;
  });
});

// --- CORE-725: what is typed or unfolded survives any reload of the diff ------

describe("ReviewPage — a reload of the diff keeps what is typed and unfolded (CORE-725)", () => {
  const WORKTREE: RunRefs = {
    ...REFS,
    default_to: "worktree",
    refs: [...REFS.refs, { id: "worktree", kind: "worktree", label: "Working tree", git_ref: "w", sha: "w" }],
  };
  const FILE_GONE = "This file is no longer in the diff. Your comment is kept as a draft.";
  const PAIR_GONE = "This comparison is no longer available. Your comment is kept as a draft.";
  const running = (overrides: Partial<RunState> = {}) => makeRun({ status: "running", completed_at: null, ...overrides });
  const stored = (): { text: string; to: string }[] => JSON.parse(localStorage.getItem(`pdo.review.drafts.${RUN_ID}`) ?? "[]");
  const texts = () => stored().map((d) => d.text);
  const box = () => screen.queryByTestId("review-comment-editor");
  const field = () => screen.getByTestId("review-editor-text") as HTMLTextAreaElement;
  const plus = (n = 0) => fireEvent.click(within(screen.getAllByTestId("review-file")[n]).getByTestId("mock-add-new-2"));
  /** `src/main.tsx` without its line 2 on the new side: the number is in no hunk any more. */
  const SHORTER = file({ path: "src/main.tsx" });
  SHORTER.hunks = [{ ...SHORTER.hunks[0], lines: [{ kind: "context", content: "a", old_no: 1, new_no: 1 }] }];
  const ADR = TWO.files[1];

  beforeEach(() => {
    // A running Run on its working tree: the page always offers Reload.
    mockedRefs.mockResolvedValue(WORKTREE);
    mockedRun.mockResolvedValue(running());
  });

  /** Types as a person does: in the field that has the keyboard, at its caret. */
  function type(text: string) {
    const el = document.activeElement as HTMLTextAreaElement;
    expect(el).toBe(field());
    const at = el.selectionStart;
    fireEvent.change(el, { target: { value: el.value.slice(0, at) + text + el.value.slice(el.selectionEnd) } });
    el.setSelectionRange(at + text.length, at + text.length);
  }
  /** The mouse on Reload: the button takes the keyboard unless it refuses it, then the click. */
  function clickReload(name = "Reload") {
    const button = screen.getByRole("button", { name });
    if (fireEvent.mouseDown(button)) button.focus();
    fireEvent.click(button);
  }
  /** The next diff waits for the test to answer it. */
  function holdDiff() {
    let answer!: { ok: (d: StructuredDiff) => Promise<void>; fail: (message: string) => Promise<void> };
    mockedDiff.mockImplementationOnce(
      () =>
        new Promise((resolve, reject) => {
          answer = { ok: (d) => act(async () => resolve(d)), fail: (m) => act(async () => reject(new Error(m))) };
        }),
    );
    return { ok: (d: StructuredDiff) => answer.ok(d), fail: (m: string) => answer.fail(m) };
  }
  async function reload(next: StructuredDiff) {
    const calls = mockedDiff.mock.calls.length;
    const diffs = holdDiff();
    clickReload();
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledTimes(calls + 1));
    await diffs.ok(next);
    await textIsIn();
  }
  /** Opens a box and types half a sentence, the caret after « half »: a new comment, or a draft saved as « OLD ». */
  async function openBox(kind: "new comment" | "edited draft") {
    plus();
    await screen.findByTestId("review-comment-editor");
    if (kind === "edited draft") {
      type("OLD");
      fireEvent.click(screen.getByTestId("review-editor-save"));
      fireEvent.click(await screen.findByTestId("review-comment-edit"));
      field().setSelectionRange(0, 3);
    }
    type("half sentence");
    field().setSelectionRange(4, 4);
  }
  const KINDS = ["new comment", "edited draft"] as const;

  it.each(KINDS)("%s: the text of the file arrives, the box keeps its text, its caret and the keyboard", async (kind) => {
    const release: (() => void)[] = [];
    mockedFile.mockImplementation(() => new Promise((resolve) => release.push(() => resolve("a\nB\nC\n"))));
    render(<ReviewPage runId={RUN_ID} />);
    await waitFor(() => expect(release).not.toHaveLength(0));
    await openBox(kind);
    const before = field();
    await act(async () => release.forEach((r) => r()));
    expect(screen.getAllByTestId("review-file")[0]).toHaveAttribute("data-content", "ready");
    expect(field()).not.toBe(before);
    type(" a");
    expect(field()).toHaveValue("half a sentence");
  });

  it.each(KINDS)("%s: Reload keeps the diff on screen and the box in use, then brings the new diff under it", async (kind) => {
    await openPage();
    await openBox(kind);
    const diffs = holdDiff();
    clickReload();
    // A double click: the second one lands on « Reloading… ».
    clickReload("Reloading…");
    type(" a");
    expect(screen.getAllByTestId("review-file")).toHaveLength(2);
    expect(screen.queryByTestId("review-loading")).toBeNull();
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledTimes(2));
    await diffs.ok(diff([file({ path: "src/main.tsx" })]));
    expect(screen.getAllByTestId("review-file")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Reload" })).toBeInTheDocument();
    expect(mockedDiff).toHaveBeenCalledTimes(2);
    type(" whole");
    expect(field()).toHaveValue("half a whole sentence");
    expect(screen.getByTestId("mock-extend")).toContainElement(box());
  });

  it("the box shows the tab it was on", async () => {
    await openPage();
    await openBox("new comment");
    fireEvent.click(screen.getByTestId("review-editor-preview"));
    await reload(TWO);
    expect(screen.getByTestId("review-editor-preview-body")).toHaveTextContent("half sentence");
  });

  it("a resolved comment the person unfolded stays so across a reload, then folded once they fold it", async () => {
    const resolved = sentComment({ to_ref: "worktree", status: "resolved", resolved_at: "2026-09-09T00:50:00Z" });
    mockedRun.mockResolvedValue(running({ review_comments: [resolved] }));
    await openPage();
    const header = () => screen.getByTestId("review-comment-header");
    for (const expanded of ["true", "false"]) {
      fireEvent.click(header());
      expect(header()).toHaveAttribute("aria-expanded", expanded);
      await reload(TWO);
      expect(header()).toHaveAttribute("aria-expanded", expanded);
    }
  });

  it.each(KINDS)("%s: its line is gone, the box stays open at the top of the file", async (kind) => {
    await openPage();
    await openBox(kind);
    await reload(diff([SHORTER, ADR]));
    const group = screen.getByTestId("review-orphan-drafts");
    expect(group).toHaveTextContent("1 draft on a line that changed");
    expect(group).toContainElement(box());
    type(" a");
    expect(field()).toHaveValue("half a sentence");
    fireEvent.click(screen.getByTestId("review-editor-save"));
    expect(texts()).toEqual(["half a sentence"]);
    expect(box()).toBeNull();
  });

  it("a box opened on a context line unfolded by hand stays under it, until a reload folds that line", async () => {
    await openPage();
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-new-60"));
    await screen.findByTestId("review-comment-editor");
    type("on a context line");
    expect(screen.getByTestId("mock-extend")).toContainElement(box());
    expect(screen.queryByTestId("review-orphan-drafts")).toBeNull();
    await reload(TWO);
    expect(screen.getByTestId("review-orphan-drafts")).toContainElement(box());
    expect(field()).toHaveValue("on a context line");
    expect(field()).toHaveFocus();
  });

  it.each(KINDS)("%s: its file is gone, the text is kept as a draft and the page says so", async (kind) => {
    await openPage();
    await openBox(kind);
    await reload(diff([ADR]));
    expect(box()).toBeNull();
    expect(texts()).toEqual(["half sentence"]);
    expect(screen.getByTestId("review-toast")).toHaveTextContent(FILE_GONE);
    expect(screen.getByTestId("review-comment-row")).toHaveTextContent("half sentence");
  });

  it("its file is gone: an empty new comment closes without a word, an emptied draft keeps its saved text", async () => {
    await openPage();
    plus();
    await screen.findByTestId("review-comment-editor");
    await reload(diff([ADR]));
    expect(box()).toBeNull();
    expect(texts()).toEqual([]);
    expect(screen.queryByTestId("review-toast")).toBeNull();

    await reload(TWO);
    await openBox("edited draft");
    fireEvent.change(field(), { target: { value: " " } });
    await reload(diff([ADR]));
    expect(box()).toBeNull();
    expect(texts()).toEqual(["OLD"]);
  });

  describe("the box closes under the hands of the person typing", () => {
    let later = 0;
    const view = () => screen.getByTestId("review-view-toggle").getAttribute("data-view");
    /** A key that reaches the page; whether the browser may still act on it. */
    const key = (k: string) => fireEvent.keyDown(document.body, { key: k });
    beforeEach(() => {
      later = 0;
      const now = performance.now.bind(performance);
      const clock = vi.spyOn(performance, "now").mockImplementation(() => now() + later);
      return () => clock.mockRestore();
    });

    it.each(KINDS)("%s: the rest of the sentence triggers no shortcut, until a pause", async (kind) => {
      await openPage();
      await openBox(kind);
      await reload(diff([ADR]));
      expect(box()).toBeNull();
      for (const k of "up vain") {
        // Nor the browser's own: a space scrolls the page.
        expect(key(k)).toBe(false);
        later += 1000;
      }
      expect(view()).toBe("split");
      expect(screen.getByTestId("review-file")).toHaveAttribute("data-viewed", "false");
      later += 2000;
      key("u");
      expect(view()).toBe("unified");
    });

    it("a click gives the shortcuts back at once", async () => {
      await openPage();
      await openBox("new comment");
      await reload(diff([ADR]));
      key("u");
      expect(view()).toBe("split");
      fireEvent.pointerDown(document.body);
      key("u");
      expect(view()).toBe("unified");
    });

    it("a box the person had left changes nothing to the shortcuts", async () => {
      await openPage();
      await openBox("new comment");
      field().blur();
      await reload(diff([ADR]));
      expect(texts()).toEqual(["half sentence"]);
      key("u");
      expect(view()).toBe("unified");
    });
  });

  it.each(KINDS)("%s: its line is gone, the box is brought into view at the top of the file", async (kind) => {
    const seen: Element[] = [];
    const proto = Element.prototype as { scrollIntoView?: unknown };
    const before = proto.scrollIntoView;
    proto.scrollIntoView = function (this: Element) {
      seen.push(this);
    };
    try {
      await openPage();
      await openBox(kind);
      seen.length = 0;
      await reload(diff([ADR, SHORTER]));
      expect(screen.getByTestId("review-orphan-drafts")).toContainElement(box());
      expect(seen).toContain(box());
    } finally {
      proto.scrollIntoView = before;
    }
  });

  it.each(KINDS)("%s: the reload lands on another pair, the text is kept as a draft of its own pair", async (kind) => {
    await openPage();
    await openBox(kind);
    // The Run ended and its working tree is gone.
    mockedRefs.mockResolvedValue(REFS);
    clickReload();
    await waitFor(() => expect(screen.getByTestId("review-to")).toHaveTextContent("Run tip"));
    expect(screen.getByTestId("review-toast")).toHaveTextContent(PAIR_GONE);
    expect(box()).toBeNull();
    expect(stored()).toMatchObject([{ text: "half sentence", to: "worktree" }]);
  });

  it.each(KINDS)("%s: the Run is archived, the text is kept as a draft", async (kind) => {
    await openPage();
    await openBox(kind);
    mockedRun.mockResolvedValue(makeRun({ status: "archived" }));
    clickReload();
    await screen.findByTestId("review-archived");
    expect(screen.getByTestId("review-toast")).toHaveTextContent(FILE_GONE);
    expect(texts()).toEqual(["half sentence"]);
  });

  it("the person picking another pair closes the box; its text comes back on the line, no draft is made", async () => {
    await openPage();
    await openBox("new comment");
    fireEvent.click(screen.getByTestId("review-to"));
    fireEvent.click(screen.getByTestId("review-ref-option-tip"));
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledTimes(2));
    expect(box()).toBeNull();
    expect(texts()).toEqual([]);
    expect(screen.queryByTestId("review-toast")).toBeNull();
    fireEvent.click(await screen.findByTestId("review-reset"));
    await waitFor(() => expect(screen.getAllByTestId("review-file")).toHaveLength(2));
    expect(box()).toBeNull();
    await textIsIn();
    plus();
    expect(await screen.findByTestId("review-editor-text")).toHaveValue("half sentence");
  });

  it("a reload that fails keeps the diff and the box, says why, and Reload works again", async () => {
    await openPage();
    await openBox("new comment");
    const diffs = holdDiff();
    // The daemon answers nothing: the Run neither.
    mockedRun.mockRejectedValueOnce(new Error("busy"));
    clickReload();
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledTimes(2));
    await diffs.fail("busy");
    expect(screen.getByTestId("review-toast")).toHaveTextContent("Reload failed — busy. The diff on screen has not changed.");
    expect(screen.queryByTestId("review-error")).toBeNull();
    type(" a");
    await reload(diff([file({ path: "src/main.tsx" })]));
    expect(screen.getAllByTestId("review-file")).toHaveLength(1);
    expect(field()).toHaveValue("half a sentence");
  });

  it.each(["Send now", "Send all"])("after a reload, %s takes the text on screen of the draft being edited", async (gesture) => {
    mockedSend.mockResolvedValue({ sent: [], batch_id: "b", manager_started: false });
    await openPage();
    await openBox("edited draft");
    await reload(TWO);
    fireEvent.click(screen.getByTestId(gesture === "Send now" ? "review-editor-send" : "review-send-all"));
    await waitFor(() => expect(mockedSend).toHaveBeenCalledTimes(1));
    expect(mockedSend.mock.calls[0][1].map((i) => i.text)).toEqual(["half sentence"]);
    await waitFor(() => expect(texts()).toEqual([]));
    expect(box()).toBeNull();
  });

  it("Send all, the draft being edited hidden in a folded file: the saved text goes, the edit stays a draft", async () => {
    mockedSend.mockResolvedValue({ sent: [], batch_id: "b", manager_started: false });
    await openPage();
    await openBox("edited draft");
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByRole("button", { expanded: true }));
    expect(box()).toBeNull();
    fireEvent.click(screen.getByTestId("review-send-all"));
    await waitFor(() => expect(mockedSend).toHaveBeenCalledTimes(1));
    expect(mockedSend.mock.calls[0][1].map((i) => i.text)).toEqual(["OLD"]);
    await waitFor(() => expect(texts()).toEqual(["half sentence"]));
  });

  it("Reload leaves the keyboard where the person put it, not in a box they left", async () => {
    await openPage();
    await openBox("new comment");
    field().blur();
    await reload(TWO);
    expect(field()).not.toHaveFocus();
    expect(field()).toHaveValue("half sentence");
  });

  it("a failed reload keeps the « Node delivered » banner", async () => {
    const live = { ...WORKTREE, refs: [...WORKTREE.refs, { ...WORKTREE.refs[0], id: "live:impl", label: "live" }] };
    mockedRefs.mockResolvedValue(live);
    goto("?from=fork&to=live:impl");
    await openPage();
    act(() => {
      for (const fn of [...socketSubscribers]) fn({ type: "event", event: { run_id: RUN_ID, kind: "node_delivered", node_id: "impl", iter: 1, ts: "x" } });
    });
    await screen.findByTestId("review-node-delivered");
    // The tip moved with it: the banner offers Reload.
    mockedRun.mockResolvedValue(running({ nodes: { impl: { delivery: { before: "a", after: "b" } } } as unknown as RunState["nodes"] }));
    pushEvent("node_delivered");
    await screen.findByTestId("review-tip-moved");
    const diffs = holdDiff();
    clickReload();
    expect(screen.queryByTestId("review-node-delivered")).toBeNull();
    await waitFor(() => expect(mockedDiff).toHaveBeenCalledTimes(2));
    await diffs.fail("busy");
    expect(screen.getByTestId("review-node-delivered")).toBeInTheDocument();
  });

  it("the edit of a draft left for another one does not come back in a new comment", async () => {
    await openPage();
    await openBox("edited draft");
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-old-2"));
    await waitFor(() => expect(screen.getAllByTestId("review-comment-editor")).toHaveLength(2));
    const second = screen.getAllByTestId("review-comment-editor").find((b) => b.dataset.anchor === "main.tsx:L2")!;
    fireEvent.change(within(second).getByTestId("review-editor-text"), { target: { value: "second" } });
    fireEvent.click(within(second).getByTestId("review-editor-save"));
    fireEvent.click(await screen.findByTestId("review-comment-edit"));
    const left = await waitFor(() => screen.getAllByTestId("review-comment").find((c) => c.dataset.anchor === "main.tsx:R2")!);
    expect(left).toHaveTextContent("OLD");
    fireEvent.click(within(left).getByTestId("review-comment-delete"));
    plus();
    await waitFor(() => expect(screen.getAllByTestId("review-comment-editor")).toHaveLength(2));
    const fresh = screen.getAllByTestId("review-comment-editor").find((b) => b.dataset.anchor === "main.tsx:R2")!;
    expect(within(fresh).getByTestId("review-editor-text")).toHaveValue("");
  });

  it.each(["cancel", "save"])("nothing of a closed box comes back: %s, then + on the same line", async (gesture) => {
    await openPage();
    await openBox("new comment");
    await reload(TWO);
    fireEvent.click(screen.getByTestId(`review-editor-${gesture}`));
    expect(box()).toBeNull();
    if (gesture === "save") fireEvent.click(await screen.findByTestId("review-comment-delete"));
    await textIsIn();
    plus();
    expect(await screen.findByTestId("review-editor-text")).toHaveValue("");
  });

  it("one new comment per file: + on another file opens a second box, + on the same file replaces its own", async () => {
    await openPage();
    await openBox("new comment");
    plus(1);
    await waitFor(() => expect(screen.getAllByTestId("review-comment-editor")).toHaveLength(2));
    fireEvent.click(within(screen.getAllByTestId("review-file")[0]).getByTestId("mock-add-old-2"));
    await waitFor(() =>
      expect(screen.getAllByTestId("review-comment-editor").map((b) => b.dataset.anchor)).toEqual(["main.tsx:L2", "0068.md:R2"]),
    );
  });

  it("the new diff is large: the file of an open box stays unfolded, the others fold", async () => {
    await openPage();
    await openBox("new comment");
    const many = Array.from({ length: 41 }, (_, i) => file({ path: `web/f${i}.ts` }));
    await reload(diff([file({ path: "src/main.tsx" }), ...many]));
    expect(field()).toHaveValue("half sentence");
    const open = screen.getAllByTestId("review-file").filter((c) => c.dataset.collapsed === "false");
    expect(open.map((c) => c.dataset.path)).toEqual(["src/main.tsx"]);
  });

  it("the text of a file is fetched again after a reload, for the new hunks", async () => {
    await openPage();
    mockedFile.mockClear();
    await reload(TWO);
    await waitFor(() => expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "src/main.tsx", "worktree"));
    expect(mockedFile).toHaveBeenCalledWith(RUN_ID, "src/main.tsx", "fork");
  });
});
