import type { DiskFilesystem } from "../../shared/generated/DiskFilesystem";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { StatusIcon } from "../../shared/ui/kit";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";
import { largestRuns, openRun, pctLabel, repoName, shortRunId } from "../model/diskHealth";

/**
 * The detail of the status bar's disk indicator (CORE-396): the filesystem
 * and the date of the measure, a gauge, the free space, the 3 largest Runs
 * (each opens its Run), and where to read every Run.
 */
export default function DiskIndicatorPopover({
  health,
  fs,
  close,
}: {
  health: DiskHealth;
  fs: DiskFilesystem;
  close: () => void;
}) {
  const critical = fs.level === "critical";
  const color = critical ? "var(--color-st-failed)" : "var(--color-st-await)";
  const runs = largestRuns(health);
  return (
    <div className="flex w-[460px] max-w-[90vw] flex-col gap-2 p-3 text-xs" data-testid="disk-indicator-popover">
      <div className="flex items-center gap-2">
        <StatusIcon
          kind="tone"
          status={critical ? "failed" : "awaiting"}
          label={critical ? "Critical" : "Warning"}
        />
        <span className="min-w-0 flex-1 truncate text-text">Disk of the runs · {fs.mount}</span>
        {health.measured_at && (
          <span className="shrink-0 text-text-3">
            measured <RelativeDate at={health.measured_at} form="long" fallback={health.measured_at} />
          </span>
        )}
      </div>
      <div
        className="h-1 w-full overflow-hidden rounded-full bg-line-strong"
        role="meter"
        aria-label="Disk used"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={fs.used_pct}
      >
        <div className="h-full" style={{ width: `${Math.min(100, fs.used_pct)}%`, background: color }} />
      </div>
      <div className="text-text-2">
        {formatDiskBytes(fs.available_bytes)} free of {formatDiskBytes(fs.total_bytes)} · {pctLabel(fs.used_pct)} %
        used · critical at {health.thresholds.critical_pct} %
      </div>
      {runs.length > 0 && (
        <>
          <div className="mt-1 text-text-3 uppercase tracking-wide text-2xs">Largest runs</div>
          <ul className="flex flex-col">
            {runs.map((run) => (
              <li key={run.run_id}>
                <button
                  type="button"
                  className="flex w-full items-center gap-2 rounded px-1 py-1 text-left hover:bg-hover"
                  data-testid={`disk-indicator-run-${run.run_id}`}
                  onClick={() => {
                    close();
                    openRun(run.run_id);
                  }}
                >
                  <StatusIcon kind="run" status={run.status} size="sm" />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate text-text">
                      {repoName(run.effective_repo)}{" "}
                      <span className="font-mono text-text-3">{shortRunId(run.run_id)}</span>
                    </span>
                    <span className="truncate text-text-3">
                      {run.pipeline_name} · {formatDiskBytes(run.build_cache_bytes)} build caches
                    </span>
                  </span>
                  <span className="shrink-0 text-text">{formatDiskBytes(run.footprint_bytes)}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="text-text-3">
        Caches are purged when a run ends. <code className="font-mono">pdo disk</code> lists every run.
      </div>
    </div>
  );
}
