import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DiskHealth } from "../../shared/generated/DiskHealth";

const fetchDiskHealth = vi.fn<() => Promise<DiskHealth>>();
vi.mock("../api/diskHealth", () => ({ fetchDiskHealth: () => fetchDiskHealth() }));
const toast = vi.fn();
vi.mock("../../shared/ui/kit", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/ui/kit")>()),
  toast: (...args: unknown[]) => toast(...args),
}));

import { DISK_HEALTH_POLL_MS, recoveryMessage, resetDiskHealth, useDiskHealth } from "./diskHealth";

const GB = 1024 ** 3;

function health(level: DiskHealth["level"], available = 40 * GB): DiskHealth {
  return {
    level,
    thresholds: { warn_pct: 80, critical_pct: 90 },
    filesystems: [{ mount: "/home", total_bytes: 300 * GB, available_bytes: available, used_pct: 87, level }],
    runs: [],
    measured_at: "2026-12-01T15:40:00.000Z",
  };
}

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
}

const flush = () => act(async () => {});

beforeEach(() => {
  vi.useFakeTimers();
  setVisibility("visible");
  fetchDiskHealth.mockReset();
  toast.mockReset();
  resetDiskHealth();
});

afterEach(() => {
  resetDiskHealth();
  vi.useRealTimers();
});

describe("the disk health store", () => {
  it("reads once on mount, for every reader, then again every minute", async () => {
    fetchDiskHealth.mockResolvedValue(health("ok"));
    const one = renderHook(() => useDiskHealth());
    const two = renderHook(() => useDiskHealth());
    await flush();
    expect(fetchDiskHealth).toHaveBeenCalledTimes(1);
    expect(one.result.current?.level).toBe("ok");
    expect(two.result.current?.level).toBe("ok");

    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS);
    });
    expect(fetchDiskHealth).toHaveBeenCalledTimes(2);
    one.unmount();
    two.unmount();
    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS * 3);
    });
    expect(fetchDiskHealth).toHaveBeenCalledTimes(2);
  });

  it("does not poll a hidden tab, and reads again when it comes back", async () => {
    fetchDiskHealth.mockResolvedValue(health("ok"));
    renderHook(() => useDiskHealth());
    await flush();
    setVisibility("hidden");
    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS * 2);
    });
    expect(fetchDiskHealth).toHaveBeenCalledTimes(1);
    setVisibility("visible");
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(fetchDiskHealth).toHaveBeenCalledTimes(2);
  });

  it("toasts the recovery once when the level leaves critical", async () => {
    fetchDiskHealth.mockResolvedValueOnce(health("critical", 10 * GB));
    renderHook(() => useDiskHealth());
    await flush();
    expect(toast).not.toHaveBeenCalled();

    fetchDiskHealth.mockResolvedValue(health("warn"));
    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS);
    });
    expect(toast).toHaveBeenCalledTimes(1);
    expect(toast).toHaveBeenCalledWith("Disk back under 90 % · 40 GB free", "success");
    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS);
    });
    expect(toast).toHaveBeenCalledTimes(1);
  });

  it("says nothing on a first read under critical, and keeps the last answer on a failed read", async () => {
    fetchDiskHealth.mockResolvedValueOnce(health("warn"));
    const { result } = renderHook(() => useDiskHealth());
    await flush();
    expect(toast).not.toHaveBeenCalled();
    fetchDiskHealth.mockRejectedValue(new Error("down"));
    await act(async () => {
      vi.advanceTimersByTime(DISK_HEALTH_POLL_MS);
    });
    expect(result.current?.level).toBe("warn");
  });

  it("says the recovery without figures to a non-administrator", () => {
    const reduced: DiskHealth = { level: "ok", thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null };
    expect(recoveryMessage(reduced)).toBe("Disk back under 90 %");
  });
});
