import { describe, expect, it } from "vitest";
import type { RunListEntry } from "../../shared/generated/RunListEntry";
import { archiveOfSelection, archiveRoots, liveChildrenReason } from "./archiveRoots";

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

describe("what « Archive N » takes of a selection", () => {
  const pick = (ids: string[], opts?: Parameters<typeof archiveOfSelection>[2]) =>
    archiveOfSelection(RUNS, RUNS.filter((r) => ids.includes(r.run_id)), opts);

  it.each<[string, string[], string[], number, string | undefined]>([
    ["the finished ones, halted included", ["solo", "epic"], ["epic", "solo"], 5, "Includes 3 child runs"],
    ["a parent and its children ticked together: one request, all counted", ["epic", "done", "broken", "grand"], ["epic"], 4, undefined],
    ["not the live one", ["solo", "live"], ["solo"], 1, "Leaves 1 live run"],
    ["not the parent of a live one, its finished child for itself", ["busy", "over", "live"], ["over"], 1, "Leaves 1 live run, 1 run with a live child run"],
    ["what it includes and what it leaves", ["done", "live"], ["done"], 2, "Includes 1 child run. Leaves 1 live run"],
  ])("%s", (_, ids, roots, count, note) => {
    const got = pick(ids);
    expect([got.roots.map((r) => r.id), got.count, got.note, got.nothing]).toEqual([roots, count, note, undefined]);
  });

  it("skips a Run the caller may not archive, and one on its way out", () => {
    const whyNot = (id: string) => (id === "solo" ? "Ask an administrator." : undefined);
    expect(pick(["solo", "over"], { whyNot })).toMatchObject({ count: 1, note: undefined });
    expect(pick(["epic"], { waiting: new Set(["grand"]) }).count).toBe(3);
    expect(pick(["solo", "over"], { waiting: new Set(["solo"]) }).roots.map((r) => r.id)).toEqual(["over"]);
  });

  it.each<[string, string[], string]>([
    ["live ones alone", ["live"], "Nothing to archive: 1 live run"],
    ["a live child", ["busy", "live"], "Nothing to archive: 1 live run, 1 run with a live child run"],
    ["archived ones", ["gone"], "Nothing to archive: 1 archived run"],
    ["none the list shows", [], "Nothing to archive"],
  ])("says why there is nothing to take: %s", (_, ids, nothing) => {
    expect(pick(ids)).toEqual({ roots: [], count: 0, nothing });
  });

  it("says the refusal when the rights leave nothing", () => {
    const whyNot = (id: string) => (id === "over" ? undefined : `No right on ${id}.`);
    expect(pick(["solo", "gone"], { whyNot }).nothing).toBe("No right on solo.");
    expect(pick(["live"], { whyNot }).nothing).toBe("No right on live.");
  });
});
