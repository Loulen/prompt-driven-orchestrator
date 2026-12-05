import { describe, expect, it } from "vitest";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import type { DiskFilesystem } from "../../shared/generated/DiskFilesystem";
import { diskPlace, fullestDisk, providedRunners, repoName } from "./diskHealth";

const GB = 1024 ** 3;

function fs(mount: string, used_pct: number): DiskFilesystem {
  const level = used_pct >= 90 ? "critical" : used_pct >= 80 ? "warn" : "ok";
  return { mount, total_bytes: 100 * GB, available_bytes: (100 - used_pct) * GB, used_pct, level };
}

const RUN = {
  run_id: "20261204-1-abc",
  pipeline_name: "p",
  status: "completed" as const,
  effective_repo: "/repos/demo-app",
  footprint_bytes: 2 * GB,
  build_cache_bytes: GB,
};

function withRunners(daemonPct: number, runnerPct: number): DiskHealth {
  return {
    level: "critical",
    thresholds: { warn_pct: 80, critical_pct: 90 },
    filesystems: [fs("/home", daemonPct)],
    runs: [],
    measured_at: null,
    runners: [
      {
        runner: "embedded",
        embedded: true,
        lost: false,
        level: "ok",
        filesystems: [fs("/home", daemonPct)],
        runs: [],
        measured_at: null,
        age_secs: 0,
      },
      {
        runner: "Test Runner",
        embedded: false,
        lost: false,
        level: "critical",
        filesystems: [fs("/data", runnerPct)],
        runs: [RUN],
        measured_at: "2026-12-04T12:00:00.000Z",
        age_secs: 3,
      },
    ],
  };
}

describe("fullestDisk", () => {
  it("finds the fullest filesystem on whichever Runner holds it, with that Runner's runs", () => {
    const disk = fullestDisk(withRunners(40, 95))!;
    expect(disk.fs.mount).toBe("/data");
    expect(disk.runner).toBe("Test Runner");
    expect(disk.runs.map((r) => r.run_id)).toEqual([RUN.run_id]);
    expect(diskPlace(disk)).toBe("/data on Runner Test Runner");
  });

  it("names the daemon's own disk by its mount alone", () => {
    const disk = fullestDisk(withRunners(95, 40))!;
    expect(disk.runner).toBeNull();
    expect(diskPlace(disk)).toBe("/home");
  });

  it("reads the daemon's disk alone without runners, and nothing in the reduced form", () => {
    const health = withRunners(85, 0);
    delete health.runners;
    expect(fullestDisk(health)?.fs.mount).toBe("/home");
    expect(providedRunners(health)).toEqual([]);
    expect(fullestDisk({ ...health, filesystems: undefined, runs: undefined })).toBeUndefined();
  });

  it("lists the provided Runners, not the embedded one", () => {
    expect(providedRunners(withRunners(1, 2)).map((r) => r.runner)).toEqual(["Test Runner"]);
  });
});

describe("repoName", () => {
  it("names a repository by the last segment of its path", () => {
    expect(repoName("/repos/demo-app")).toBe("demo-app");
    expect(repoName("/repos/app/")).toBe("app");
  });

  it("says a Run sans dépôt has no repository, never an empty label (CORE-383)", () => {
    expect(repoName("")).toBe("no repository");
  });
});
