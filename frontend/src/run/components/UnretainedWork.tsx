import { useState } from "react";
import { ChevronDown, ChevronRight, FileDiff, GitCommitHorizontal } from "lucide-react";
import { Chip } from "../../shared/ui/kit";
import {
  branchOf,
  lossCounts,
  lossSummary,
  reasonText,
  repoName,
  type RepoLoss,
  type RunLoss,
} from "../model/retainedWork";

/** The lines of a repository shown before « + N more ». */
export const LINES_SHOWN = 4;

function shortId(runId: string): string {
  return runId.slice(-7);
}

/** One repository's loss: its name and branch, the reason, then its commits and files. */
function RepoVerdict({ runId, repo }: { runId: string; repo: RepoLoss }) {
  const [all, setAll] = useState(false);
  const lines = [
    ...repo.commits.map((c) => (
      <li key={`c-${c.sha}`} className="flex min-w-0 items-center gap-2" data-testid="unretained-commit">
        <GitCommitHorizontal size={12} strokeWidth={1.5} className="shrink-0 text-text-3" aria-hidden />
        <code className="d-code shrink-0">{c.sha.slice(0, 7)}</code>
        <span className="truncate text-text-2" title={c.subject}>
          {c.subject}
        </span>
      </li>
    )),
    ...repo.files.map((f) => (
      <li key={`f-${f}`} className="flex min-w-0 items-center gap-2" data-testid="unretained-file">
        <FileDiff size={12} strokeWidth={1.5} className="shrink-0 text-text-3" aria-hidden />
        <span className="truncate font-mono text-text-2" title={f}>
          {f}
        </span>
        <span className="ml-auto shrink-0 text-text-3">uncommitted</span>
      </li>
    )),
  ];
  const hidden = all ? 0 : Math.max(0, lines.length - LINES_SHOWN);
  const unreachable = repo.reason === "runner_unreachable";
  return (
    <div className="flex flex-col gap-1" data-testid="unretained-repo">
      <div className="flex min-w-0 items-center gap-2">
        <span className="shrink-0 font-mono text-text" title={repo.repo}>
          {repoName(repo.repo)}
        </span>
        {!unreachable && (
          <Chip mono title={branchOf(runId, repo)}>
            {branchOf(runId, repo)}
          </Chip>
        )}
      </div>
      <p className={unreachable ? "m-0 break-words text-st-await" : "m-0 break-words text-text-3"} data-testid="unretained-reason">
        {reasonText(repo)}
      </p>
      {lines.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-1 pl-3">
          {lines.slice(0, lines.length - hidden)}
          {hidden > 0 && (
            <li>
              <button
                type="button"
                className="cursor-pointer text-text-3 hover:text-text"
                onClick={() => setAll(true)}
                data-testid="unretained-more"
              >
                + {hidden} more
              </button>
            </li>
          )}
        </ul>
      )}
    </div>
  );
}

interface RunVerdictBlockProps {
  loss: RunLoss;
  /** The Run's name, else its id is enough. */
  name?: string;
  /** A descendant of the Run archived: it wears « child run ». */
  child?: boolean;
  /** It folds (several Runs listed); folded, it says its summary. */
  collapsible?: boolean;
  defaultOpen?: boolean;
}

/** What archiving would lose of one Run: its name, then each repository. */
export function RunVerdictBlock({ loss, name, child = false, collapsible = false, defaultOpen = true }: RunVerdictBlockProps) {
  const [open, setOpen] = useState(defaultOpen);
  const shown = !collapsible || open;
  const Chevron = open ? ChevronDown : ChevronRight;
  const heading = (
    <>
      {collapsible && <Chevron size={12} strokeWidth={1.75} className="shrink-0 text-text-3" aria-hidden />}
      <span className="truncate font-medium text-text">{name || loss.run_id}</span>
      <code className="shrink-0 font-mono text-text-3">{shortId(loss.run_id)}</code>
      {child && <Chip>child run</Chip>}
      {!shown && (
        <span className="truncate text-text-3" data-testid="unretained-summary">
          {lossSummary(lossCounts([loss]))}
        </span>
      )}
    </>
  );
  return (
    <section className="flex flex-col gap-1.5" data-testid="unretained-run" data-run-id={loss.run_id}>
      {collapsible ? (
        <button
          type="button"
          className="flex min-w-0 cursor-pointer items-center gap-1.5 text-left"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
          data-testid="unretained-toggle"
        >
          {heading}
        </button>
      ) : (
        <div className="flex min-w-0 items-center gap-1.5">{heading}</div>
      )}
      {shown && loss.repos.map((repo) => <RepoVerdict key={repo.repo} runId={loss.run_id} repo={repo} />)}
    </section>
  );
}

interface UnretainedWorkProps {
  losses: RunLoss[];
  /** The Runs archived: the others listed are their descendants (« child run »). */
  roots?: readonly string[];
  nameOf: (runId: string) => string | undefined;
  /** Which blocks open first: all (one Run, a cascade) or the first only (a bulk result). */
  open?: "all" | "first";
  "data-testid"?: string;
}

/**
 * What archiving would lose, by Run then by repository: the commits (short sha
 * and subject) and the uncommitted files, four lines then « + N more », and a
 * provided Runner that did not answer. Read from the body of a refused archive
 * (`409 work_not_retained`) or of its dry run; shared by the archive dialog and
 * the dialog of the refused archives.
 */
export default function UnretainedWork({ losses, roots, nameOf, open = "all", "data-testid": testId = "unretained-work" }: UnretainedWorkProps) {
  const collapsible = losses.length > 1;
  return (
    <div
      className="flex flex-col gap-3 rounded-md border border-st-failed/40 bg-st-failed/10 px-2.5 py-2 text-xs"
      data-testid={testId}
    >
      {losses.map((loss, i) => (
        <RunVerdictBlock
          key={loss.run_id}
          loss={loss}
          name={nameOf(loss.run_id)}
          child={roots !== undefined && !roots.includes(loss.run_id)}
          collapsible={collapsible}
          defaultOpen={open === "all" || i === 0}
        />
      ))}
    </div>
  );
}
