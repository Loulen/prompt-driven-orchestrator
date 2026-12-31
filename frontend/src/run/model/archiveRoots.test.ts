import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { archiveRoots, liveChildrenReason } from "./archiveRoots";

const run = (run_id: string, status: string, parent_run_id?: string) =>
  ({ run_id, status, parent_run_id, name: run_id.toUpperCase(), pipeline_name: "p", stalled: false }) as RunListEntry;

const RUNS = [
  run("epic", "completed"),
  run("done", "completed", "epic"),
  run("broken", "failed", "epic"),
  run("grand", "skipped", "done"),
  run("solo", "halted"),
  run("busy", "completed"),
  run("live", "running", "busy"),
  run("over", "completed", "busy"),
  run("gone", "archived"),
];

describe("what an archive takes", () => {
  it.each<[string, string[], [string, string[]][]]>([
    ["a Run alone", ["solo"], [["solo", ["solo"]]]],
    ["a parent, with its finished descendants, failed ones included", ["epic"], [["epic", ["epic", "done", "grand", "broken"]]]],
    ["a child for itself, with its own", ["done"], [["done", ["done", "grand"]]]],
    ["a parent and its descendants chosen together: one request", ["grand", "epic", "done"], [["epic", ["epic", "done", "grand", "broken"]]]],
    ["several, in the list's order", ["solo", "epic"], [["epic", ["epic", "done", "grand", "broken"]], ["solo", ["solo"]]]],
    ["never a live descendant", ["busy"], [["busy", ["busy", "over"]]]],
    ["nothing archived already, nor gone from the list", ["gone", "forgotten"], []],
  ])("%s", (_, chosen, expected) => {
    expect(archiveRoots(RUNS, chosen).map((r) => [r.id, r.family])).toEqual(expected);
  });

  it("names a Run by its name, else its id", () => {
    expect(archiveRoots([run("a", "completed")], ["a"])[0].label).toBe("A");
    expect(archiveRoots([{ ...run("a", "completed"), name: undefined }], ["a"])[0].label).toBe("a");
  });
});

it("says how many child Runs are still live", () => {
  expect(liveChildrenReason(0)).toBeUndefined();
  expect(liveChildrenReason(1)).toBe("1 child run still running");
  expect(liveChildrenReason(2)).toBe("2 child runs still running");
});
