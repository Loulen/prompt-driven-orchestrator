/**
 * How the Santé du disque reads on screen (CORE-396): the filesystem the
 * banner and the indicator speak of, the figures as they show them.
 */

import type { DiskFilesystem } from "../../shared/generated/DiskFilesystem";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import type { RunFootprint } from "../../shared/generated/RunFootprint";
import type { RunnerDiskHealth } from "../../shared/generated/RunnerDiskHealth";
import { followDeepLink, RUN_LINK_PREFIX } from "../../shared/extensions/deepLink";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { RUN_STATUS } from "../../shared/ui/kit/statusMeta";
import { brandName } from "../../shared/ui/brand/brand";

/** The title of the disk banner, the administrator's and the member's. */
export const DISK_BANNER_TITLE = "Disk almost full";

/** What the member's banner says: no figure, no Run. */
export function memberBannerText(): string {
  return `Runs may fail to build. Contact an administrator of this ${brandName()}.`;
}

/** « 50 GB, of which 48 GB build caches · Completed »: what a Run's tooltip says of it. */
export function footprintDescription(run: RunFootprint): string {
  return `${formatDiskBytes(run.footprint_bytes)}, of which ${formatDiskBytes(run.build_cache_bytes)} build caches · ${RUN_STATUS[run.status].label}`;
}

/** Open the Run `runId` (`#/runs/<id>`); the banner stays. */
export function openRun(runId: string) {
  followDeepLink(`${RUN_LINK_PREFIX}${runId}`);
}

/** How many Runs the banner and the indicator name. */
export const LARGEST_SHOWN = 3;

/**
 * The fullest filesystem of every Runner, the one the level comes from (CORE-397): the
 * filesystem, the provided Runner it is on (`null` for the daemon's own disk), and that
 * Runner's heaviest Runs and last measurement.
 */
export interface FullestDisk {
  fs: DiskFilesystem;
  runner: string | null;
  runs: RunFootprint[];
  measuredAt: string | null;
}

/** The fullest filesystem of every Runner; none in the reduced form. */
export function fullestDisk(health: DiskHealth): FullestDisk | undefined {
  const runners: RunnerDiskHealth[] = health.runners ?? [
    {
      runner: "embedded",
      embedded: true,
      lost: false,
      level: health.level,
      filesystems: health.filesystems ?? [],
      runs: health.runs ?? [],
      measured_at: health.measured_at,
      age_secs: 0,
    },
  ];
  let fullest: FullestDisk | undefined;
  for (const runner of runners) {
    for (const fs of runner.filesystems) {
      if (fullest === undefined || fs.used_pct > fullest.fs.used_pct) {
        fullest = {
          fs,
          runner: runner.embedded ? null : runner.runner,
          runs: runner.runs.slice(0, LARGEST_SHOWN),
          measuredAt: runner.measured_at,
        };
      }
    }
  }
  return fullest;
}

/** The fullest filesystem of every Runner, the one the level comes from; none in the reduced form. */
export function fullestFilesystem(health: DiskHealth): DiskFilesystem | undefined {
  return fullestDisk(health)?.fs;
}

/** « /data on Runner runner-1 », or the mount alone on the daemon's own disk. */
export function diskPlace(disk: FullestDisk): string {
  return disk.runner === null ? disk.fs.mount : `${disk.fs.mount} on Runner ${disk.runner}`;
}

/** The heaviest Runs of the daemon's disk, as the daemon orders them. */
export function largestRuns(health: DiskHealth): RunFootprint[] {
  return (health.runs ?? []).slice(0, LARGEST_SHOWN);
}

/** The provided Runners, the embedded one (the daemon's disk, read above them) left out. */
export function providedRunners(health: DiskHealth): RunnerDiskHealth[] {
  return (health.runners ?? []).filter((runner) => !runner.embedded);
}

/** Whether the figures are there: the full form, an administrator's. */
export function seesTheFigures(health: DiskHealth): boolean {
  return health.filesystems !== undefined;
}

/** A % of use as the disk health says it: a whole number. */
export function pctLabel(usedPct: number): string {
  return String(Math.round(usedPct));
}

/** The repository's name: the last segment of its path; a Run sans dépôt (CORE-383) has none. */
export function repoName(path: string): string {
  if (path === "") return "no repository";
  const parts = path.split("/").filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/** The 7 characters a Run is told apart by in a row, as the Runs list shows it. */
export function shortRunId(runId: string): string {
  return runId.slice(-7);
}
