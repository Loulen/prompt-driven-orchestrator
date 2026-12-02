import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import DiskIndicator from "./DiskIndicator";

const GB = 1024 ** 3;

function health(level: DiskHealth["level"], used_pct: number): DiskHealth {
  return {
    level,
    thresholds: { warn_pct: 80, critical_pct: 90 },
    filesystems: [{ mount: "/home", total_bytes: 300 * GB, available_bytes: 18 * GB, used_pct, level }],
    runs: [
      {
        run_id: "20261201-155306-a41c2e7",
        pipeline_name: "implement-ticket",
        status: "completed",
        effective_repo: "/repos/acogni-driver",
        footprint_bytes: 50 * GB,
        build_cache_bytes: 48 * GB,
      },
    ],
    measured_at: new Date(Date.now() - 2 * 60_000).toISOString(),
  };
}

describe("the status bar's disk indicator", () => {
  it("shows nothing at ok, nor to a non-administrator, nor before the first read", () => {
    for (const h of [
      health("ok", 50),
      { level: "critical", thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null } as DiskHealth,
      null,
    ]) {
      const { container, unmount } = render(<DiskIndicator health={h} />);
      expect(container).toBeEmptyDOMElement();
      unmount();
    }
  });

  it("shows the % in amber at warn, in red at critical, with a complete name", () => {
    const { unmount } = render(<DiskIndicator health={health("warn", 84.4)} />);
    const warn = screen.getByTestId("disk-indicator");
    expect(warn).toHaveTextContent("84%");
    expect(warn).toHaveClass("text-st-await");
    unmount();

    render(<DiskIndicator health={health("critical", 94)} />);
    const critical = screen.getByTestId("disk-indicator");
    expect(critical).toHaveClass("text-st-failed");
    expect(critical).toHaveAccessibleName("Disk 94 % used, 18 GB free on /home: show the largest runs");
  });

  it("opens the detail: the gauge, the free space, the largest runs and the pdo disk hint", async () => {
    render(<DiskIndicator health={health("critical", 94)} />);
    const trigger = screen.getByTestId("disk-indicator");
    fireEvent.click(trigger);
    const panel = await screen.findByRole("dialog", { name: "Disk of the runs" });
    expect(panel).toHaveTextContent("Disk of the runs · /home");
    expect(panel).toHaveTextContent("measured 2 min ago");
    expect(within(panel).getByRole("meter")).toHaveAttribute("aria-valuenow", "94");
    // The track shows the whole 100 %: it must not take the panel's own surface.
    expect(within(panel).getByRole("meter")).toHaveClass("bg-line-strong");
    expect(within(panel).getByRole("meter")).not.toHaveClass("bg-surface-2");
    expect(panel).toHaveTextContent("18 GB free of 300 GB · 94 % used · critical at 90 %");
    const row = within(panel).getByTestId("disk-indicator-run-20261201-155306-a41c2e7");
    expect(row).toHaveTextContent("acogni-driver a41c2e7");
    expect(row).toHaveTextContent("implement-ticket · 48 GB build caches");
    expect(row).toHaveTextContent("50 GB");
    expect(panel).toHaveTextContent("Caches are purged when a run ends. pdo disk lists every run.");

    await act(async () => {
      fireEvent.keyDown(document.activeElement ?? panel, { key: "Escape" });
    });
    expect(screen.queryByRole("dialog", { name: "Disk of the runs" })).toBeNull();
  });
});
