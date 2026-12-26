/** What the lists and the canvas keep for the whole page: the rows ticked, the grid, the last repositories. */
import { afterEach, expect, it, vi } from "vitest";
import { loadWiringGridFeedback, loadWiringGridSize } from "../lib/uiPrefs";
import { fakeDaemon, Status } from "../test/daemon";
import { useRecentReposStore } from "./recentReposStore";
import { type SelectTab, useSelectionStore } from "./selectionStore";
import { useWiringStore } from "./wiringStore";

afterEach(() => {
  for (const store of [useSelectionStore, useWiringStore, useRecentReposStore]) store.setState(store.getInitialState() as never, true);
  localStorage.clear();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("rows are ticked one by one, by a range, by a group or all at once, each tab on its own", () => {
  const store = useSelectionStore.getState;
  const { toggle, selectRange, selectVisible, selectGroup, deselect, clear, clearAll } = store();
  const ROWS = ["a", "b", "c", "d", "e"];
  /** The rows of each tab, then the row a range starts from. */
  const kept = () => (["runs", "triggers", "library"] as SelectTab[]).map((tab) => `${store()[tab].join("")}<${store().anchor[tab] === null ? "" : store().anchor[tab]}`).join(" ");
  const steps: [string, () => void, string][] = [
    ["a range with nothing to start from is a tick", () => selectRange("runs", "b", ROWS), "b<b < <"],
    ["it goes on down from there", () => selectRange("runs", "d", ROWS), "bcd<b < <"],
    ["and up, from the same row", () => selectRange("runs", "a", ROWS), "bcda<b < <"],
    ["a tick again takes the row away, and a range starts from it", () => toggle("runs", "a"), "bcd<a < <"],
    ["from the first row", () => selectRange("runs", "b", ROWS), "bcda<a < <"],
    ["the other tabs have their own rows", () => (toggle("triggers", "t"), toggle("library", "l")), "bcda<a t<t l<l"],
    ["a row the list no longer shows cannot start a range", () => selectRange("runs", "e", ["d", "e"]), "bcdae<e t<t l<l"],
    ["some rows go", () => deselect("runs", ["a", "c", "zz"]), "bde<e t<t l<l"],
    ["a group with a row missing is taken whole", () => selectGroup("runs", ["a", "b"]), "bdea<e t<t l<l"],
    ["taken already, it goes, and it alone", () => selectGroup("runs", ["a", "b"]), "de<e t<t l<l"],
    ["an empty group changes nothing", () => selectGroup("runs", []), "de<e t<t l<l"],
    ["all that is shown, and the last one starts a range", () => selectVisible("runs", ["c", "d"]), "dec<d t<t l<l"],
    ["a list that shows nothing", () => selectVisible("runs", []), "dec<d t<t l<l"],
    ["one tab emptied", () => clear("runs"), "< t<t l<l"],
    ["ticked again", () => toggle("runs", "a"), "a<a t<t l<l"],
    ["all of them", () => clearAll(), "< < <"],
  ];
  expect(kept()).toBe("< < <");
  const got = steps.map(([what, act]) => (act(), [what, kept()]));
  expect(got).toEqual(steps.map(([what, , then]) => [what, then]));
});

it("the grid of the canvas is kept by this browser, the wire being drawn is not", () => {
  const { gridFeedback, defaultGridSize, wiring, origin, ...set } = useWiringStore.getState();
  expect([gridFeedback, defaultGridSize, wiring, origin]).toEqual(["dots", "M", false, { x: 0, y: 0 }]);
  set.setWiring(true);
  set.setOrigin({ x: 12, y: 30 });
  set.setGridFeedback("lines");
  set.setDefaultGridSize("L");
  const now = useWiringStore.getState();
  expect([now.wiring, now.origin, now.gridFeedback, now.defaultGridSize]).toEqual([true, { x: 12, y: 30 }, "lines", "L"]);
  expect([loadWiringGridFeedback(), loadWiringGridSize()]).toEqual(["lines", "L"]);
});

it("the last repositories stay when the daemon does not answer", async () => {
  const daemon = fakeDaemon({ "GET /repos/recent": ["/srv/a", "/srv/b"] });
  const { refresh } = useRecentReposStore.getState();
  expect(useRecentReposStore.getState().recentRepos).toEqual([]);
  await refresh();
  daemon.on("GET /repos/recent", new Status(500));
  await refresh();
  expect(useRecentReposStore.getState().recentRepos).toEqual(["/srv/a", "/srv/b"]);
  expect(daemon.unknown).toEqual([]);
});
