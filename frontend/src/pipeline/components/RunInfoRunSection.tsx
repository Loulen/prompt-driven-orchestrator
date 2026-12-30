/**
 * The Run section of a Run's Info tab: its fields (status, External source,
 * harness, repo, sandbox, Runner, start, last activity, end, Trigger), then its source.
 */

import { ExternalLink } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import type { SourceDrift } from "../../shared/generated/SourceDrift";
import { KeyValue, Section, StatusIcon, type KeyValueRow } from "../../shared/ui/kit";
import { useAppearancePreview, type ElementMarks } from "../../hooks/useElementMarks";
import { useSourceDrift } from "../../run/store/useSourceDrift";
import { followDeepLink, isDeepLink, isPipelineLink, isRunLink } from "../../shared/extensions/deepLink";
import { useTriggerName } from "../../trigger/store/useTriggerName";
import { RUN_INFO } from "../model/runInfoElements";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";
import { runLastActivity } from "../../run/model/runLastActivity";
import { formatDuration, runStart } from "../../run/model/runDuration";
import { SourceBlock } from "./SourceBlock";

/** How an element renders: its marks, `null` when the Apparence hides it. */
export type Marks = (id: string) => ElementMarks | null;

/** Whether the interface follows `link` (`#/ext/…`, `#/runs/…`): only then is it a link. */
const followable = (link: string) => isDeepLink(link) || isRunLink(link) || isPipelineLink(link);

/** The drift a sample preview shows: no Run to read it from. */
const SAMPLE_DRIFT: SourceDrift = { state: "available", source_branch: "main", fork: "c2f81a0", ahead: 3, behind: 0 };

/**
 * The Run section: one row per field the Apparence shows and the Run has, then
 * its source. Nothing when no row is left and no source shows (hidden, or no
 * drift to read). A sample preview reads no drift: it shows its own.
 */
export function RunSection({ run, marks }: { run: RunState; marks: Marks }) {
  const sample = useAppearancePreview()?.sample === true;
  const read = useSourceDrift(sample ? null : run);
  const source = sample ? { ...read, drift: SAMPLE_DRIFT } : read;
  // The Trigger as the user named it; its id while unread or gone (CORE-232).
  const triggerName = useTriggerName(sample ? null : run.triggered_by);
  const lastActivity = runLastActivity(run);
  const start = runStart(run);
  const waited = formatDuration(start.waitedMs);
  const cloned = run.runner_prepared_in_ms == null ? null : `${(run.runner_prepared_in_ms / 1000).toFixed(2)} s`;
  const row = (id: string, show: unknown, value: () => KeyValueRow): KeyValueRow[] => {
    const attrs = show ? marks(id) : null;
    return attrs ? [{ ...value(), attrs }] : [];
  };
  const rows = [
    ...row(RUN_INFO.status, true, () => ({
      k: "Status",
      v: (
        <span className="ei-line" data-testid="run-status">
          <StatusIcon kind="run" status={run.status} size="sm" />
          {run.status.replace(/_/g, " ")}
        </span>
      ),
      tip: run.status,
    })),
    // Where a Run an extension created comes from (its Provenance): its
    // label, a click follows its link, then the extension's id.
    ...row(RUN_INFO.externalSource, run.provenance, () => ({
      k: "External source",
      v: (
        <span className="ei-line" data-testid="run-external-source-info">
          {followable(run.provenance!.link) ? (
            <a
              className="ei-src"
              href={run.provenance!.link}
              onClick={(e) => {
                e.preventDefault();
                followDeepLink(run.provenance!.link);
              }}
            >
              {run.provenance!.label}
              <ExternalLink size={11} strokeWidth={1.5} aria-hidden />
            </a>
          ) : (
            <span>{run.provenance!.label}</span>
          )}
          <span className="d-meta">{run.provenance!.extension}</span>
        </span>
      ),
      tip: `${run.provenance!.label} (${run.provenance!.extension}) · ${run.provenance!.link}`,
    })),
    ...row(RUN_INFO.harness, run.harness, () => ({
      k: "Harness",
      v: <span data-testid="run-harness">{run.harness}</span>,
      mono: true,
      tip: run.harness,
    })),
    // CORE-383: a Run sans dépôt says it has none, rather than no row at all.
    ...row(RUN_INFO.repo, run.target_repo || run.no_repo, () =>
      run.no_repo
        ? { k: "Repo", v: <span data-testid="run-no-repo">no repository</span>, tip: "No repository: its nodes work in a scratch folder" }
        : { k: "Repo", v: run.target_repo, mono: true },
    ),
    // Sandbox (#410): any sandboxed Run (full/minimal); an `off`/host Run has no row.
    ...row(RUN_INFO.sandbox, run.sandbox && run.sandbox !== "off", () => ({
      k: "Sandbox",
      v: <span data-testid="sandbox-badge">{run.sandbox}</span>,
      mono: true,
      tip: `Docker sandbox (${run.sandbox})`,
    })),
    // The Affectation (CORE-388): the Runner an extension provides the Run
    // runs on; a Run on the embedded Runner has no row. Its provider's name for
    // people (CORE-405), its id in the tip; a journal without a name shows the id.
    // How long its clone took beside (its folder, without a repository), and what it did with the Dépôt de
    // référence in the tip, when the Runner said.
    ...row(RUN_INFO.runner, run.runner, () => ({
      k: "Runner",
      v: (
        <span className="ei-line">
          <span data-testid="run-runner">{run.runner_name ?? run.runner}</span>
          {cloned && (
            <span className="d-meta" data-testid="run-cloned">
              {run.no_repo ? "ready" : "cloned"} in {cloned}
            </span>
          )}
        </span>
      ),
      mono: true,
      tip: [
        run.runner_name,
        run.runner,
        run.runner_workspace,
        run.runner_reference && `reference repository ${run.runner_reference}`,
      ]
        .filter(Boolean)
        .join(" · "),
    })),
    // CORE-378: Dates relatives, long, exact on hover.
    // API 0.46: a Run waiting for a Runner, or stopped while it waited, was
    // created and nothing of it started; one that waited started when it left
    // the queue, its wait said beside.
    ...row(RUN_INFO.started, start.at, () => ({
      k: start.label,
      v: (
        <span className="ei-line">
          <RelativeDate at={start.at} form="long" focusable fallback={start.at} data-testid="run-started" />
          {waited && (
            <span className="d-meta" data-testid="run-waited">
              waited {waited} for a Runner
            </span>
          )}
        </span>
      ),
      tip: "",
    })),
    ...row(RUN_INFO.lastActivity, lastActivity, () => ({
      k: "Last activity",
      v: <RelativeDate at={lastActivity} form="long" focusable data-testid="run-last-activity" />,
      tip: "",
    })),
    ...row(RUN_INFO.ended, run.completed_at, () => ({
      k: "Ended",
      v: <RelativeDate at={run.completed_at} form="long" focusable fallback={run.completed_at} data-testid="run-ended" />,
      tip: "",
    })),
    ...row(RUN_INFO.trigger, run.triggered_by, () => ({
      k: "Trigger",
      v: <span data-testid="run-trigger">{triggerName ?? run.triggered_by}</span>,
      mono: triggerName === null,
      tip: run.triggered_by ?? undefined,
    })),
  ];
  const sourceMarks = source.drift ? marks(RUN_INFO.source) : null;
  if (rows.length === 0 && !sourceMarks) return null;
  return (
    <Section title="Run">
      {rows.length > 0 && <KeyValue rows={rows} />}
      {sourceMarks && <SourceBlock run={run} source={source} marks={sourceMarks} />}
    </Section>
  );
}
