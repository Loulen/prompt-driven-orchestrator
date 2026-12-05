import type { DiskFilesystem } from "../../../shared/generated/DiskFilesystem";
import type { DiskHealth } from "../../../shared/generated/DiskHealth";
import type { DiskLevel } from "../../../shared/generated/DiskLevel";
import type { RunFootprint } from "../../../shared/generated/RunFootprint";
import type { RunnerDiskHealth } from "../../../shared/generated/RunnerDiskHealth";
import { formatDiskBytes } from "../../../shared/lib/formatDiskBytes";
import { StatusIcon, type StatusTone } from "../../../shared/ui/kit";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";
import { KeyValueRow } from "../../../shared/ui/key-value-row";
import {
  LARGEST_SHOWN,
  largestRuns,
  pctLabel,
  providedRunners,
  repoName,
  seesTheFigures,
  shortRunId,
} from "../../../run/model/diskHealth";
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
 * each filesystem of the Runs, the thresholds and the largest Runs, then the same for each
 * provided Runner (CORE-397); anyone else reads the level only, the worst of every Runner,
 * as `GET /disk/health` gives it.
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
          <RunRows runs={runs} />
          {providedRunners(health).map((runner) => (
            <RunnerRows key={runner.runner} runner={runner} />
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

/** The largest Runs of one Runner's disk, each on its row (`testIdPrefix` + its id). */
function RunRows({ runs, testIdPrefix = "setting-disk-run-" }: { runs: RunFootprint[]; testIdPrefix?: string }) {
  return (
    <>
      {runs.map((run, index) => (
        <KeyValueRow
          key={run.run_id}
          label={index === 0 ? "Largest runs" : ""}
          title={runRowDescription(run)}
          testId={`${testIdPrefix}${run.run_id}`}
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
    </>
  );
}

/**
 * One provided Runner's disk (CORE-397): its level and how long ago it reported, then its
 * filesystems and its largest Runs, as for the daemon's disk above.
 */
function RunnerRows({ runner }: { runner: RunnerDiskHealth }) {
  const look = LEVEL_LOOK[runner.level];
  const reported = runnerReport(runner);
  return (
    <>
      <KeyValueRow label={`Runner ${runner.runner}`} title={reported} testId={`setting-disk-runner-${runner.runner}`}>
        <StatusIcon kind="tone" status={look.tone} label={look.label} size="sm" />
        <span>{look.label}</span>
        <span className="set-faint set-ellipsis">· {reported}</span>
      </KeyValueRow>
      {runner.filesystems.map((fs) => (
        <FilesystemRow key={fs.mount} fs={fs} runner={runner.runner} />
      ))}
      <RunRows
        runs={runner.runs.slice(0, LARGEST_SHOWN)}
        testIdPrefix={`setting-disk-runner-run-${runner.runner}-`}
      />
    </>
  );
}

/** « reported 3 s ago », « no disk report yet », « lost, last reported 5 min ago ». */
function runnerReport(runner: RunnerDiskHealth): string {
  if (runner.age_secs === null) return runner.lost ? "lost, no disk report" : "no disk report yet";
  const age = runner.age_secs;
  const ago = age < 60 ? `${age} s ago` : age < 3600 ? `${Math.floor(age / 60)} min ago` : `${Math.floor(age / 3600)} h ago`;
  return runner.lost ? `lost, last reported ${ago}` : `reported ${ago}`;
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
function FilesystemRow({ fs, runner }: { fs: DiskFilesystem; runner?: string }) {
  const id = runner === undefined ? fs.mount : `${runner}-${fs.mount}`;
  const figures = `${formatDiskBytes(fs.available_bytes)} free of ${formatDiskBytes(fs.total_bytes)} · ${pctLabel(fs.used_pct)} % used`;
  return (
    <KeyValueRow label={fs.mount} title={figures} testId={runner === undefined ? `setting-disk-fs-${id}` : `setting-disk-runner-fs-${id}`}>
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
          data-testid={runner === undefined ? `setting-disk-gauge-${id}` : `setting-disk-runner-gauge-${id}`}
          style={{ width: `${Math.min(100, fs.used_pct)}%`, background: LEVEL_LOOK[fs.level].color }}
        />
      </span>
      <span className="set-ellipsis">{figures}</span>
    </KeyValueRow>
  );
}
