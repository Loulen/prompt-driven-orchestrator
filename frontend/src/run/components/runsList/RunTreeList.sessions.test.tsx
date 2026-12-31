/**
 * The Runs de session of the Runs list: read apart once the « Sessions » filter
 * asks for them, their row saying what opened them, no gesture of a Pipeline on
 * it.
 */
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import type { Project } from "../../../workspace/model/project";
import ExtensionContextProvider from "../../../shared/extensions/ExtensionContextProvider";
import { resetExtensions } from "../../../shared/extensions/store";
import { useSelectionStore } from "../../../stores/selectionStore";
import { useGestureRightsStore } from "../../store/gestureRightsStore";
import { NOTHING_REFUSED } from "../../model/runGestures";
import { TERMINATE_FIRST } from "../../model/listedSessions";
import { useRunsPane } from "../../store/runsList/useRunsPane";
import RunFilterMenu from "./RunFilterMenu";
import RunTreeList from "./RunTreeList";

const { fetchSessionRuns } = vi.hoisted(() => ({ fetchSessionRuns: vi.fn() }));
vi.mock("../../api/runs", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/runs")>()),
  fetchArchivedRuns: vi.fn(async () => ({ runs: [], total: 0 })),
  fetchSessionRuns,
}));

function entry(id: string, over: Partial<RunListEntry> = {}): RunListEntry {
  return {
    run_id: id,
    name: `Run ${id}`,
    pipeline_name: "ship",
    status: "running",
    effective_repo: "/repos/shop",
    project_id: "p1",
    stalled: false,
    started_at: "2026-12-31T10:00:00Z",
    activity: [],
    nodes: [{ id: "n", status: "running" }],
    ...over,
  } as RunListEntry;
}

const RUNS = [entry("ship-it")];
const PROJECTS = [{ id: "p1", name: "Checkout", members: ["/repos/shop"] }] as unknown as Project[];
const IN_CANVAS = entry("canvas", {
  pipeline_name: "Notes",
  session: { extension: "demo", kind: "Canvas", name: "Sprint board" },
});
const NOWHERE = entry("support", {
  effective_repo: "",
  project_id: undefined,
  status: "awaiting_user",
  set_aside: { phase: "set_aside", since: "2026-12-31T10:30:00Z" } as RunListEntry["set_aside"],
  session: { extension: "demo", kind: "Support agent" },
});

function List() {
  const pane = useRunsPane({ runs: RUNS, selectedRunId: null, onSelectRun: vi.fn(), projects: PROJECTS, onOpenProjectSettings: vi.fn() });
  return (
    <>
      <RunFilterMenu
        options={pane.filterOptions}
        value={pane.runFilter}
        onChange={pane.setRunFilter}
        attributeFilter={{}}
        onAttributeFilterChange={vi.fn()}
        projectFilter={{}}
        onProjectFilterChange={vi.fn()}
        count={pane.filterCount}
        onClearAll={pane.clearFilters}
      />
      <output data-testid="bulk">
        {[pane.pauseItems, pane.cleanupItems, pane.retryItems].map((items) => items.length).join(" ")}
      </output>
      <RunTreeList
        pane={pane}
        runs={RUNS}
        triggers={[]}
        selectedRunId={null}
        onSelectRun={vi.fn()}
        onShowTriggers={vi.fn()}
        onNewRun={vi.fn()}
      />
    </>
  );
}

const rows = () => [...document.querySelectorAll("[data-run-row]")].map((r) => r.getAttribute("data-run-row"));
const row = (id: string) => document.querySelector<HTMLElement>(`[data-run-row="${id}"]`)!;
const choose = (name: string) =>
  fireEvent.click(within(screen.getByTestId("run-filter-sessions")).getByRole("radio", { name }));

beforeEach(() => {
  localStorage.clear();
  resetExtensions();
  useSelectionStore.setState({ runs: [] });
  useGestureRightsStore.setState({ rights: NOTHING_REFUSED, viewed: null, listed: new Set() });
  fetchSessionRuns.mockReset().mockResolvedValue([IN_CANVAS, NOWHERE]);
  render(
    <ExtensionContextProvider selectedRun={null} runs={RUNS} projects={PROJECTS}>
      <List />
    </ExtensionContextProvider>,
  );
});

describe("the sessions of the Runs list", () => {
  it("are not even read while hidden, then join the Runs, or show alone", async () => {
    expect(rows()).toEqual(["ship-it"]);
    expect(fetchSessionRuns).not.toHaveBeenCalled();
    expect(screen.getByTestId("run-filter-count")).toHaveTextContent("No filter");

    choose("Shown");
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(screen.getByTestId("run-filter-count")).toHaveTextContent("1 filter");

    choose("Only");
    expect(rows()).toEqual(["canvas", "support"]);
    expect(screen.getAllByTestId("run-repo-label").map((l) => l.textContent)).toEqual(["Checkout", "No project"]);
    // « No project » is nothing to name: no pencil on it.
    const [checkout, none] = screen.getAllByTestId("run-repo-group");
    expect(within(checkout).getByTestId("run-group-pencil")).toBeInTheDocument();
    expect(within(none).queryByTestId("run-group-pencil")).toBeNull();

    fireEvent.click(screen.getByTestId("run-filter-clear-all"));
    expect(rows()).toEqual(["ship-it"]);
  });

  it("say what opened them in place of a Pipeline, a moon on one set aside", async () => {
    choose("Shown");
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(within(row("canvas")).getByTestId("run-session-opener")).toHaveTextContent("Canvas · Sprint board");
    expect(within(row("canvas")).queryByTestId("run-pipeline-name")).toBeNull();
    expect(within(row("canvas")).queryByTestId("run-node-pips")).toBeNull();
    expect(within(row("canvas")).queryByTestId("run-set-aside-mark")).toBeNull();
    expect(within(row("support")).getByTestId("run-session-opener")).toHaveTextContent("Support agent");
    expect(within(row("support")).getByTestId("run-set-aside-mark")).toBeInTheDocument();
    expect(within(row("ship-it")).getByTestId("run-pipeline-name")).toHaveTextContent("ship");
  });

  it("offer no gesture of a Pipeline, and are archived once ended only", async () => {
    choose("Only");
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.keyDown(row("canvas"), { key: "F2" });
    expect(screen.queryByTestId("rename-input")).toBeNull();
    fireEvent.click(within(row("canvas")).getByTestId("run-row-menu"));
    const cleanup = await screen.findByTestId("run-menu-cleanup");
    expect(cleanup).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("menu")).toHaveTextContent(TERMINATE_FIRST);
    for (const verb of ["rename", "pause", "open-shell"]) expect(screen.queryByTestId(`run-menu-${verb}`)).toBeNull();

    act(() => useSelectionStore.setState({ runs: ["canvas", "support"] }));
    expect(screen.getByTestId("bulk")).toHaveTextContent("0 0 0");
  });
});
