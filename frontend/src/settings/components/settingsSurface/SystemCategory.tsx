import type { DiskFilesystem } from "../../../shared/generated/DiskFilesystem";
import type { DiskHealth } from "../../../shared/generated/DiskHealth";
import type { DiskLevel } from "../../../shared/generated/DiskLevel";
import type { RunFootprint } from "../../../shared/generated/RunFootprint";
import { formatDiskBytes } from "../../../shared/lib/formatDiskBytes";
import { StatusIcon, type StatusTone } from "../../../shared/ui/kit";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";
import { KeyValueRow } from "../../../shared/ui/key-value-row";
import { largestRuns, pctLabel, repoName, seesTheFigures, shortRunId } from "../../../run/model/diskHealth";
import { useDiskHealth } from "../../../run/store/diskHealth";
import type { SettingsSection } from "../../model/settingsCategories";
import Section, { SectionExtra } from "./Section";

/** How each level of the disk reads: its status, and the gauge's colour (neutral at `ok`). */
const LEVEL_LOOK: Record<DiskLevel, { tone: StatusTone; label: string; color: string }> = {
  ok: { tone: "done", label: "Healthy", color: "var(--text-3)" },
  warn: { tone: "awaiting", label: "Warning", color: "var(--color-st-await)" },
  critical: { tone: "failed", label: "Critical", color: "var(--color-st-failed)" },
};

/** Settings › System: what the daemon observes of its machine, the disk of the Runs first. */
export default function SystemCategory({ sections }: { sections: SettingsSection[] }) {
  return <DiskRows section={sections[0]} />;
}

/**
 * Disk — READ ONLY: the Santé du disque at every level, below the warning threshold
 * too (the banner and the status bar speak only from `warn` on). An administrator reads
 * each filesystem of the Runs, the thresholds and the largest Runs; anyone else reads the
 * level only, as `GET /disk/health` gives it.
 */
export function DiskRows({ section }: { section: SettingsSection }) {
  const health = useDiskHealth();
  return (
    <Section section={section}>
      <SectionExtra testId="setting-disk">
        {health === null ? (
          <KeyValueRow label="Level">
            <span className="set-faint">Reading…</span>
          </KeyValueRow>
        ) : (
          <DiskFigures health={health} />
        )}
      </SectionExtra>
    </Section>
  );
}

function DiskFigures({ health }: { health: DiskHealth }) {
  const look = LEVEL_LOOK[health.level];
  const { warn_pct, critical_pct } = health.thresholds;
  const runs = largestRuns(health);
  return (
    <>
      <KeyValueRow label="Level" testId="setting-disk-level">
        <StatusIcon kind="tone" status={look.tone} label={look.label} size="sm" />
        <span>{look.label}</span>
      </KeyValueRow>
      {seesTheFigures(health) ? (
        <>
          {(health.filesystems ?? []).map((fs) => (
            <FilesystemRow key={fs.mount} fs={fs} />
          ))}
          <KeyValueRow label="Thresholds" testId="setting-disk-thresholds">
            warning at {warn_pct} % · critical at {critical_pct} %
          </KeyValueRow>
          {health.measured_at && (
            <KeyValueRow label="Runs measured" testId="setting-disk-measured">
              <RelativeDate at={health.measured_at} form="long" fallback={health.measured_at} />
            </KeyValueRow>
          )}
          {runs.map((run, index) => (
            <KeyValueRow
              key={run.run_id}
              label={index === 0 ? "Largest runs" : ""}
              title={runRowDescription(run)}
              testId={`setting-disk-run-${run.run_id}`}
            >
              <StatusIcon kind="run" status={run.status} size="sm" />
              <span className="set-ellipsis">
                {repoName(run.effective_repo)} <span className="set-mono set-faint">{shortRunId(run.run_id)}</span>
                <span className="set-faint">
                  {" "}
                  · {run.pipeline_name}
                  {cachesMention(run)}
                </span>
              </span>
              <span className="set-mono ml-auto shrink-0" data-testid="setting-disk-run-size">
                {formatDiskBytes(run.footprint_bytes)}
              </span>
            </KeyValueRow>
          ))}
          <KeyValueRow label="Every run" title={EVERY_RUN}>
            <span className="set-faint set-ellipsis">
              Caches are purged when a run ends. <code className="set-mono">pdo disk</code> lists every run.
            </span>
          </KeyValueRow>
        </>
      ) : (
        <KeyValueRow label="Figures" testId="setting-disk-reduced">
          <span className="set-faint">Shown to administrators only</span>
        </KeyValueRow>
      )}
    </>
  );
}

/** The whole line of a Run, read on hover when a narrow window cuts it: its full id, its size. */
function runRowDescription(run: RunFootprint): string {
  return `${repoName(run.effective_repo)} ${run.run_id} · ${run.pipeline_name}${cachesMention(run)} · ${formatDiskBytes(run.footprint_bytes)}`;
}

/** « · 48 GB build caches », nothing for a Run without any. */
function cachesMention(run: RunFootprint): string {
  return run.build_cache_bytes > 0 ? ` · ${formatDiskBytes(run.build_cache_bytes)} build caches` : "";
}

const EVERY_RUN = "Caches are purged when a run ends. pdo disk lists every run.";

/**
 * One filesystem of the Runs: its mount, a gauge in its level's colour, the free space.
 * The free space comes first: in a narrow window the end of the line is cut, not it.
 */
function FilesystemRow({ fs }: { fs: DiskFilesystem }) {
  const figures = `${formatDiskBytes(fs.available_bytes)} free of ${formatDiskBytes(fs.total_bytes)} · ${pctLabel(fs.used_pct)} % used`;
  return (
    <KeyValueRow label={fs.mount} title={figures} testId={`setting-disk-fs-${fs.mount}`}>
      <span
        className="inline-block h-1 w-24 shrink-0 overflow-hidden rounded-full bg-line-strong"
        role="meter"
        aria-label={`Disk used on ${fs.mount}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={fs.used_pct}
      >
        <span
          className="block h-full"
          data-testid={`setting-disk-gauge-${fs.mount}`}
          style={{ width: `${Math.min(100, fs.used_pct)}%`, background: LEVEL_LOOK[fs.level].color }}
        />
      </span>
      <span className="set-ellipsis">{figures}</span>
    </KeyValueRow>
  );
}
