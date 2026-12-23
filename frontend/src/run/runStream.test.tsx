import { act, render, screen } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { RunState } from "../shared/generated/RunState";
import { later, settle, Status } from "../test/daemon";
import { settled } from "../test/hands";
import { aroundEachPart, daemon } from "../test/parts";
import { STREAM_OPEN_MARK, newTabId, useDaemonSocket } from "./store/useDaemonSocket";
import { usePresences } from "./store/presences";
import { useLiveRefresh } from "./store/useLiveRefresh";
import { useSelectedRun } from "./store/useSelectedRun";
import { disposeWaitingAlertSettings, setSoundEnabled } from "./store/waitingAlertSettings";

/** The one event stream of a tab, and what is read again on it (ADR-0083, ADR-0084). */
aroundEachPart({ "GET /runs/presences": { runs: [] } });

afterEach(() => (setSoundEnabled(false), disposeWaitingAlertSettings()));

let heard: string[];
/** The App: it holds the stream, says its state and keeps what it hears. */
function App({ run = null, listen = true }: { run?: string | null; listen?: boolean }) {
  const { status, subscribe } = useDaemonSocket();
  usePresences(run);
  useEffect(() => (listen ? subscribe((msg) => void heard.push(JSON.stringify(msg))) : undefined), [subscribe, listen]);
  return <p data-testid="status">{status}</p>;
}
const status = () => screen.getByTestId("status").textContent;
const streams = () => daemon.sockets.filter((s) => s.path.startsWith("/ws"));
const resync = '{"type":"resync"}';
const back = async (event: string, on: EventTarget = window) => {
  await act(async () => void on.dispatchEvent(new Event(event)));
  await settled();
};

it("opens one stream for the tab, named, and hands on what a page has to hear", async () => {
  heard = [];
  const mark = vi.spyOn(performance, "mark");
  const { rerender } = render(<App />);
  expect([status(), streams().length]).toEqual(["disconnected", 0]);
  await settled();
  render(<App listen={false} />);
  await settled();
  expect([streams().length, streams()[0].path.replace(/[0-9a-f]{8}-[0-9a-f-]{27}$/, "<uuid>"), mark.mock.calls, heard]).toEqual([1, "/ws?tab=<uuid>", [[STREAM_OPEN_MARK]], [resync]]);
  heard.length = 0;
  const types = [
    "ready", "heartbeat", "event", "pipeline_changed", "trigger_created", "trigger_fired", "trigger_updated", "trigger_deleted", "triggers_paused", "project_changed", "harness_catalogue_changed", "extensions_changed",
    "instance_settings_changed", "runner_capacity_changed", "pipeline_validation_changed", "pipeline_draft_changed", "pipeline_version_changed", "cost_prices_synced", "run_forgotten", "presence_arrived", "presence_left",
    "hosted_session_changed", "hosted_session_forgotten", "hosted_live_artifacts_changed", "extension_event", "support_agent_changed", "resync", "of_tomorrow", "toString",
  ];
  for (const type of types) await daemon.emit({ type, about: "x" });
  streams()[0].say("not json");
  streams()[0].print("bytes");
  const kept = heard.map((line) => JSON.parse(line));
  expect(kept.every((msg) => msg.about === "x")).toBe(true);
  expect(types.filter((type) => !kept.some((msg) => msg.type === type))).toEqual(["ready", "heartbeat", "cost_prices_synced", "run_forgotten", "of_tomorrow", "toString"]);
  heard.length = 0;
  rerender(<App listen={false} />);
  await daemon.emit({ type: "resync" });
  expect(heard).toEqual([]);
});

it("says to read everything again at each opening, on the way back to the tab and on the network's return", async () => {
  heard = [];
  const visible = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  render(<App run="r1" />);
  await settled();
  const shown = () => streams().map((s) => s.received);
  expect([status(), heard, shown()]).toEqual(["connected", [resync], [['{"type":"show_run","run_id":"r1"}']]]);
  heard.length = 0;
  visible.mockReturnValue("hidden");
  await back("visibilitychange", document);
  await back("online");
  expect(heard).toEqual([]);
  visible.mockReturnValue("visible");
  await back("visibilitychange", document);
  await back("online");
  expect(heard).toEqual([resync, resync]);
  // The beats of the daemon keep the stream, 15 s without one end it; then the tab names itself, and its Run, again.
  await settle(60_000);
  expect([status(), streams().length]).toEqual(["connected", 1]);
  heard.length = 0;
  daemon.mute = true;
  await settle(14_000);
  const before = status();
  daemon.down = true;
  await settle(1_500);
  await back("online");
  expect([before, status(), heard]).toEqual(["connected", "reconnecting", []]);
  await settle(120_000);
  expect(streams().length).toBe(1);
  [daemon.mute, daemon.down] = [false, false];
  await settle(60_000);
  expect([status(), heard, shown(), streams()[1].path === streams()[0].path]).toEqual(["connected", [resync], Array(2).fill(['{"type":"show_run","run_id":"r1"}']), true]);
});

it("a hidden tab gets its stream back only when shown again, or at once when this browser alerts (ADR-0100)", async () => {
  heard = [];
  const visible = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  render(<App />);
  await settled();
  /** The streams opened so far, once the tab is hidden and the daemon dropped the last one. */
  const dropped = async () => {
    visible.mockReturnValue("hidden");
    await back("visibilitychange", document);
    act(() => streams().at(-1)!.end());
    await settle(60_000);
    return [streams().length, status()];
  };
  expect(await dropped()).toEqual([1, "reconnecting"]);
  visible.mockReturnValue("visible");
  await back("visibilitychange", document);
  await settle(1_000);
  expect([streams().length, status()]).toEqual([2, "connected"]);
  setSoundEnabled(true);
  expect(await dropped()).toEqual([3, "connected"]);
  setSoundEnabled(false);
  expect(await dropped()).toEqual([3, "reconnecting"]);
});

it("tells the daemon once which Run the tab shows, and leaves with its last page", async () => {
  heard = [];
  const app = render(<App />);
  const review = render(<App listen={false} />);
  await settled();
  for (const run of ["r1", "r1", "r2", null]) app.rerender(<App run={run} />);
  expect(streams()[0].received).toEqual(['{"type":"show_run","run_id":"r1"}', '{"type":"show_run","run_id":"r2"}', '{"type":"show_run","run_id":null}']);
  app.unmount();
  await settled();
  expect([streams()[0].closedWith, status()]).toEqual([null, "connected"]);
  review.unmount();
  heard.length = 0;
  await back("visibilitychange", document);
  await back("online");
  await settle(60_000);
  expect([streams().length, streams()[0].closedWith, heard]).toEqual([1, 1000, []]);
  render(<App />);
  expect(status()).toBe("disconnected");
  await settled();
  expect([status(), streams().length]).toEqual(["connected", 2]);
});

it("names the tab without crypto.randomUUID too, on a page served over plain HTTP", () => {
  vi.stubGlobal("crypto", {});
  vi.mocked(Math.random).mockReturnValueOnce(0.25).mockReturnValueOnce(0.75);
  expect([newTabId(), newTabId()]).toEqual([`tab-${Date.now().toString(36)}-9`.replace(/9$/, (0.25 * 36 ** 8).toString(36)), `tab-${Date.now().toString(36)}-${(0.75 * 36 ** 8).toString(36)}`]);
});

it("a view reads again on the events it is about, in batches, and every 30 s; every second while the stream is away", async () => {
  const reads: string[] = [];
  function View({ on = true, pollMs = 1_000, name = "a" }: { on?: boolean; pollMs?: number | null; name?: string }) {
    useLiveRefresh(() => void reads.push(name), (msg) => msg.type === "event" && msg.event?.run_id === name, pollMs, on);
    return null;
  }
  const during = async (ms: number) => (await settle(ms), reads.splice(0).join(""));
  const event = (run_id: string) => daemon.emit({ type: "event", event: { run_id } });
  daemon.down = true;
  const { rerender } = render(<View />);
  const app = render(<App />);
  expect(await during(3_050)).toBe("aaa");
  rerender(<View pollMs={null} />);
  expect(await during(3_000)).toBe("");
  daemon.down = false;
  // Back: what happened meanwhile came with no event.
  await settle(60_000);
  expect(reads.splice(0)[0]).toBe("a");
  // The opening of the stream itself is behind: only the net is left.
  expect((await during(60_000)).length).toBe(2);
  rerender(<View name="b" />);
  for (const run of ["b", "b", "a", "b"]) await event(run);
  expect([await during(200), await during(300)]).toEqual(["", "b"]);
  await daemon.emit({ type: "resync" });
  expect(await during(500)).toBe("b");
  await event("b");
  rerender(<View name="b" on={false} />);
  await event("b");
  expect(await during(60_000)).toBe("");
  // Opened while the stream is there, a view that has just read asks nothing more.
  render(<View name="c" />);
  expect([await during(1_000), await during(30_000)]).toEqual(["", "c"]);
  app.unmount();
});

it("the Run open: read when chosen, on demand, and every 30 s while it lives", async () => {
  const drawn: ReturnType<typeof useSelectedRun>[] = [];
  const held = () => drawn.at(-1)!;
  /** Each Run the page got, once per change. */
  const runs = () => new Set(drawn.map(({ run }) => run).filter((run): run is RunState => run !== null)).size;
  function View() {
    drawn.push(useSelectedRun());
    return null;
  }
  const asked = () => daemon.asked(/^GET \/runs\/r/).length;
  const said = (run_id: string, status: string, cost = 1) => daemon.on(`GET /runs/${run_id}`, { run_id, status, cost });
  said("r1", "running");
  render(<View />);
  await act(() => held().refresh());
  expect(asked()).toBe(0);
  act(() => held().select("r1"));
  await settled();
  // The same answer again is the same Run: nothing is drawn again.
  await settle(30_000);
  expect([asked(), runs()]).toEqual([2, 1]);
  said("r1", "running", 2);
  await settle(30_000);
  expect([asked(), runs(), held().run]).toEqual([3, 2, { run_id: "r1", status: "running", cost: 2 }]);
  daemon.on("GET /runs/r1", new Status(500));
  await settle(30_000);
  expect([asked(), held().run?.run_id]).toEqual([4, "r1"]);
  // A late answer for a Run left since is dropped.
  const slow = later({ run_id: "r1", status: "running", cost: 3 });
  daemon.on("GET /runs/r1", slow.answer);
  act(() => void held().refresh());
  said("r2", "completed");
  act(() => held().select("r2"));
  await settled();
  slow.release();
  await settled();
  expect(held().run?.run_id).toBe("r2");
  const before = asked();
  await settle(90_000);
  expect(asked()).toBe(before);
  const late = later({ run_id: "r1", status: "running" });
  daemon.on("GET /runs/r1", late.answer);
  act(() => held().select("r1"));
  act(() => held().select(null));
  late.release();
  await settled();
  expect(held().run).toBeNull();
  daemon.on("GET /runs/r3", new Status(404));
  act(() => held().select("r3"));
  await settled();
  expect(held().run).toBeNull();
});
