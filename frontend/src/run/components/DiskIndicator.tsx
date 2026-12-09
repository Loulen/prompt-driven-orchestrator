import { HardDrive } from "lucide-react";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { Popover, Tooltip } from "../../shared/ui/kit";
import { diskPlace, fullestDisk, pctLabel, seesTheFigures } from "../model/diskHealth";
import DiskIndicatorPopover from "./DiskIndicatorPopover";

/**
 * The disk of the Runs in the status bar (CORE-396), for an administrator
 * only, on the model of the service health: nothing at `ok`; the drive and
 * « {pct}% » in amber at `warn`, in red at `critical`. A click opens the
 * detail.
 */
export default function DiskIndicator({ health }: { health: DiskHealth | null }) {
  if (!health || !seesTheFigures(health)) return null;
  const disk = fullestDisk(health);
  if (!disk || disk.fs.level === "ok") return null;
  const fs = disk.fs;
  const pct = pctLabel(fs.used_pct);
  const free = formatDiskBytes(fs.available_bytes);
  const place = diskPlace(disk);
  return (
    <Popover
      label="Disk of the runs"
      align="end"
      trigger={({ open, toggle }) => (
        <Tooltip label={`Disk ${pct} % used`} description={`${free} free on ${place}`} side="top">
          <button
            type="button"
            className={`sh-sb__item ${fs.level === "critical" ? "text-st-failed" : "text-st-await"}`}
            data-testid="disk-indicator"
            data-level={fs.level}
            aria-label={`Disk ${pct} % used, ${free} free on ${place}: show the largest runs`}
            aria-expanded={open}
            aria-haspopup="dialog"
            onClick={toggle}
          >
            <HardDrive size={13} strokeWidth={1.5} aria-hidden />
            {pct}%
          </button>
        </Tooltip>
      )}
    >
      {(close) => <DiskIndicatorPopover health={health} disk={disk} close={close} />}
    </Popover>
  );
}
