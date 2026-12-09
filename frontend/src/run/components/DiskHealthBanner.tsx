import { HardDrive } from "lucide-react";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { Banner, Button, StatusIcon, Tooltip } from "../../shared/ui/kit";
import {
  DISK_BANNER_TITLE,
  diskPlace,
  footprintDescription,
  fullestDisk,
  openRun,
  pctLabel,
  repoName,
} from "../model/diskHealth";

/**
 * The administrator's banner of the Santé du disque (CORE-396), at the
 * `critical` level: the free space of the fullest filesystem of the Runs, on
 * whichever Runner holds it (CORE-397), then that Runner's 3 largest Runs,
 * each opening the Run. It cannot be dismissed: it leaves when the level
 * drops under `critical`.
 */
export default function DiskHealthBanner({ health }: { health: DiskHealth }) {
  const disk = fullestDisk(health);
  const runs = disk?.runs ?? [];
  const text = disk
    ? `${formatDiskBytes(disk.fs.available_bytes)} free on ${diskPlace(disk)} · ${pctLabel(disk.fs.used_pct)} % used. New runs may fail to build.`
    : "New runs may fail to build.";
  return (
    <div data-testid="disk-health-banner">
      <Banner
        tone="failed"
        icon={HardDrive}
        title={DISK_BANNER_TITLE}
        text={text}
        actions={
          runs.length > 0 ? (
            <>
              <span className="self-center text-text-3">Largest:</span>
              {runs.map((run) => (
                <Tooltip
                  key={run.run_id}
                  label={`${run.pipeline_name} · ${repoName(run.effective_repo)}`}
                  description={footprintDescription(run)}
                >
                  <Button
                    tone="ghost"
                    size="sm"
                    data-testid={`disk-health-banner-run-${run.run_id}`}
                    aria-label={`${repoName(run.effective_repo)} ${formatDiskBytes(run.footprint_bytes)}: open the run`}
                    onClick={() => openRun(run.run_id)}
                  >
                    <StatusIcon kind="run" status={run.status} size="sm" />
                    {repoName(run.effective_repo)}
                    <span className="text-text-3">{formatDiskBytes(run.footprint_bytes)}</span>
                  </Button>
                </Tooltip>
              ))}
            </>
          ) : undefined
        }
      />
    </div>
  );
}
