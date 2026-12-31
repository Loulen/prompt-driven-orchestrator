import type { KeyboardEvent, MouseEvent } from "react";
import { Bot, LoaderCircle, Moon, Zap } from "lucide-react";
import type { ElementMarks } from "../../../hooks/useElementMarks";
import type { NodeProgress } from "../../../shared/generated/NodeProgress";
import type { RunListEntry } from "../../../shared/generated/RunListEntry";
import { StatusIcon, Tooltip } from "../../../shared/ui/kit";
import { followDeepLink } from "../../../shared/extensions/deepLink";
import type { RunProvenance } from "../../../shared/generated/RunProvenance";
import type { StatusTone } from "../../../shared/ui/kit";
import { runStatusTone } from "../../../shared/ui/kit/statusMeta";
import StatusMark from "../../../shared/ui/leftList/StatusMark";
import { fmtCost } from "../../../shared/ui/leftList/format";
import { RelativeDate } from "../../../shared/ui/kit/RelativeDate";
import { lastActivityOf } from "../../model/runLastActivity";
import { runStart } from "../../model/runDuration";
import type { ChildCounts } from "../../model/orchestration";
import { useRunCost } from "../../store/runCosts";
import { waitingLine } from "../../model/runStatus";
import { preparationFailureLine, preparationLine } from "../../model/runPreparation";
import { setAsideListLine, setAsideTip } from "../../model/setAside";
import { incompleteRowLine } from "../../model/archiveIncomplete";
import { openedFrom } from "../../model/listedSessions";

/**
 * CORE-377 — `text` with the letters at `hits` underlined in the ruby accent:
 * where the Recherche de Runs found the Run.
 */
export function Highlighted({ text, hits }: { text: string; hits?: number[] }) {
  if (!hits || hits.length === 0) return <>{text}</>;
  const at = new Set(hits);
  const parts: { hit: boolean; text: string }[] = [];
  for (let i = 0; i < text.length; i++) {
    const hit = at.has(i);
    const last = parts[parts.length - 1];
    if (last && last.hit === hit) last.text += text[i];
    else parts.push({ hit, text: text[i] });
  }
  return (
    <>
      {parts.map((p, i) =>
        p.hit ? (
          <span key={i} className="sh-rs-hit" data-testid="run-search-hit">
            {p.text}
          </span>
        ) : (
          p.text
        ),
      )}
    </>
  );
}

/**
 * #577 — the status mark of a Run's row, which doubles as its select control:
 * the status at rest, a ring of the status's colour on the row's hover, an
 * accent round once ticked.
 */
/**
 * The start of a row's second line: its pipeline (what opened it, for a Run de
 * session, set aside or not: its moon says so); a waiting Run's place in
 * the queue instead (API 0.46); a Run en préparation, where and how far;
 * a Run whose preparation failed, why (CORE-442); a Run set aside, where its
 * Reprise stands (ADR-0133). The full line is its tooltip: the list's width
 * may cut it.
 */
export function RunRowLead({ run, hits, marks }: { run: RunListEntry; hits?: number[]; marks: ElementMarks }) {
  // CORE-586: an incomplete archive says what it left, its cause on hover.
  if (run.status === "archived" && run.archive_incomplete) {
    const { label, left } = incompleteRowLine(run.archive_incomplete);
    return (
      <span
        className="lp-pipe lp-failed lp-incomplete-line"
        title={run.archive_incomplete.cause}
        data-testid="run-archive-incomplete-line"
        {...marks}
      >
        <span className="lp-incomplete-label" data-testid="run-archive-incomplete-label">
          {label}
        </span>
        <span className="lp-incomplete-left" data-testid="run-archive-incomplete-left">
          {left}
        </span>
      </span>
    );
  }
  if (run.set_aside && !run.session) {
    const line = setAsideListLine(run.set_aside);
    return (
      <span className="lp-pipe" title={line} data-testid="run-set-aside" data-phase={run.set_aside.phase} {...marks}>
        {line}
      </span>
    );
  }
  if (run.status === "waiting_for_runner") {
    return (
      <span className="lp-pipe" title={run.pipeline_name} data-testid="run-queue-place" {...marks}>
        {waitingLine(run.queue_rank)}
      </span>
    );
  }
  if (run.status === "preparing") {
    return (
      <span className="lp-pipe" title={preparationLine(run.preparation)} data-testid="run-preparation" {...marks}>
        {preparationLine(run.preparation)}
      </span>
    );
  }
  if (run.status === "failed" && run.preparation_failure) {
    const line = preparationFailureLine(run.preparation_failure);
    return (
      <span className="lp-pipe lp-failed" title={line} data-testid="run-preparation-failure" {...marks}>
        {line}
      </span>
    );
  }
  if (run.session) {
    const opener = openedFrom(run.session);
    return (
      <span className="lp-pipe lp-opener" title={`Session opened from ${opener}`} data-testid="run-session-opener" {...marks}>
        <Bot size={11} strokeWidth={1.75} aria-hidden />
        <span className="lp-opener__text">
          <Highlighted text={opener} hits={hits} />
        </span>
      </span>
    );
  }
  return (
    <span className="lp-pipe" title={run.pipeline_name} data-testid="run-pipeline-name" {...marks}>
      <Highlighted text={run.pipeline_name} hits={hits} />
    </span>
  );
}

/**
 * The mark of a Run set aside (ADR-0133) among a row's marks: a moon, while it
 * takes no place on a Runner (set aside, or waiting for one to resume).
 */
export function SetAsideMark({ run }: { run: RunListEntry }) {
  const phase = run.set_aside?.phase;
  if (phase !== "set_aside" && phase !== "waiting") return null;
  return (
    <span className="lp-mark" title={setAsideTip(run.set_aside)} aria-label="Set aside" role="img" data-testid="run-set-aside-mark">
      <Moon size={11} strokeWidth={1.75} aria-hidden />
    </span>
  );
}

export function RunStatusMark({
  status,
  word,
  reason,
  name,
  selected,
  selecting,
  onSelect,
  archiving = false,
}: {
  status: RunListEntry["status"] | "stalled";
  /** The status in words, first line of the tooltip. */
  word: string;
  /** Why it failed or waits, after the word. */
  reason?: string;
  name: string;
  selected: boolean;
  selecting: boolean;
  onSelect: (e: MouseEvent | KeyboardEvent) => void;
  /** Its archive is under way: a spinner in place of its status. */
  archiving?: boolean;
}) {
  return (
    <StatusMark
      glyph={
        archiving ? (
          <span data-testid="run-archiving-spinner" data-status={status}>
            <LoaderCircle size={14} strokeWidth={1.5} className="d-spin" aria-label="Archiving" />
          </span>
        ) : (
          <span data-testid="run-status-dot" data-status={status}>
            <StatusIcon kind="run" status={status} title={reason} />
          </span>
        )
      }
      tone={runStatusTone(status)}
      selected={selected}
      selecting={selecting}
      label={selected ? `Deselect ${name}` : `Select ${name}`}
      title={`${archiving ? "Archiving" : `${word}${reason ? `: ${reason}` : ""}`}\nClick to select, Shift+click for a range`}
      testId="run-select-control"
      onSelect={onSelect}
    />
  );
}

/** The most node squares a row draws; the rest is a count. */
const MAX_PIPS = 8;

/** The progress of a Run: one square per working node, the live one pulsing, an awaiting one hollow. */
export function NodePips({ nodes, marks }: { nodes: NodeProgress[]; marks?: ElementMarks }) {
  if (nodes.length === 0) return null;
  const done = nodes.filter((n) => n.status === "completed" || n.status === "skipped").length;
  const shown = nodes.slice(0, MAX_PIPS);
  const label = `${done} of ${nodes.length} nodes done`;
  return (
    <Tooltip label={label}>
      <span className="lp-pips" role="img" aria-label={label} data-testid="run-node-pips" {...marks}>
        {shown.map((n) => (
          <i key={n.id} data-st={n.status} data-node={n.name ?? n.id} aria-hidden="true" />
        ))}
        {nodes.length > MAX_PIPS && <span className="lp-pips__more">+{nodes.length - MAX_PIPS}</span>}
      </span>
    </Tooltip>
  );
}

const PILLS: { key: keyof ChildCounts; tone: StatusTone; word: string }[] = [
  { key: "running", tone: "running", word: "running" },
  { key: "failed", tone: "failed", word: "failed" },
  { key: "stale", tone: "skipped", word: "stale" },
  { key: "finished", tone: "done", word: "finished" },
];

/**
 * The counts of a parent's descendants (#783), an icon and a number each, zero
 * ones left out. On a folded parent they unfold it.
 */
export function ChildPills({
  counts,
  onExpand,
  marks,
}: {
  counts: ChildCounts;
  onExpand?: () => void;
  marks?: ElementMarks;
}) {
  const shown = PILLS.filter((p) => counts[p.key] > 0);
  if (shown.length === 0) return null;
  const label = `${counts.finished} finished, ${counts.failed} failed, ${counts.stale} stale, ${counts.running} running child runs`;
  return (
    <span
      className="lp-pills"
      role={onExpand ? "button" : undefined}
      tabIndex={onExpand ? -1 : undefined}
      aria-label={onExpand ? `${label}, expand` : label}
      data-testid="run-child-pills"
      {...marks}
      onClick={
        onExpand &&
        ((e) => {
          e.stopPropagation();
          onExpand();
        })
      }
    >
      {shown.map((p) => {
        const n = counts[p.key];
        const title = `${n} ${p.word} child run${n > 1 ? "s" : ""}${onExpand ? ", click to expand" : ""}`;
        return (
          <span key={p.key} className="lp-pill" title={title} data-testid={`run-child-pills-${p.key}`}>
            <StatusIcon kind="tone" status={p.tone} label={p.word} size={11} title={title} />
            {n}
          </span>
        );
      })}
    </span>
  );
}

/** The Trigger that created the Run, as a bolt: the click opens it in the Triggers tab. */
export function TriggerMark({ name, onOpen, marks }: { name: string; onOpen: () => void; marks?: ElementMarks }) {
  const label = `Trigger: ${name}`;
  return (
    <Tooltip label={label}>
      <button
        type="button"
        className="lp-trig"
        aria-label={label}
        data-testid="run-trigger-badge"
        {...marks}
        onClick={(e) => {
          e.stopPropagation();
          onOpen();
        }}
        onKeyDown={(e) => e.stopPropagation()}
      >
        <Zap size={11} strokeWidth={1.75} aria-hidden />
      </button>
    </Tooltip>
  );
}

/**
 * The External source of a Run an extension created (its Provenance), as a
 * small chip after its name: its label; the click follows its link. Not the
 * Trigger's bolt ({@link TriggerMark}), which stays as it is.
 */
export function ExternalSourceChip({ source, marks }: { source: RunProvenance; marks?: ElementMarks }) {
  const label = `External source: ${source.label} (${source.extension}) · open`;
  return (
    <Tooltip label={label}>
      <button
        type="button"
        className="lp-src"
        aria-label={label}
        data-testid="run-external-source"
        {...marks}
        onClick={(e) => {
          e.stopPropagation();
          followDeepLink(source.link);
        }}
        onKeyDown={(e) => e.stopPropagation()}
      >
        {source.label}
      </button>
    </Tooltip>
  );
}

/**
 * Its date and its cost, at the end of line 2; `null` marks leave one out
 * (hidden by the Apparence). The date is its last activity, a Date relative
 * whose tooltip gives the last activity, the start and the end, exact (a Run
 * that waited for a Runner starts when it left the queue; one nothing of which
 * started says when it was created); an
 * archived Run says when it was archived, the order of its section (CORE-377).
 * A Run being archived says so instead. A sample Run says its own cost
 * (`sampleCost`) and asks the daemon for none.
 */
export function RunFigures({
  run,
  duration = {},
  cost = {},
  sampleCost,
  archiving = false,
}: {
  run: RunListEntry;
  duration?: ElementMarks | null;
  cost?: ElementMarks | null;
  sampleCost?: number;
  /** Its archive is under way: « archiving » instead of the date. */
  archiving?: boolean;
}) {
  const told = useRunCost(sampleCost === undefined ? run.run_id : null, run.status);
  const usd = sampleCost ?? told;
  const isArchived = run.status === "archived";
  const lastActivity = lastActivityOf(run);
  const start = runStart(run);
  const dates = [
    ...(isArchived ? [{ label: "Archived", at: run.archived_at }] : []),
    { label: "Last activity", at: lastActivity },
    { label: start.label, at: start.at },
    { label: "Ended", at: run.completed_at },
  ];
  return (
    <>
      {archiving && duration && (
        <span className="lp-num lp-muted" data-testid="run-archiving" {...duration}>
          archiving
        </span>
      )}
      {!archiving && duration && (
        <RelativeDate
          at={isArchived ? run.archived_at : lastActivity}
          dates={dates}
          className="lp-num"
          data-testid={isArchived ? "run-archived-at" : "run-last-activity"}
          {...duration}
        />
      )}
      {usd !== null && cost && (
        <span className="lp-num lp-muted" title="Cost (estimate)" data-testid="run-cost" {...cost}>
          {fmtCost(usd)}
        </span>
      )}
    </>
  );
}
