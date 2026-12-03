/**
 * Settings › System › Disk: the disk of the Runs at every level, below the warning
 * threshold too; the figures for an administrator, the level alone for anyone else.
 */
import { render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { DiskHealth } from "../../../shared/generated/DiskHealth";
import { resetDiskHealth } from "../../../run/store/diskHealth";
import { findCategory } from "../../model/settingsCategories";
import SystemCategory from "./SystemCategory";

const GB = 1024 ** 3;
const answer = vi.fn<() => Promise<DiskHealth>>();
vi.mock("../../../run/api/diskHealth", () => ({ fetchDiskHealth: () => answer() }));

afterEach(() => resetDiskHealth());

const sections = findCategory("system").sections;

function full(level: DiskHealth["level"], used_pct: number): DiskHealth {
  return {
    level,
    thresholds: { warn_pct: 80, critical_pct: 90 },
    filesystems: [{ mount: "/home", total_bytes: 300 * GB, available_bytes: 140 * GB, used_pct, level }],
    runs: [
      {
        run_id: "20261201-155306-a41c2e7",
        pipeline_name: "implement-ticket",
        status: "completed",
        effective_repo: "/repos/demo-app",
        footprint_bytes: 50 * GB,
        build_cache_bytes: 48 * GB,
      },
    ],
    measured_at: new Date(Date.now() - 2 * 60_000).toISOString(),
  };
}

describe("Settings › System › Disk", () => {
  it("is a read-only section of the System category", () => {
    expect(sections.map((s) => [s.id, s.label, s.readOnly])).toEqual([["disk", "Disk", true]]);
  });

  it("shows an administrator the disk below the warning threshold: level, gauge, free space, thresholds, largest runs", async () => {
    answer.mockResolvedValue(full("ok", 52.4));
    render(<SystemCategory sections={sections} />);
    const fs = await screen.findByTestId("setting-disk-fs-/home");
    expect(fs).toHaveTextContent("140 GB free of 300 GB · 52 % used");
    expect(within(fs).getByTitle("140 GB free of 300 GB · 52 % used")).toBeInTheDocument();
    expect(within(fs).getByRole("meter")).toHaveAttribute("aria-valuenow", "52.4");
    expect(screen.getByTestId("setting-disk-gauge-/home")).toHaveStyle({ background: "var(--text-3)" });
    expect(screen.getByTestId("setting-disk-level")).toHaveTextContent("Healthy");
    expect(screen.getByTestId("setting-disk-thresholds")).toHaveTextContent("warning at 80 % · critical at 90 %");
    expect(screen.getByTestId("setting-disk-measured")).toHaveTextContent("2 min ago");
    const run = screen.getByTestId("setting-disk-run-20261201-155306-a41c2e7");
    expect(run).toHaveTextContent("demo-app a41c2e7 · implement-ticket · 48 GB build caches");
    expect(run).toHaveTextContent("50 GB");
    expect(
      within(run).getByTitle("demo-app 20261201-155306-a41c2e7 · implement-ticket · 48 GB build caches · 50 GB"),
    ).toBeInTheDocument();
    expect(screen.getByTestId("setting-disk")).toHaveTextContent("pdo disk lists every run.");
  });

  it("names the build caches of a run only when it has some", async () => {
    const health = full("ok", 52.4);
    health.runs = [{ ...health.runs![0], build_cache_bytes: 0 }];
    answer.mockResolvedValue(health);
    render(<SystemCategory sections={sections} />);
    const run = await screen.findByTestId("setting-disk-run-20261201-155306-a41c2e7");
    expect(run).toHaveTextContent("demo-app a41c2e7 · implement-ticket");
    expect(run).not.toHaveTextContent("build caches");
    expect(within(run).getByTestId("setting-disk-run-size")).toHaveTextContent("50 GB");
    expect(within(run).getByTitle("demo-app 20261201-155306-a41c2e7 · implement-ticket · 50 GB")).toBeInTheDocument();
  });

  it("colours the level and the gauge from warn on", async () => {
    answer.mockResolvedValue(full("critical", 94));
    render(<SystemCategory sections={sections} />);
    expect(await screen.findByTestId("setting-disk-level")).toHaveTextContent("Critical");
    expect(screen.getByTestId("setting-disk-gauge-/home")).toHaveStyle({ background: "var(--color-st-failed)" });
  });

  it("shows anyone else the level alone, without a figure", async () => {
    answer.mockResolvedValue({ level: "ok", thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null });
    render(<SystemCategory sections={sections} />);
    expect(await screen.findByTestId("setting-disk-level")).toHaveTextContent("Healthy");
    expect(screen.getByTestId("setting-disk-reduced")).toHaveTextContent("Shown to administrators only");
    expect(screen.queryByRole("meter")).toBeNull();
    expect(screen.queryByTestId("setting-disk-thresholds")).toBeNull();
  });

  it("says it is reading before the first answer", () => {
    answer.mockReturnValue(new Promise(() => {}));
    render(<SystemCategory sections={sections} />);
    expect(screen.getByTestId("setting-disk")).toHaveTextContent("Reading…");
  });
});
