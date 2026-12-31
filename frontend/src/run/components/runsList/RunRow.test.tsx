/**
 * A Run's row, on two lines: status, name, Trigger, child counts
 * and node progress; then pipeline, the extensions' marks, last activity and cost.
 * One hover action for its status, then the « ⋯ » menu.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import ExtensionContextProvider from "../../../shared/extensions/ExtensionContextProvider";
import { resetExtensions } from "../../../shared/extensions/store";
import { useSelectionStore } from "../../../stores/selectionStore";
import { useGestureRightsStore } from "../../store/gestureRightsStore";
import { NOTHING_REFUSED } from "../../model/runGestures";
import { useRunsPane } from "../../store/runsList/useRunsPane";
import { resetRunCosts } from "../../store/runCosts";
import RunTreeList from "./RunTreeList";
import { resetAppearance } from "../../../hooks/useAppearance";
import { ELEMENTS_STORAGE_KEY } from "../../../lib/appearance";
import { exactDate } from "../../../shared/ui/kit/relativeDateFormat";
import { archiveRuns, resetArchiving } from "../../store/runsList/archivingRuns";
import { resetOperations } from "../../../shared/http/operations";
import { resetToasts, useToasts } from "../../../shared/ui/toast";
import { consumeTerminalFocus, resetTerminalFocusIntent } from "../../../session/model/terminalFocusIntent";

const NOW = Date.now();
const ago = (minutes: number) => new Date(NOW - minutes * 60_000).toISOString();

function entry(over: Partial<RunListEntry>): RunListEntry {
  return {
    run_id: "r1",
    name: "Add a product search",
    pipeline_name: "implement-review",
    status: "completed",
    effective_repo: "/repos/shop",
    stalled: false,
    started_at: ago(30),
    completed_at: ago(16),
    ...over,
  } as RunListEntry;
}

function List({ runs }: { runs: RunListEntry[] }) {
  const pane = useRunsPane({ runs, selectedRunId: null, onSelectRun: vi.fn(), projects: [] });
  return (
    <RunTreeList
      pane={pane}
      runs={runs}
      triggers={[]}
      selectedRunId={null}
      onSelectRun={vi.fn()}
      onNewRun={vi.fn()}
      onShowTriggers={vi.fn()}
    />
  );
}

function mount(runs: RunListEntry[]) {
  return render(
    <ExtensionContextProvider selectedRun={null} runs={runs} projects={[]}>
      <List runs={runs} />
    </ExtensionContextProvider>,
  );
}

const row = (id: string) => document.querySelector(`[data-run-row="${id}"]`) as HTMLElement;

beforeEach(() => {
  // Every element of the row shown: what it draws, whatever the defaults hide.
  localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify({ "runs.list.cost": true, "runs.list.node-pips": true }));
  resetAppearance();
  resetExtensions();
  resetRunCosts();
  resetArchiving();
  resetOperations();
  resetToasts();
  useGestureRightsStore.setState({ rights: NOTHING_REFUSED, viewed: null, listed: new Set() });
  useSelectionStore.getState().clear("runs");
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      String(url).includes("/runs/costs")
        ? new Response(
            JSON.stringify({
              runs: [
                {
                  run_id: "r1",
                  cost: { usd: 0.4141, partial: false, unpriced_models: [], uncosted_harnesses: [], by_harness: [] },
                },
              ],
            }),
            { status: 200, headers: { "Content-Type": "application/json" } },
          )
        : new Response("[]", { status: 200, headers: { "Content-Type": "application/json" } }),
    ),
  );
});

describe("a Run's row", () => {
  it("ends its meta line with its last activity and its cost", async () => {
    mount([entry({ last_activity_at: ago(12) })]);
    expect(within(row("r1")).getByTestId("run-last-activity")).toHaveTextContent("12m");
    expect(await within(row("r1")).findByTestId("run-cost")).toHaveTextContent("$0.41");
    const meta = within(row("r1")).getByTestId("run-pipeline-name").parentElement!;
    expect(meta).toContainElement(within(row("r1")).getByTestId("run-cost"));
  });

  it("dates a Run without a known activity by its end, else its start; its tooltip names all three", async () => {
    mount([entry({})]);
    const date = within(row("r1")).getByTestId("run-last-activity");
    expect(date).toHaveTextContent("16m");
    fireEvent.pointerEnter(date);
    fireEvent.pointerMove(date);
    const tip = await screen.findByTestId("relative-date-tip");
    expect(tip).toHaveTextContent("Last activity");
    expect(tip).toHaveTextContent("Started");
    expect(tip).toHaveTextContent("Ended");
    expect(tip).toHaveTextContent(exactDate(ago(30))!);
    expect(tip).toHaveTextContent(exactDate(ago(16))!);
  });

  it("starts a Run that waited for a Runner when it left the queue, in its tooltip (API 0.46)", async () => {
    mount([entry({ left_queue_at: ago(20), last_activity_at: ago(16) })]);
    const date = within(row("r1")).getByTestId("run-last-activity");
    fireEvent.pointerEnter(date);
    fireEvent.pointerMove(date);
    const tip = await screen.findByTestId("relative-date-tip");
    expect(tip).toHaveTextContent(`Started${exactDate(ago(20))}`);
    expect(tip).not.toHaveTextContent(exactDate(ago(30))!);
  });

  it("says a Run stopped while it waited was created, never started, in its tooltip", async () => {
    mount([entry({ status: "halted", never_had_a_runner: true, last_activity_at: ago(16) })]);
    const date = within(row("r1")).getByTestId("run-last-activity");
    fireEvent.pointerEnter(date);
    fireEvent.pointerMove(date);
    const tip = await screen.findByTestId("relative-date-tip");
    expect(tip).toHaveTextContent(`Created${exactDate(ago(30))}`);
    expect(tip).not.toHaveTextContent("Started");
  });

  it("dates a live Run by its start until it has an activity, and shows no cost the daemon does not tell", async () => {
    mount([entry({ run_id: "r2", status: "running", completed_at: undefined, started_at: ago(75) })]);
    expect(within(row("r2")).getByTestId("run-last-activity")).toHaveTextContent("1h");
    await waitFor(() => expect(fetch).toHaveBeenCalled());
    expect(within(row("r2")).queryByTestId("run-cost")).toBeNull();
  });

  it("draws one square per working node, the rest as a count", () => {
    const nodes = Array.from({ length: 10 }, (_, i) => ({
      id: `n${i}`,
      status: i < 3 ? ("completed" as const) : i === 3 ? ("running" as const) : ("pending" as const),
    }));
    mount([entry({ status: "running", completed_at: undefined, nodes })]);
    const pips = within(row("r1")).getByTestId("run-node-pips");
    expect(pips).toHaveAccessibleName("3 of 10 nodes done");
    expect(pips.querySelectorAll("i")).toHaveLength(8);
    expect(pips.querySelector('i[data-st="running"]')).not.toBeNull();
    expect(pips).toHaveTextContent("+2");
  });

  it("waiting for a Runner, says its place in the queue instead of its pipeline, under the hourglass", () => {
    mount([entry({ status: "waiting_for_runner", queue_rank: 2, completed_at: undefined })]);
    expect(within(row("r1")).getByTestId("run-queue-place")).toHaveTextContent("waiting for a Runner · 2nd");
    expect(within(row("r1")).queryByTestId("run-pipeline-name")).toBeNull();
    expect(row("r1")).toHaveAttribute("aria-label", "Add a product search, Waiting for a Runner");
  });

  it("prepared on a Runner, says where and how far instead of its pipeline (CORE-442)", () => {
    mount([
      entry({
        status: "preparing",
        preparation: { runner: "8f1c", runner_name: "box-1", phase: "cloning" },
        completed_at: undefined,
      }),
    ]);
    const line = within(row("r1")).getByTestId("run-preparation");
    expect(line).toHaveTextContent("Preparing on box-1 · cloning…");
    expect(line).toHaveAttribute("title", "Preparing on box-1 · cloning…");
    expect(within(row("r1")).queryByTestId("run-pipeline-name")).toBeNull();
    expect(row("r1")).toHaveAttribute("aria-label", "Add a product search, Preparing");
  });

  it("failed while prepared, says which step failed and why instead of its pipeline (CORE-442)", () => {
    mount([
      entry({
        status: "failed",
        preparation_failure: {
          runner: "8f1c",
          runner_name: "box-1",
          phase: "cloning",
          cause: "no token for git.example.com",
        },
      }),
    ]);
    const line = within(row("r1")).getByTestId("run-preparation-failure");
    expect(line).toHaveTextContent("failed · clone failed: no token for git.example.com");
    expect(line).toHaveAttribute("title", "failed · clone failed: no token for git.example.com");
    expect(within(row("r1")).queryByTestId("run-pipeline-name")).toBeNull();
  });

  it("failed once running, keeps its pipeline", () => {
    mount([entry({ status: "failed", failure_reason: "node crashed" })]);
    expect(within(row("r1")).queryByTestId("run-preparation-failure")).toBeNull();
    expect(within(row("r1")).getByTestId("run-pipeline-name")).toBeInTheDocument();
  });

  it("on the embedded Runner, says no preparation", () => {
    mount([entry({ status: "running", completed_at: undefined })]);
    expect(within(row("r1")).queryByTestId("run-preparation")).toBeNull();
    expect(within(row("r1")).getByTestId("run-pipeline-name")).toBeInTheDocument();
  });

  it("is named by its name and its status alone", () => {
    mount([entry({ status: "failed", nodes: [{ id: "a", status: "failed" }] })]);
    expect(row("r1")).toHaveAccessibleName("Add a product search, Failed");
  });

  it("keeps a 200-character name whole in its title, on one line", () => {
    const name = "x".repeat(200);
    mount([entry({ name })]);
    const label = within(row("r1")).getByTestId("run-display-label");
    expect(label).toHaveClass("lp-name");
    expect(label).toHaveAttribute("title", name);
  });

  it("offers the one action its status calls for, then the menu", () => {
    mount([
      entry({ run_id: "a", status: "running", completed_at: undefined }),
      entry({ run_id: "b", status: "paused", completed_at: undefined }),
      entry({ run_id: "c", status: "failed" }),
    ]);
    const bar = (id: string) => within(row(id)).getByTestId("run-row-actions");
    expect(within(bar("a")).getByRole("button", { name: "Pause" })).toBeInTheDocument();
    expect(within(bar("b")).getByRole("button", { name: "Resume" })).toBeInTheDocument();
    expect(within(bar("c")).getByRole("button", { name: "Archive" })).toBeInTheDocument();
    for (const id of ["a", "b", "c"]) {
      expect(within(bar(id)).getAllByRole("button")).toHaveLength(2);
      expect(within(bar(id)).getByTestId("run-row-menu")).toBeInTheDocument();
    }
  });

  it("keeps its hover bar on its first line, so its date's tooltip stays in reach", () => {
    // Centred on two lines, the bar covered the upper half of the date.
    mount([entry({ run_id: "a" })]);
    expect(row("a")).toHaveAttribute("data-lines", "2");
    const css = readFileSync(join(import.meta.dirname, "..", "..", "..", "app", "leftList.css"), "utf8");
    const selector = '.lp-row[data-run-row][data-lines="2"] > .lp-hover {';
    expect(css).toContain(selector);
    const rule = css.slice(css.indexOf(selector), css.indexOf("}", css.indexOf(selector)));
    expect(rule).toMatch(/top: 1px;/);
    expect(rule).toMatch(/transform: none;/);
  });

  it("keeps room for its hover bar on its first line while the bar shows, so its Trigger's bolt stays in reach", () => {
    // jsdom has no layout: the bolt beside the bar is measured in e2e/left-lists.spec.ts.
    mount([entry({ run_id: "a", triggered_by: "t1" })]);
    const line = row("a").querySelector(":scope > .lp-l1")!;
    expect(line).toContainElement(within(row("a")).getByTestId("run-trigger-badge"));
    expect(line.lastElementChild).toHaveClass("lp-end");
    const css = readFileSync(join(import.meta.dirname, "..", "..", "..", "app", "leftList.css"), "utf8");
    const rules = [...css.matchAll(/([^{}]*\.lp-row\[data-run-row\][^{}]*> \.lp-l1 > \.lp-end)\s*\{([^}]*)\}/g)];
    const reserving = rules.filter(([, , body]) => /min-width:/.test(body));
    expect(reserving).toHaveLength(1);
    const [, selector, body] = reserving[0];
    // The three states that show the bar, on a row that has one.
    expect(selector).toContain(":has(> .lp-hover)");
    expect(selector).toContain(":hover");
    expect(selector).toContain(":focus-within");
    expect(selector).toContain(":has(> .lp-hover [data-popup-open])");
    // Two buttons, the most the bar holds (above).
    expect(body).toContain("2 * var(--h-control-sm)");
  });
});

describe("a Run's row while it is archived (CORE-378)", () => {
  const R1 = [{ id: "r1", label: "Add a product search", family: ["r1"] }];
  function holdArchive(): { answer: (r: Response) => void } {
    let answer!: (r: Response) => void;
    const base = vi.mocked(fetch).getMockImplementation()!;
    vi.mocked(fetch).mockImplementation(((url: string, init?: RequestInit) =>
      String(url).includes("/commands") && init?.method === "POST"
        ? new Promise<Response>((res) => (answer = res))
        : base(url, init)) as typeof fetch);
    return { answer: (r) => answer(r) };
  }

  it("waits, dimmed, a spinner for its status and « archiving » for its date", async () => {
    holdArchive();
    mount([entry({})]);
    act(() => void archiveRuns(R1));
    const r = row("r1");
    expect(r).toHaveAttribute("data-archiving");
    expect(within(r).getByTestId("run-archiving-spinner")).toBeInTheDocument();
    expect(within(r).queryByTestId("run-status-dot")).toBeNull();
    expect(within(r).getByTestId("run-archiving")).toHaveTextContent("archiving");
    expect(within(r).queryByTestId("run-last-activity")).toBeNull();
  });

  it("comes back on a refusal, the daemon's message in a toast", async () => {
    const held = holdArchive();
    mount([entry({})]);
    let failed: Promise<unknown>;
    act(() => {
      failed = archiveRuns(R1);
    });
    await waitFor(() => expect(row("r1")).toHaveAttribute("data-archiving"));
    await act(async () => {
      held.answer(
        new Response(JSON.stringify({ error: "worktree is locked by another git process" }), {
          status: 409,
          headers: { "Content-Type": "application/json" },
        }),
      );
      await failed!;
    });
    expect(row("r1")).not.toHaveAttribute("data-archiving");
    expect(within(row("r1")).getByTestId("run-status-dot")).toBeInTheDocument();
    expect(useToasts.getState().toasts).toEqual([
      expect.objectContaining({ kind: "error", message: expect.stringContaining("worktree is locked by another git process") }),
    ]);
  });
});

describe("a Run's row: terminal focus intent (CORE-494)", () => {
  beforeEach(() => resetTerminalFocusIntent());

  it("opened with the mouse, arms the focus of the terminal it shows", () => {
    mount([entry({})]);
    fireEvent.click(row("r1"), { detail: 1 });
    expect(consumeTerminalFocus()).toBe(true);
  });

  it("opened with Enter, does not", () => {
    mount([entry({})]);
    row("r1").focus();
    fireEvent.keyDown(row("r1"), { key: "Enter" });
    expect(consumeTerminalFocus()).toBe(false);
  });
});

describe("a Run's row: the keyboard on its controls (CORE-773)", () => {
  /** The app's shortcuts listen on `window`. */
  const heard = vi.fn();
  beforeEach(() => {
    heard.mockClear();
    window.addEventListener("keydown", heard);
  });
  afterEach(() => window.removeEventListener("keydown", heard));

  it.each(["run-tree-chevron", "run-trigger-badge", "run-external-source", "run-row-menu"])(
    "%s lets the shortcuts pass, not the keys of the row",
    (testId) => {
      const provenance = { extension: "ext", label: "T-1", link: "#/x" } as RunListEntry["provenance"];
      mount([entry({ run_id: "a", triggered_by: "t1", provenance }), entry({ run_id: "b", parent_run_id: "a" })]);
      const control = within(row("a")).getByTestId(testId);
      fireEvent.keyDown(control, { key: "k", ctrlKey: true });
      fireEvent.keyDown(control, { key: "/" });
      expect(heard).toHaveBeenCalledTimes(2);
      fireEvent.keyDown(control, { key: "ArrowLeft" });
      expect(heard).toHaveBeenCalledTimes(2);
    },
  );

  it("chosen in the menu, Rename keeps the focus in its field", async () => {
    mount([entry({ run_id: "a" })]);
    act(() => within(row("a")).getByTestId("run-row-menu").focus());
    await userEvent.keyboard("{Enter}");
    (await screen.findByTestId("run-menu-rename")).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByTestId("run-row-menu-content")).toBeNull());
    await waitFor(() => expect(screen.getByTestId("rename-input")).toHaveFocus());
    await userEvent.keyboard("x");
    expect(screen.getByTestId("rename-input")).toHaveFocus();
  });
});

describe("a Run's row: the focus after a rename (CORE-773)", () => {
  /** The bodies of the renames sent to the daemon, which answers when told. */
  function holdRename() {
    const sent: unknown[] = [];
    const answers: (() => void)[] = [];
    const base = vi.mocked(fetch).getMockImplementation()!;
    vi.mocked(fetch).mockImplementation(((url: string, init?: RequestInit) => {
      if (!String(url).includes("/commands") || init?.method !== "POST") return base(url, init);
      sent.push(JSON.parse(String(init.body)));
      return new Promise<Response>((res) => answers.push(() => res(new Response("{}", { status: 200 }))));
    }) as typeof fetch);
    return { sent, answer: () => act(async () => answers.forEach((a) => a())) };
  }
  async function startRename() {
    act(() => row("a").focus());
    await userEvent.keyboard("{F2}");
    await waitFor(() => expect(screen.getByTestId("rename-input")).toHaveFocus());
    await userEvent.keyboard(" v2");
  }

  it("Enter renames once and gives it back to the row, which F2 renames again", async () => {
    const { sent, answer } = holdRename();
    mount([entry({ run_id: "a" }), entry({ run_id: "b" })]);
    await startRename();
    await userEvent.keyboard("{Enter}");
    await answer();
    expect(screen.queryByTestId("rename-input")).toBeNull();
    expect(row("a")).toHaveFocus();
    expect(sent).toHaveLength(1);
    await userEvent.keyboard("{F2}");
    expect(screen.getByTestId("rename-input")).toBeInTheDocument();
  });

  it("Escape renames nothing and gives it back to the row", async () => {
    const { sent } = holdRename();
    mount([entry({ run_id: "a" }), entry({ run_id: "b" })]);
    await startRename();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByTestId("rename-input")).toBeNull();
    expect(row("a")).toHaveFocus();
    expect(sent).toHaveLength(0);
  });

  it("a click elsewhere renames too, and keeps the focus where it was made", async () => {
    const { sent, answer } = holdRename();
    mount([entry({ run_id: "a" }), entry({ run_id: "b" })]);
    await startRename();
    await userEvent.click(row("b"));
    await answer();
    expect(screen.queryByTestId("rename-input")).toBeNull();
    expect(row("b")).toHaveFocus();
    expect(sent).toHaveLength(1);
  });

  it("a click made while the daemon answers keeps the focus too", async () => {
    const { sent, answer } = holdRename();
    mount([entry({ run_id: "a" }), entry({ run_id: "b" })]);
    await startRename();
    await userEvent.keyboard("{Enter}");
    await userEvent.click(row("b"));
    await answer();
    expect(row("b")).toHaveFocus();
    expect(sent).toHaveLength(1);
  });
});
