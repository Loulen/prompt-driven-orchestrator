/**
 * CORE-586: the words of an **Archivage incomplet** (CONTEXT.md), a Run
 * archived whose teardown left folders on the disk: its row in the section
 * Archived, its banner in the Info tab, the count of the section's header and
 * the toast of a Retry that reclaimed the disk.
 */

import type { ArchiveIncomplete } from "../../shared/generated/ArchiveIncomplete";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { relativeLong } from "../../shared/ui/kit/relativeDateFormat";

/** `1.4 GB left on disk`, or `Folders left on disk` before their size was measured. */
export function leftOnDisk(incomplete: ArchiveIncomplete): string {
  const bytes = incomplete.bytes_left;
  return bytes === undefined ? "Folders left on disk" : `${formatDiskBytes(bytes)} left on disk`;
}

/**
 * The second line of its row, `Archive incomplete · 1.4 GB left on disk`, in
 * two parts: a narrow list cuts the `label`, never what is `left`.
 */
export function incompleteRowLine(incomplete: ArchiveIncomplete): { label: string; left: string } {
  const bytes = incomplete.bytes_left;
  return {
    label: "Archive incomplete · ",
    left: `${bytes === undefined ? "folders" : formatDiskBytes(bytes)} left on disk`,
  };
}

/**
 * What is left, after its size: the run folder (the daemon lists it first),
 * then any other folder, by path.
 */
export function whatIsLeft(incomplete: ArchiveIncomplete): string {
  const [runFolder, ...others] = incomplete.left_on_disk;
  if (runFolder === undefined) return leftOnDisk(incomplete);
  const rest = others.length > 0 ? `, ${others.join(", ")}` : "";
  return `${leftOnDisk(incomplete)} · Run folder ${runFolder}${rest}`;
}

/** Its cause, then when the teardown last tried: `… · last attempt 41 min ago`. */
export function incompleteDetail(incomplete: ArchiveIncomplete, now: Date | number = Date.now()): string {
  const when = relativeLong(incomplete.at, now);
  return when ? `${incomplete.cause} · last attempt ${when}` : incomplete.cause;
}

/** The tooltip of the header's count: `2 archive incomplete: disk not reclaimed`. */
export function incompleteCountLabel(count: number): string {
  return `${count} archive incomplete: disk not reclaimed`;
}

/** The toast of a Retry that left nothing on the disk. */
export function reclaimedToast(bytes: number | undefined): string {
  return bytes === undefined ? "Archive completed" : `Archive completed · ${formatDiskBytes(bytes)} reclaimed`;
}
