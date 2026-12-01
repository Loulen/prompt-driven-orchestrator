import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import type { RunFootprint } from "../../shared/generated/RunFootprint";
import { diskHealthAppBanner } from "./diskHealthAppBanner";

const followDeepLink = vi.fn();
vi.mock("../../shared/extensions/deepLink", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../shared/extensions/deepLink")>()),
  followDeepLink: (href: string) => followDeepLink(href),
}));

const GB = 1024 ** 3;

function run(id: string, repo: string, gb: number, status: RunFootprint["status"] = "completed"): RunFootprint {
  return {
    run_id: id,
    pipeline_name: "implement-ticket",
    status,
    effective_repo: `/home/ubuntu/pdo/repos/${repo}`,
    footprint_bytes: gb * GB,
    build_cache_bytes: (gb - 2) * GB,
  };
}

function health(level: DiskHealth["level"]): DiskHealth {
  return {
    level,
    thresholds: { warn_pct: 80, critical_pct: 90 },
    filesystems: [{ mount: "/home", total_bytes: 300 * GB, available_bytes: 18 * GB, used_pct: 94.2, level }],
    runs: [
      run("20261201-a41c2e7", "acogni-driver", 50),
      run("20261201-5be19f0", "acogni-driver", 37, "awaiting_user"),
      run("20261201-0c3d8aa", "prompt-driven-orchestrator", 22),
      run("20261201-77aa012", "small", 3),
    ],
    measured_at: "2026-12-01T15:40:00.000Z",
  };
}

const member = (level: DiskHealth["level"]): DiskHealth => ({
  level,
  thresholds: { warn_pct: 80, critical_pct: 90 },
  measured_at: null,
});

const renderBanner = (h: DiskHealth | null) => render(<>{diskHealthAppBanner(h)}</>);

afterEach(() => followDeepLink.mockReset());

describe("the administrator's disk banner", () => {
  it("says the free space and names the 3 largest runs, at critical", () => {
    renderBanner(health("critical"));
    const banner = screen.getByTestId("disk-health-banner");
    const alert = within(banner).getByRole("alert");
    expect(alert).toHaveTextContent("Disk almost full");
    expect(alert).toHaveTextContent("18 GB free on /home · 94 % used. New runs may fail to build.");
    expect(alert).toHaveTextContent("Largest:");
    const buttons = within(banner).getAllByRole("button");
    expect(buttons).toHaveLength(3);
    expect(buttons[0]).toHaveTextContent("acogni-driver50 GB");
    expect(buttons[2]).toHaveTextContent("prompt-driven-orchestrator22 GB");
    expect(screen.queryByText("small")).toBeNull();
    expect(screen.queryByTestId("disk-health-member-banner")).toBeNull();
  });

  it("opens the run on a click, and has nothing to dismiss it with", () => {
    renderBanner(health("critical"));
    fireEvent.click(screen.getByTestId("disk-health-banner-run-20261201-5be19f0"));
    expect(followDeepLink).toHaveBeenCalledWith("#/runs/20261201-5be19f0");
    expect(screen.queryByRole("button", { name: /close|dismiss/i })).toBeNull();
  });

  it("shows nothing at warn or ok, nor before the first read", () => {
    for (const h of [health("warn"), health("ok"), null]) {
      const { container, unmount } = renderBanner(h);
      expect(container).toBeEmptyDOMElement();
      unmount();
    }
  });
});

describe("the member's disk banner", () => {
  it("says the disk is almost full without a figure nor a run", () => {
    renderBanner(member("critical"));
    const banner = screen.getByTestId("disk-health-member-banner");
    expect(within(banner).getByRole("alert")).toHaveTextContent(
      "Disk almost fullRuns may fail to build. Contact an administrator of this PDO.",
    );
    expect(banner).not.toHaveTextContent(/GB|%/);
    expect(within(banner).queryAllByRole("button")).toHaveLength(0);
    expect(screen.queryByTestId("disk-health-banner")).toBeNull();
  });

  it("shows nothing under critical", () => {
    const { container } = renderBanner(member("warn"));
    expect(container).toBeEmptyDOMElement();
  });
});
