import { describe, it, expect, vi, beforeEach } from "vitest";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import FireHistory from "./FireHistory";
import type { TriggerFire } from "../../../shared/generated/TriggerFire";
import { FIRE_OUTCOME_FILTER_STORAGE_KEY, saveFireOutcomeFilter } from "../../store/fireOutcomeFilter";

const fetchTriggerFires = vi.fn();

vi.mock("../../api/triggers", () => ({
  fetchTriggerFires: (id: string, outcomes: string[]) => fetchTriggerFires(id, outcomes),
}));

function fire(id: number, outcome: string): TriggerFire {
  return { id, trigger_id: "trg-1", ts: "2026-12-03T13:00:00.000Z", outcome };
}

const HISTORY = [fire(3, "skipped-overlap"), fire(2, "skipped-overlap"), fire(1, "fired")];

/** The daemon's answer: the history restricted to the outcomes asked for. */
function daemon(history: TriggerFire[] = HISTORY) {
  fetchTriggerFires.mockImplementation((_id: string, outcomes: string[]) =>
    Promise.resolve(outcomes.length ? history.filter((f) => outcomes.includes(f.outcome)) : history),
  );
}

const noop = () => {};
const menu = () => screen.getByRole("button", { name: "Outcome" });
const count = () => screen.getByText("Fires").parentElement!.querySelector(".d-sec__count");
const shown = () => screen.getAllByTestId("fire-entry").map((r) => r.getAttribute("data-outcome"));

describe("FireHistory's Outcome filter (CORE-415)", () => {
  beforeEach(() => {
    fetchTriggerFires.mockReset();
    daemon();
  });

  it("lists the seven outcomes, with their words, and sums the choice up", async () => {
    const user = userEvent.setup();
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await screen.findByTestId("fire-history");
    expect(menu()).toHaveTextContent("All outcomes");
    expect(screen.getByTestId("fire-outcome-filter").closest(".d-sec__aside")).not.toBeNull();

    await user.click(menu());
    expect(screen.getAllByRole("option").map((o) => o.textContent?.replace("Only", ""))).toEqual([
      "Fired",
      "Skipped, overlap",
      "Skipped, suspended",
      "Guard skip",
      "Guard error",
      "Error",
      "Refused",
    ]);
    await user.click(screen.getByRole("option", { name: "Fired" }));
    expect(menu()).toHaveTextContent("Fired");
    await user.click(screen.getByRole("option", { name: "Error" }));
    expect(menu()).toHaveTextContent("2 outcomes");
  });

  it("asks the daemon for the outcomes ticked, in the menu's order, and counts the rows shown", async () => {
    const user = userEvent.setup();
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await screen.findByTestId("fire-history");
    expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", []);
    expect(count()).toHaveTextContent("3");

    await user.click(menu());
    await user.click(screen.getByRole("option", { name: "Skipped, overlap" }));
    await user.click(screen.getByRole("option", { name: "Fired" }));
    await waitFor(() => expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", ["fired", "skipped-overlap"]));

    await user.click(within(screen.getByRole("option", { name: "Fired" })).getByText("Only"));
    await waitFor(() => expect(shown()).toEqual(["fired"]));
    expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", ["fired"]);
    expect(count()).toHaveTextContent("1");
    expect(JSON.parse(localStorage.getItem(FIRE_OUTCOME_FILTER_STORAGE_KEY)!)).toEqual(["fired"]);
  });

  it("keeps the previous rows, greyed, until the daemon answers a new filter", async () => {
    const user = userEvent.setup();
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await screen.findByTestId("fire-history");
    let answer!: (fires: TriggerFire[]) => void;
    fetchTriggerFires.mockImplementation(() => new Promise((resolve) => (answer = resolve)));

    await user.click(menu());
    await user.click(screen.getByRole("option", { name: "Fired" }));
    expect(screen.getByTestId("fire-history")).toHaveAttribute("data-stale");
    expect(shown()).toHaveLength(3);
    expect(screen.queryByText("Loading…")).not.toBeInTheDocument();

    await act(async () => answer([fire(1, "fired")]));
    expect(screen.getByTestId("fire-history")).not.toHaveAttribute("data-stale");
    expect(shown()).toEqual(["fired"]);
  });

  it("says no fire matches the filter, and Clear filter brings every outcome back", async () => {
    const user = userEvent.setup();
    localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, JSON.stringify(["guard-error"]));
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    const empty = await screen.findByTestId("fire-history-filtered-empty");
    expect(empty).toHaveTextContent("No fire matches the filter");
    expect(screen.queryByTestId("fire-history-empty")).not.toBeInTheDocument();
    expect(count()).toHaveTextContent("0");

    await user.click(screen.getByRole("button", { name: "Clear filter" }));
    await waitFor(() => expect(shown()).toHaveLength(3));
    expect(menu()).toHaveTextContent("All outcomes");
    expect(localStorage.getItem(FIRE_OUTCOME_FILTER_STORAGE_KEY)).toBeNull();
  });

  it("keeps « No fire » for an empty history without a filter", async () => {
    daemon([]);
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    expect(await screen.findByTestId("fire-history-empty")).toHaveTextContent(/^No fire$/);
    expect(screen.queryByRole("button", { name: "Clear filter" })).not.toBeInTheDocument();
  });

  it("reads the stored choice again for another Trigger", async () => {
    localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, JSON.stringify(["error", "fired"]));
    const { rerender } = render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await waitFor(() => expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", ["fired", "error"]));
    expect(menu()).toHaveTextContent("2 outcomes");

    rerender(<FireHistory triggerId="trg-2" onSelectRun={noop} />);
    await waitFor(() => expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-2", ["fired", "error"]));
  });

  it.each([
    ["not JSON", "{oops"],
    ["not a list", JSON.stringify("fired")],
    ["unknown outcomes only", JSON.stringify(["nope"])],
  ])("ignores a stored value that is %s", async (_, raw) => {
    localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, raw);
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await screen.findByTestId("fire-history");
    expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", []);
    expect(menu()).toHaveTextContent("All outcomes");
  });

  it("drops the unknown outcomes of a stored value and keeps the known ones", async () => {
    localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, JSON.stringify(["nope", "fired"]));
    render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
    await waitFor(() => expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", ["fired"]));
  });

  it("still filters when the browser refuses to keep the choice", async () => {
    const user = userEvent.setup();
    const setItem = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    const own = vi.spyOn(localStorage, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    try {
      render(<FireHistory triggerId="trg-1" onSelectRun={noop} />);
      await screen.findByTestId("fire-history");
      await user.click(menu());
      await user.click(screen.getByRole("option", { name: "Fired" }));
      await waitFor(() => expect(shown()).toEqual(["fired"]));
      expect(menu()).toHaveTextContent("Fired");
    } finally {
      setItem.mockRestore();
      own.mockRestore();
      saveFireOutcomeFilter([]);
    }
  });

  it("reloads with the current filter on a live fire", async () => {
    localStorage.setItem(FIRE_OUTCOME_FILTER_STORAGE_KEY, JSON.stringify(["fired"]));
    const { rerender } = render(<FireHistory triggerId="trg-1" refreshKey={0} onSelectRun={noop} />);
    await waitFor(() => expect(shown()).toEqual(["fired"]));
    daemon([fire(4, "fired"), ...HISTORY]);

    rerender(<FireHistory triggerId="trg-1" refreshKey={1} onSelectRun={noop} />);
    await waitFor(() => expect(shown()).toEqual(["fired", "fired"]));
    expect(fetchTriggerFires).toHaveBeenCalledTimes(2);
    expect(fetchTriggerFires).toHaveBeenLastCalledWith("trg-1", ["fired"]);
    expect(screen.queryByText("Loading…")).not.toBeInTheDocument();
  });
});
