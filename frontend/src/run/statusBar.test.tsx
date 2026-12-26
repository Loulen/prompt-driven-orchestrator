import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import StatusBar from "../app/StatusBar";
import type { DaemonStatus } from "../platform/model/daemon";
import type { DiskHealth } from "../shared/generated/DiskHealth";
import type { RunFootprint } from "../shared/generated/RunFootprint";
import type { RunnerCapacity } from "../shared/generated/RunnerCapacity";
import type { RunnerDiskHealth } from "../shared/generated/RunnerDiskHealth";
import Toaster from "../shared/ui/Toaster";
import { at } from "../test/clock";
import { settle, Status } from "../test/daemon";
import { hint, key, press, settled } from "../test/hands";
import { aroundEachPart, daemon, toasts } from "../test/parts";
import { serve } from "../test/runsList";
import { seen } from "../test/seen";
import { diskHealthAppBanner } from "./components/diskHealthAppBanner";
import { resetDiskHealth, useDiskHealth } from "./store/diskHealth";

/** What the shell says of the places and of the disk of the Runs: the status bar, and the banner of a disk almost full. */
aroundEachPart({ "GET /sessions/support": { session: null }, "GET /disk/health": () => disk });
let disk: DiskHealth | null = null;
afterEach(resetDiskHealth);

function Shell({ sessions }: { sessions: Partial<DaemonStatus> }) {
  return (
    <>
      <header>{diskHealthAppBanner(useDiskHealth())}</header>
      <StatusBar status="connected" sessions={{ live: 0, cap: 3, ...sessions } as DaemonStatus} update={null} onOpenVersion={() => {}} />
      <Toaster />
    </>
  );
}
let rerender: (ui: React.ReactElement) => void;
async function show(sessions: Partial<DaemonStatus> = {}) {
  ({ rerender } = render(<Shell sessions={sessions} />));
  await settled();
}
const update = async (sessions: Partial<DaemonStatus>) => (rerender(<Shell sessions={sessions} />), settled());

/** What the item says, in the bar and to a screen reader, and whether it warns. */
const item = (testId: string) => {
  const el = screen.getByTestId(testId);
  return [seen(el).join(), el.getAttribute("aria-label"), el.dataset.full ?? el.dataset.nearCap ?? el.dataset.level];
};
/** What the hover, or the focus, of the gauge opens. */
async function detail(gesture: "pointer" | "focus" = "pointer") {
  const gauge = screen.getByTestId("capacity-gauge");
  if (gesture === "focus") fireEvent.focus(gauge);
  else for (const move of [fireEvent.pointerEnter, fireEvent.pointerMove]) move(gauge);
  await settle(400);
  const said = [seen(screen.getByTestId("capacity-detail")).join(), ...screen.queryAllByTestId("capacity-runner").map((line) => line.dataset.tone)];
  if (gesture === "focus") fireEvent.blur(gauge);
  else fireEvent.pointerLeave(gauge);
  await settle(400);
  expect(screen.queryByTestId("capacity-detail")).toBeNull();
  return said;
}

it("counts the sessions of the machine, amber from one place before the last", async () => {
  await show({ live: 8, cap: 10 });
  expect(item("session-counter")).toEqual(["<bot> 8/10", "8 / 10 sessions", "false"]);
  expect(await hint(screen.getByTestId("session-counter"))).toEqual(["SessionsOn the daemon's machine; manager sessions and provided Runners excluded"]);
  const warns: Record<string, unknown> = {};
  for (const [live, cap] of [[9, 10], [10, 10], [11, 10], [0, 0]]) {
    await update({ live, cap });
    warns[`${live} of ${cap}`] = item("session-counter")[2];
  }
  expect(warns).toEqual({ "9 of 10": "true", "10 of 10": "true", "11 of 10": "true", "0 of 0": "false" });
});

const places = (over: Partial<RunnerCapacity> = {}): RunnerCapacity => ({
  busy: 7, places: 23, waiting: 0, lost: 0,
  runners: [
    { name: "east-1", state: "Connected", tone: "done", busy: 2, places: 10 },
    { name: "Embedded", state: "Takes no Run", tone: "skipped", busy: 0, places: null },
    { name: "east-3", state: "Lost", tone: "failed", busy: 1, places: null },
    { name: "east-4", state: "Connected", tone: "done", busy: 0, places: 10 },
  ],
  ...over,
});

it("with Runners, says the Runs on their places instead: amber once full, the lost ones and the Runs that wait", async () => {
  await show({ live: 1, cap: 3, capacity: places() });
  expect(screen.queryByTestId("session-counter")).toBeNull();
  const cases: Record<string, Partial<RunnerCapacity>> = {
    "free places": {},
    "one place left": { busy: 22 },
    "full": { busy: 23 },
    "past its places, a Runner leaving": { busy: 12, places: 10 },
    "a Runner lost, two Runs waiting": { lost: 1, waiting: 2 },
    "two Runners lost, a Run waiting": { lost: 2, waiting: 1 },
  };
  const said: Record<string, unknown> = {};
  for (const [name, over] of Object.entries(cases)) {
    await update({ live: 1, cap: 3, capacity: places(over) });
    said[name] = item("capacity-gauge");
  }
  expect(said).toEqual({
    "free places": ["<server> 7/23", "Capacity: 7 of 23 places taken", "false"],
    "one place left": ["<server> 22/23", "Capacity: 22 of 23 places taken", "false"],
    "full": ["<server> 23/23", "Capacity: 23 of 23 places taken", "true"],
    "past its places, a Runner leaving": ["<server> 12/10", "Capacity: 12 of 10 places taken", "true"],
    "a Runner lost, two Runs waiting": ["<server> 7/23 · 1 lost · 2 waiting", "Capacity: 7 of 23 places taken, 1 Runner lost, 2 Runs waiting", "false"],
    "two Runners lost, a Run waiting": ["<server> 7/23 · 2 lost · 1 waiting", "Capacity: 7 of 23 places taken, 2 Runners lost, 1 Run waiting", "false"],
  });
  // Its figures move all day long: they are not said aloud each time.
  expect(screen.getByTestId("capacity-gauge").getAttribute("aria-live")).toBeNull();
  // Red, then amber.
  expect(["capacity-lost", "capacity-waiting-count"].map((id) => screen.getByTestId(id).className)).toEqual(["sh-sb__cap-lost", "sh-sb__cap-wait"]);
  await update({ live: 1, cap: 3 });
  expect([screen.queryByTestId("capacity-gauge"), item("session-counter")[0]]).toEqual([null, "<bot> 1/3"]);
});

it("details each Runner, the Runs that wait and the daemon's machine, on hover and to the keyboard", async () => {
  await show({ live: 3, cap: 3, capacity: places() });
  expect(await detail()).toEqual(["Capacity 7/23 Runs east-1 Connected 2/10 Embedded Takes no Run — east-3 Lost 1/— east-4 Connected 0/10 Daemon machine: 3/3 sessions", "done", "skipped", "failed", "done"]);
  expect(screen.getByTestId("capacity-gauge")).toHaveProperty("tabIndex", 0);
  await update({ live: 3, cap: 3, capacity: places({ runners: [], waiting: 1 }) });
  expect(await detail("focus")).toEqual(["Capacity 7/23 Runs 1 Run waiting for a place Daemon machine: 3/3 sessions"]);
  await update({ live: 3, cap: 3, capacity: places({ runners: [], waiting: 2, waiting_note: "only the embedded Runner can carry them" }) });
  expect(await detail()).toEqual(["Capacity 7/23 Runs 2 Runs waiting for a place (only the embedded Runner can carry them) Daemon machine: 3/3 sessions"]);
});

it("leads where the provider of the Runners says: a page of an extension in the app, a link in a new tab", async () => {
  daemon.on("GET /ext", serve([["settings/page", "settings", "runners", "Runners"], ["topbar/end", "page", "fleet", "Fleet"]], {}));
  await show({ capacity: places() });
  const cases = { "a settings page": "#/ext/demo/settings/page", "a page": "#/ext/demo/topbar/end/east", "a page there is not": "#/ext/demo/topbar/start", "of nobody": "#/ext/other/settings/page", "a run": "#/runs/r1", "a pipeline": "#/pipelines/ship", "outside": "https://example.org/runners" };
  const said: Record<string, unknown> = {};
  for (const [name, link] of Object.entries(cases)) {
    await update({ capacity: places({ link, runners: [] }) });
    const gauge = screen.getByTestId("capacity-gauge");
    history.replaceState(null, "", "/");
    // Whether the page took the click over from the browser, and where it went.
    const taken = [{}, { ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { button: 1 }].map((click) => {
      let app = false;
      const watch = (e: Event) => ((app = e.defaultPrevented), e.preventDefault());
      window.addEventListener("click", watch, { once: true });
      fireEvent.click(gauge, click);
      return app;
    });
    await settled();
    said[name] = [(await detail())[0]!.split("sessions ")[1], gauge.getAttribute("href"), gauge.getAttribute("target"), gauge.getAttribute("rel"), taken, location.hash];
  }
  history.replaceState(null, "", "/");
  expect(said).toEqual({
    "a settings page": ["Click: Settings › Runners", "#/ext/demo/settings/page", null, null, [true, false, false, false, false], "#/ext/demo/settings/page"],
    "a page": ["Click: Fleet", "#/ext/demo/topbar/end/east", null, null, [true, false, false, false, false], "#/ext/demo/topbar/end/east"],
    "a page there is not": ["Click: open the link", "#/ext/demo/topbar/start", null, null, [true, false, false, false, false], "#/ext/demo/topbar/start"],
    "of nobody": ["Click: open the link", "#/ext/other/settings/page", null, null, [true, false, false, false, false], "#/ext/other/settings/page"],
    "a run": ["Click: open the link", "#/runs/r1", null, null, [true, false, false, false, false], "#/runs/r1"],
    "a pipeline": ["Click: open the link", "#/pipelines/ship", null, null, [true, false, false, false, false], "#/pipelines/ship"],
    "outside": ["Click: open the link", "https://example.org/runners", "_blank", "noopener noreferrer", [false, false, false, false, false], ""],
  });
});

const GB = 1024 ** 3;
const footprint = (id: string, repo: string, gb: number, over: Partial<RunFootprint> = {}): RunFootprint => ({
  run_id: `20261201-${id}`, pipeline_name: "ship", status: "completed", effective_repo: repo && `/repos/${repo}`, footprint_bytes: gb * GB, build_cache_bytes: (gb - 2) * GB, ...over,
});
const RUNS = [footprint("a41c2e7", "shop", 50), footprint("5be19f0", "shop/", 37, { status: "awaiting_user" }), footprint("0c3d8aa", "", 22), footprint("77aa012", "small", 3)];
const filled = (used_pct: number, mount = "/home") => ({
  mount, total_bytes: 300 * GB, available_bytes: Math.round(3 * (100 - used_pct)) * GB, used_pct, level: used_pct >= 90 ? "critical" : used_pct >= 80 ? "warn" : "ok",
}) as const;
/** The disk of the daemon as an administrator reads it. */
const full = (used_pct: number, over: Partial<DiskHealth> = {}): DiskHealth => ({
  level: filled(used_pct).level, thresholds: { warn_pct: 80, critical_pct: 90 }, filesystems: [filled(used_pct)], runs: RUNS, measured_at: at("09:58"), ...over,
});
const banner = () => seen(document.querySelector("header")!, { titles: true });
const read = async (next: DiskHealth | Status) => ((disk = next as DiskHealth), await settle(60_000), settled());
const reads = () => daemon.asked(/disk/).length;

it("the disk of the Runs, to an administrator: nothing while it is well, a mark then a banner as it fills, a word once it is back", async () => {
  disk = full(79.4);
  await show();
  expect([banner(), screen.queryByTestId("disk-indicator"), reads()]).toEqual([[], null, 1]);
  await read(full(84.4));
  expect([banner(), item("disk-indicator"), screen.getByTestId("disk-indicator").className]).toEqual([
    [],
    ["[<hard-drive>84%]", "Disk 84 % used, 47 GB free on /home: show the largest runs", "warn"],
    "sh-sb__item text-st-await",
  ]);
  await read(full(94.2));
  expect([banner(), item("disk-indicator"), screen.getByTestId("disk-indicator").className]).toEqual([
    [
      "<hard-drive> Disk almost full 17 GB free on /home · 94 % used. New runs may fail to build. Largest: [<circle-check: Completed>shop50 GB] [<circle-question-mark: Awaiting you>shop37 GB] [<circle-check: Completed>no repository22 GB]‹17 GB free on /home · 94 % used. New runs may fail to build.›",
    ],
    ["[<hard-drive>94%]", "Disk 94 % used, 17 GB free on /home: show the largest runs", "critical"],
    "sh-sb__item text-st-failed",
  ]);
  expect(await hint(screen.getByTestId("disk-indicator"))).toEqual(["Disk 94 % used17 GB free on /home"]);
  expect(within(screen.getByRole("alert")).getByText("Disk almost full")).toBeVisible();
  expect(await hint(screen.getByRole("button", { name: /^shop 50/ }))).toEqual(["ship · shop50 GB, of which 48 GB build caches · Completed"]);
  // The banner stays when a Run is opened from it, and nothing dismisses it.
  await press(/^no repository/);
  expect([location.hash, banner().length]).toEqual(["#/runs/20261201-0c3d8aa", 1]);
  await read(new Status(500));
  expect(item("disk-indicator")[0]).toEqual("[<hard-drive>94%]");
  expect(toasts()).toEqual([]);
  await read(full(86.7));
  expect([banner(), toasts(), reads()]).toEqual([[], ["<circle-check> Disk back under 90 % · 40 GB free [<x> Dismiss]"], 5]);
  await read(full(86.7));
  expect(toasts()).toEqual([]);
});

it("the disk is read as long as one place shows it, every minute, not in a hidden tab", async () => {
  disk = full(94.2);
  const Mark = () => <p>{useDiskHealth()?.level}</p>;
  const { unmount } = render(<Mark />);
  await settled();
  const steps = [reads()];
  const hidden = vi.spyOn(document, "visibilityState", "get");
  for (const state of ["visible", "hidden", "visible"] as const) {
    hidden.mockReturnValue(state);
    document.dispatchEvent(new Event("visibilitychange"));
    await settle(60_000);
    steps.push(reads());
  }
  unmount();
  await settle(180_000);
  expect([...steps, reads()]).toEqual([1, 3, 3, 5, 5]);
});

it("the mark of the disk opens its detail: the measure, the space left, the largest Runs", async () => {
  disk = full(94.2);
  await show();
  const mark = screen.getByTestId("disk-indicator");
  const popover = () => screen.queryByRole("dialog", { name: "Disk of the runs" });
  fireEvent.click(mark);
  await settled();
  const meter = () => ((el) => [el.getAttribute("aria-label"), el.getAttribute("aria-valuemin"), el.getAttribute("aria-valuenow"), el.getAttribute("aria-valuemax"), (el.firstElementChild as HTMLElement).getAttribute("style")])(screen.getByRole("meter"));
  expect([seen(popover()!), meter(), mark.getAttribute("aria-expanded")]).toEqual([
    [
      "<circle-x: Critical> Disk of the runs · /home measured 2 min ago",
      "17 GB free of 300 GB · 94 % used · critical at 90 %",
      "Largest runs",
      "[<circle-check: Completed> shop a41c2e7 ship · 48 GB build caches 50 GB]",
      "[<circle-question-mark: Awaiting you> shop 5be19f0 ship · 35 GB build caches 37 GB]",
      "[<circle-check: Completed> no repository 0c3d8aa ship · 20 GB build caches 22 GB]",
      "Caches are purged when a run ends. pdo disk lists every run.",
    ],
    ["Disk used", "0", "94.2", "100", "width: 94.2%; background: var(--color-st-failed);"],
    "true",
  ]);
  // Its track is not of the colour of the panel: the part left would not show.
  expect(screen.getByRole("meter").className).toContain("bg-line-strong");
  await key({ key: "Escape" });
  await settled();
  expect([popover(), mark.getAttribute("aria-expanded")]).toEqual([null, "false"]);
  fireEvent.click(mark);
  await settled();
  fireEvent.click(within(popover()!).getByTestId("disk-indicator-run-20261201-5be19f0"));
  await settled();
  expect([popover(), location.hash]).toEqual([null, "#/runs/20261201-5be19f0"]);
  await read(full(101, { runs: [], measured_at: null }));
  fireEvent.click(screen.getByTestId("disk-indicator"));
  await settled();
  expect([seen(popover()!), meter()[4], banner()]).toEqual([
    ["<circle-x: Critical> Disk of the runs · /home", "0 B free of 300 GB · 101 % used · critical at 90 %", "Caches are purged when a run ends. pdo disk lists every run."],
    "width: 100%; background: var(--color-st-failed);",
    ["<hard-drive> Disk almost full 0 B free on /home · 101 % used. New runs may fail to build.‹0 B free on /home · 101 % used. New runs may fail to build.›"],
  ]);
  await read(full(81, { runs: [] }));
  expect([seen(popover()!), meter()[4]]).toEqual([
    [
      "<circle-question-mark: Warning> Disk of the runs · /home measured 4 min ago",
      "57 GB free of 300 GB · 81 % used · critical at 90 %",
      "Caches are purged when a run ends. pdo disk lists every run.",
    ],
    "width: 81%; background: var(--color-st-await);",
  ]);
});

it("names the Runner whose disk is the fullest, with its own Runs (CORE-397)", async () => {
  const runner = (name: string, used_pct: number, runs: RunFootprint[]): RunnerDiskHealth => ({
    runner: name, embedded: name === "embedded", lost: false, level: filled(used_pct).level, filesystems: [filled(10, "/tmp"), filled(used_pct, name === "embedded" ? "/home" : "/data")], runs, measured_at: at("09:30"), age_secs: 3,
  });
  disk = full(40, { level: "critical", runners: [runner("embedded", 40, RUNS), runner("east-1", 95, [RUNS[3]]), runner("east-2", 93, RUNS)] });
  await show();
  expect([banner(), item("disk-indicator")]).toEqual([
    [
      "<hard-drive> Disk almost full 15 GB free on /data on Runner east-1 · 95 % used. New runs may fail to build. Largest: [<circle-check: Completed>small3.0 GB]‹15 GB free on /data on Runner east-1 · 95 % used. New runs may fail to build.›",
    ],
    ["[<hard-drive>95%]", "Disk 95 % used, 15 GB free on /data on Runner east-1: show the largest runs", "critical"],
  ]);
  fireEvent.click(screen.getByTestId("disk-indicator"));
  await settled();
  expect(seen(screen.getByRole("dialog"))).toEqual([
    "<circle-x: Critical> Disk of the runs · /data on Runner east-1 measured 30 min ago",
    "15 GB free of 300 GB · 95 % used · critical at 90 %",
    "Largest runs",
    "[<circle-check: Completed> small 77aa012 ship · 1.0 GB build caches 3.0 GB]",
    "Caches are purged when a run ends. pdo disk lists every run.",
  ]);
  await read(full(95, { runners: [runner("embedded", 95, []), runner("east-1", 95, RUNS)] }));
  expect(banner()).toEqual(["<hard-drive> Disk almost full 15 GB free on /home · 95 % used. New runs may fail to build.‹15 GB free on /home · 95 % used. New runs may fail to build.›"]);
});

it("tells anyone else that the disk is almost full, without a figure nor a Run", async () => {
  const member = (level: DiskHealth["level"]): DiskHealth => ({ level, thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null });
  disk = member("warn");
  await show();
  expect(banner()).toEqual([]);
  await read(member("critical"));
  expect([banner(), screen.queryByTestId("disk-indicator"), screen.getByRole("alert").style.getPropertyValue("--st")]).toEqual([
    ["<hard-drive> Disk almost full Runs may fail to build. Contact an administrator of this PDO.‹Runs may fail to build. Contact an administrator of this PDO.›"],
    null,
    "var(--color-st-failed)",
  ]);
  await read(member("ok"));
  expect([banner(), toasts()]).toEqual([[], ["<circle-check> Disk back under 90 % [<x> Dismiss]"]]);
});

it("reads the disk once a minute, not from a hidden tab, at once when it comes back, no more once closed", async () => {
  const visible = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const turn = (state: "visible" | "hidden") => act(async () => (visible.mockReturnValue(state), void document.dispatchEvent(new Event("visibilitychange"))));
  disk = full(50);
  await show();
  const seenReads = [reads()];
  const after = async (ms: number) => (await settle(ms), seenReads.push(reads()));
  await after(59_000);
  await after(1_000);
  await turn("hidden");
  await after(120_000);
  await turn("visible");
  await after(0);
  cleanup();
  await turn("visible");
  await after(120_000);
  expect(seenReads).toEqual([1, 1, 2, 2, 3, 3]);
});
