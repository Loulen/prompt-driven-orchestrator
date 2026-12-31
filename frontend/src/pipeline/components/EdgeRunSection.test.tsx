import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { EdgeBranches } from "../../shared/generated/EdgeBranches";
import type { LapBranch } from "../../shared/generated/LapBranch";
import type { BranchesRead } from "../../run/store/useRunBranches";
import { EdgeRunSection } from "./EdgeRunSection";

const lap = (n: number | null, extra: Partial<LapBranch> = {}): LapBranch => ({
  lap: n,
  outcome: "not_taken",
  forced: false,
  read: [{ field: "verdict", value: "FAIL" }],
  reason: null,
  ...extra,
});

const branch = (laps: LapBranch[], waits_for: string[] = []): EdgeBranches => ({
  source_node: "tester",
  source_ports: ["review"],
  target_node: "ship",
  target_port: "review",
  laps,
  waits_for,
});

const nameOf = (id: string) => id[0].toUpperCase() + id.slice(1);
const show = (b: EdgeBranches | null, read: Partial<BranchesRead> = {}) =>
  render(<EdgeRunSection branch={b} read={{ branches: b && { edges: [b] }, failed: false, retry: () => {}, ...read }} nameOf={nameOf} />);
const lines = () => screen.getAllByRole("term").map((t) => `${t.textContent}: ${t.nextElementSibling?.textContent}`);

describe("EdgeRunSection", () => {
  it("says each lap, the latest first, with the value read", () => {
    show(branch([lap(2, { outcome: "taken", read: [{ field: "verdict", value: "PASS" }] }), lap(1)]));
    expect(screen.getByText("In this run")).toBeInTheDocument();
    expect(lines()).toEqual(["Lap 2, latest: takenverdict = PASS", "Lap 1: not takenverdict = FAIL"]);
  });

  it("is one line without a number out of a loop", () => {
    show(branch([lap(null, { outcome: "taken", read: [] })]));
    expect(lines()).toEqual(["Branch: taken"]);
  });

  it("folds the laps before the last five behind a button", () => {
    show(branch([9, 8, 7, 6, 5, 4, 3, 2, 1].map((n) => lap(n))));
    expect(lines()).toHaveLength(5);
    fireEvent.click(screen.getByRole("button", { name: "Show 4 earlier laps" }));
    expect(lines()).toHaveLength(9);
    expect(screen.queryByTestId("edge-run-earlier")).toBeNull();
  });

  it("says a forced route, and who its target waits for", () => {
    show(branch([lap(5, { outcome: "taken", forced: true })], ["docs"]));
    expect(lines()).toEqual(["Lap 5, latest: taken, forcedverdict = FAIL"]);
    expect(screen.getByTestId("edge-run-wait")).toHaveTextContent("Taken, Ship waits for Docs");
  });

  it("says a lap not judged yet, and one that can no longer be", () => {
    show(branch([lap(2, { outcome: "pending", read: [] }), lap(1, { outcome: "unknown", read: [], reason: "missing_output" })]));
    expect(lines()).toEqual(["Lap 2, latest: not judged yet", "Lap 1: cannot be judgedits output is gone"]);
  });

  it("says it is loading before the daemon answered, never that a lap is not judged", () => {
    show(null);
    expect(screen.getByRole("status")).toHaveTextContent("Loading branches");
    expect(screen.queryByText(/judged/)).toBeNull();
  });

  it("says that the branches could not be read, and reads them again", () => {
    const retry = vi.fn();
    show(null, { failed: true, retry });
    expect(screen.getByRole("status")).toHaveTextContent("Branches unavailable");
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(retry).toHaveBeenCalledOnce();
  });

  it("keeps the last answer when a later reading failed", () => {
    show(branch([lap(1)]), { failed: true });
    expect(lines()).toEqual(["Lap 1, latest: not takenverdict = FAIL"]);
  });

  it("says that the run does not have an edge drawn since", () => {
    show(null, { branches: { edges: [] } });
    expect(screen.getByRole("status")).toHaveTextContent("Not an edge of this run");
  });
});
