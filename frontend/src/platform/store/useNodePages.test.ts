import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ListedPageMount } from "../api/pages";
import type { WsMessage } from "../../run/model/liveStream";
import { REFRESH_WINDOW_MS } from "../../shared/lib/trailingWindow";

const listeners = vi.hoisted(() => [] as ((msg: WsMessage) => void)[]);
vi.mock("../../run/store/useDaemonSocket", () => ({
  subscribe: (listener: (msg: WsMessage) => void) => {
    listeners.push(listener);
    return () => listeners.splice(listeners.indexOf(listener), 1);
  },
}));
const fetchPageMounts = vi.hoisted(() => vi.fn<() => Promise<ListedPageMount[]>>());
vi.mock("../api/pages", () => ({ fetchPageMounts }));

import { useNodePages } from "./useNodePages";

const mount = (name: string, node_id: string, created_at: string): ListedPageMount => ({
  name,
  directory: `/srv/${name}`,
  run_id: "r1",
  node_id,
  created_at,
  owner: null,
  project_id: null,
  guide: null,
});

const mounted = (run_id = "r1"): WsMessage => ({
  type: "event",
  event: {
    id: 1,
    run_id,
    ts: "2026-12-21T10:00:00Z",
    kind: "command_issued",
    node_id: "ask",
    iter: null,
    payload: { command: "page_mount.mounted" },
  },
});

describe("the pages of a node, read live", () => {
  beforeEach(() => {
    listeners.length = 0;
    fetchPageMounts.mockReset();
  });
  afterEach(() => vi.useRealTimers());

  it("are the node's, newest first, read again when an agent of its Run mounts or unmounts", async () => {
    fetchPageMounts.mockResolvedValueOnce([
      mount("prototype", "ask", "2026-12-21T10:00:00Z"),
      mount("report", "build", "2026-12-21T10:01:00Z"),
    ]);
    const { result } = renderHook(() => useNodePages("r1", "ask"));
    await waitFor(() => expect(result.current.map((m) => m.name)).toEqual(["prototype"]));

    fetchPageMounts.mockResolvedValue([
      mount("prototype", "ask", "2026-12-21T10:00:00Z"),
      mount("grilling", "ask", "2026-12-21T10:05:00Z"),
    ]);
    vi.useFakeTimers();
    act(() => listeners.forEach((listener) => listener(mounted("r2"))));
    await act(async () => vi.advanceTimersByTimeAsync(REFRESH_WINDOW_MS + 10));
    expect(fetchPageMounts).toHaveBeenCalledTimes(1);

    act(() => listeners.forEach((listener) => listener(mounted())));
    act(() => listeners.forEach((listener) => listener(mounted())));
    await act(async () => vi.advanceTimersByTimeAsync(REFRESH_WINDOW_MS + 10));
    expect(fetchPageMounts).toHaveBeenCalledTimes(2);
    expect(result.current.map((m) => m.name)).toEqual(["grilling", "prototype"]);
  });

  it("fall once the Run is archived, and stop listening once unmounted", async () => {
    fetchPageMounts.mockResolvedValueOnce([mount("prototype", "ask", "2026-12-21T10:00:00Z")]);
    const { result, unmount } = renderHook(() => useNodePages("r1", "ask"));
    await waitFor(() => expect(result.current).toHaveLength(1));
    fetchPageMounts.mockResolvedValue([]);
    vi.useFakeTimers();
    const archived: WsMessage = { ...mounted(), event: { ...mounted().event!, kind: "run_archived", payload: null } };
    act(() => listeners.forEach((listener) => listener(archived)));
    await act(async () => vi.advanceTimersByTimeAsync(REFRESH_WINDOW_MS + 10));
    expect(result.current).toEqual([]);
    unmount();
    expect(listeners).toHaveLength(0);
  });

  it("keep the last list when the daemon does not answer", async () => {
    fetchPageMounts.mockResolvedValueOnce([mount("prototype", "ask", "2026-12-21T10:00:00Z")]);
    const { result } = renderHook(() => useNodePages("r1", "ask"));
    await waitFor(() => expect(result.current).toHaveLength(1));
    fetchPageMounts.mockRejectedValue(new Error("offline"));
    vi.useFakeTimers();
    act(() => listeners.forEach((listener) => listener({ type: "resync" })));
    await act(async () => vi.advanceTimersByTimeAsync(REFRESH_WINDOW_MS + 10));
    expect(result.current).toHaveLength(1);
  });
});
