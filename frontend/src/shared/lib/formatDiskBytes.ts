/**
 * A size on the disk, in binary units as `pdo disk` counts them (1 KB =
 * 1024 B): "18 GB", "4.5 GB", "512 B". One decimal under 10 of a unit, none
 * from 10 on, as the disk health shows its figures.
 */
const UNITS = ["KB", "MB", "GB", "TB"] as const;

export function formatDiskBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 1024) return `${Math.max(0, Math.round(bytes || 0))} B`;
  let value = bytes;
  let unit = -1;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  // 9.96 GB rounds to "10.0": say "10 GB" instead.
  const text = value < 9.95 ? value.toFixed(1) : String(Math.round(value));
  return `${text} ${UNITS[unit]}`;
}
