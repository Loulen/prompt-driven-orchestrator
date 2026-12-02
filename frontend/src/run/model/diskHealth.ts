/**
 * How the Santé du disque reads on screen (CORE-396): the filesystem the
 * banner and the indicator speak of, the figures as they show them.
 */

import type { DiskFilesystem } from "../../shared/generated/DiskFilesystem";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import type { RunFootprint } from "../../shared/generated/RunFootprint";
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

/** The fullest filesystem, the one the level comes from; none in the reduced form. */
export function fullestFilesystem(health: DiskHealth): DiskFilesystem | undefined {
  return (health.filesystems ?? []).reduce<DiskFilesystem | undefined>(
    (worst, fs) => (worst === undefined || fs.used_pct > worst.used_pct ? fs : worst),
    undefined,
  );
}

/** The heaviest Runs, as the daemon orders them. */
export function largestRuns(health: DiskHealth): RunFootprint[] {
  return (health.runs ?? []).slice(0, LARGEST_SHOWN);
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
