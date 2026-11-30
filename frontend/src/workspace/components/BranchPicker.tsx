/**
 * The quick pick of the source-branch field (#571, #802): a filter, the
 * default branche source (ADR draft-la-branche-source-par-defaut-est-
 * distante), the local and remote groups, and a footer saying how fresh the
 * list is.
 */

import { Cloud, GitBranch, Globe, HardDrive, Laptop, Search } from "lucide-react";
import type { BranchFetchError } from "../../shared/generated/BranchFetchError";
import type { BranchRef } from "../../shared/generated/BranchRef";
import type { DefaultSource } from "../../shared/generated/DefaultSource";
import { branchGap, highlightSegments } from "../model/branchSelect";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";
import { relativeLong } from "../../shared/ui/kit/relativeDateFormat";
import { GapChip } from "./SyncButton";

interface BranchPickerProps {
  query: string;
  onQueryChange: (query: string) => void;
  onSearchKeyDown: (e: React.KeyboardEvent) => void;
  /** The default branche source, when it matches the filter (0 or 1 row). */
  visibleDefault?: BranchRef[];
  defaultSource?: DefaultSource | null;
  visibleLocals: BranchRef[];
  visibleRemotes: BranchRef[];
  localCount: number;
  remoteCount: number;
  cursor: number;
  onHover: (index: number) => void;
  value: string;
  onPick: (name: string) => void;
  lastFetchAt: string | null;
  fetchError: BranchFetchError | null;
  fetching: boolean;
  testIdPrefix: string;
}

export function BranchPicker({
  query,
  onQueryChange,
  onSearchKeyDown,
  visibleDefault = [],
  defaultSource = null,
  visibleLocals,
  visibleRemotes,
  localCount,
  remoteCount,
  cursor,
  onHover,
  value,
  onPick,
  lastFetchAt,
  fetchError,
  fetching,
  testIdPrefix,
}: BranchPickerProps) {
  const empty = visibleDefault.length + visibleLocals.length + visibleRemotes.length === 0;
  const defaultCount = visibleDefault.length;
  return (
    <div
      className="absolute left-0 right-0 top-full z-50 mt-1 overflow-hidden rounded-md border border-line-strong bg-surface-2 shadow-xl"
      data-testid={`${testIdPrefix}-popover`}
    >
      <div className="flex items-center gap-2 border-b border-line px-2.5 py-2">
        <Search size={12} className="shrink-0 text-text-3" />
        <input
          autoFocus
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          onKeyDown={onSearchKeyDown}
          placeholder="Filter branches…"
          className="min-w-0 flex-1 bg-transparent text-text placeholder:text-text-3 focus:outline-none text-sm"
          data-testid={`${testIdPrefix}-search`}
          aria-label="Filter branches"
        />
        <span className="shrink-0 text-text-3 text-2xs">
          ↑↓ · ⏎ · esc
        </span>
      </div>

      <div className="max-h-64 overflow-y-auto" role="listbox">
        {empty && (
          <div
            className="px-2.5 py-3 text-text-3 text-xs"
            data-testid={`${testIdPrefix}-empty`}
          >
            No branch matches “{query}”.
          </div>
        )}
        <BranchGroup
          label="Default"
          kind={defaultSource?.kind === "local_head" ? "local" : "remote"}
          icon={defaultSource?.kind === "local_head" ? "disk" : "globe"}
          note={defaultNote(defaultSource)}
          rows={visibleDefault}
          offset={0}
          cursor={cursor}
          value={value}
          query={query}
          onPick={onPick}
          onHover={onHover}
          testIdPrefix={testIdPrefix}
        />
        <BranchGroup
          label="Local"
          kind="local"
          note="cut as they are"
          rows={visibleLocals}
          offset={defaultCount}
          cursor={cursor}
          value={value}
          query={query}
          onPick={onPick}
          onHover={onHover}
          testIdPrefix={testIdPrefix}
        />
        <BranchGroup
          label="Remote"
          kind="remote"
          rows={visibleRemotes}
          offset={defaultCount + visibleLocals.length}
          cursor={cursor}
          value={value}
          query={query}
          onPick={onPick}
          onHover={onHover}
          testIdPrefix={testIdPrefix}
        />
      </div>

      <div
        className="border-t border-line px-2.5 py-1.5 text-text-3 text-2xs"
        data-testid={`${testIdPrefix}-footer`}
      >
        {localCount} local · {remoteCount} remote · {fetchedLabel(lastFetchAt, fetchError, fetching)}
      </div>
    </div>
  );
}

/**
 * Laptop for a local branch, cloud for a remote-tracking ref — and the neutral
 * branch glyph when the kind is genuinely unknown (a value the repo no longer
 * lists, e.g. an edited Trigger's stored branch). Guessing from the name is never
 * an option: a *local* branch may be called `origin/x` (#571).
 */
export function KindIcon({ kind, size = 12 }: { kind?: "local" | "remote"; size?: number }) {
  const className = "shrink-0 text-text-3";
  if (kind === "remote") return <Cloud size={size} strokeWidth={1.5} className={className} aria-hidden />;
  if (kind === "local") return <Laptop size={size} strokeWidth={1.5} className={className} aria-hidden />;
  return <GitBranch size={size} strokeWidth={1.5} className={className} aria-hidden />;
}

/** What the Default group says of its one row. */
function defaultNote(source: DefaultSource | null): string | undefined {
  switch (source?.kind) {
    case "remote":
      return "remote default";
    case "fixed":
      return "fixed in the Project";
    case "local_head":
      return "no remote: local HEAD";
    default:
      return undefined;
  }
}

/** "fetched 3 min ago" · "fetched — failed" · "never fetched". */
function fetchedLabel(
  lastFetchAt: string | null,
  fetchError: BranchFetchError | null,
  fetching: boolean,
): string {
  if (fetching) return "fetching…";
  if (fetchError) return "fetched — failed";
  const age = relativeLong(lastFetchAt);
  return age ? `fetched ${age}` : "never fetched";
}

function BranchGroup({
  label,
  kind,
  icon,
  note,
  rows,
  offset,
  cursor,
  value,
  query,
  onPick,
  onHover,
  testIdPrefix,
}: {
  label: string;
  kind: "local" | "remote";
  /** The group's glyph when it is not its kind's (the Default group). */
  icon?: "globe" | "disk";
  /** A word on the group, after its count. */
  note?: string;
  rows: BranchRef[];
  /** Index of this group's first row in the flat navigable list. */
  offset: number;
  cursor: number;
  value: string;
  query: string;
  onPick: (name: string) => void;
  onHover: (index: number) => void;
  testIdPrefix: string;
}) {
  if (rows.length === 0) return null;
  return (
    <>
      <div
        className="flex items-center gap-1.5 px-2.5 pt-2 pb-1 uppercase tracking-wider text-text-3 text-2xs"
      >
        {icon === "globe" ? (
          <Globe size={10} strokeWidth={1.5} className="shrink-0 text-text-3" aria-hidden />
        ) : icon === "disk" ? (
          <HardDrive size={10} strokeWidth={1.5} className="shrink-0 text-text-3" aria-hidden />
        ) : (
          <KindIcon kind={kind} size={10} />
        )}
        {label}
        <span className="text-text-3">{rows.length}</span>
        {note && <span className="normal-case tracking-normal text-text-3">· {note}</span>}
      </div>
      {rows.map((branch, i) => {
        const index = offset + i;
        const isSelected = branch.name === value;
        const isCursor = index === cursor;
        return (
          <button
            key={`${label}-${branch.name}`}
            type="button"
            role="option"
            aria-selected={isSelected}
            onMouseDown={(e) => {
              e.preventDefault();
              onPick(branch.name);
            }}
            onMouseEnter={() => onHover(index)}
            className={`flex w-full items-center gap-2 px-2.5 py-1.5 text-left transition-colors ${
              isSelected ? "bg-selected" : isCursor ? "bg-surface-2" : ""
            }`}
            data-testid={`${testIdPrefix}-option`}
            data-branch={branch.name}
            data-cursor={isCursor ? "true" : undefined}
          >
            <KindIcon kind={branch.kind} />
            <span className="flex min-w-0 flex-1 flex-col leading-tight">
              <span
                className={`truncate font-mono ${isSelected ? "text-primary" : "text-text"} text-xs`}
              >
                {highlightSegments(branch.name, query).map((seg, s) => (
                  <span key={s} className={seg.match ? "text-primary" : undefined}>
                    {seg.text}
                  </span>
                ))}
              </span>
              {branch.last_commit_subject && (
                <span className="truncate text-text-3 text-2xs">
                  {branch.last_commit_subject}
                </span>
              )}
            </span>
            <GapChip gap={branchGap(branch)} />
            <RelativeDate
              at={branch.last_commit_at}
              dates={[{ label: "Last commit", at: branch.last_commit_at }]}
              className="shrink-0 text-text-3 text-2xs"
            />
          </button>
        );
      })}
    </>
  );
}
