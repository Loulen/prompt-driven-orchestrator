import { Archive, FolderX } from "lucide-react";
import { filePath } from "../../run/model/runRefs";
import ReviewFileCard from "./ReviewFileCard";
import ReviewSendBar from "./ReviewSendBar";
import type { DiffFile } from "../../shared/generated/DiffFile";
import type { ViewMode } from "../../run/model/runRefs";
import type { ReviewCommentsApi } from "../model/commentsApi";
import type { ReviewDraft, ReviewScope } from "../model/drafts";
import type { ReviewEntry } from "../model/entries";
import type { Load } from "../store/useReviewDiff";

interface Props {
  runId: string;
  /** The pair on display, in its repository (CORE-384). */
  pair: ReviewScope;
  isArchived: boolean;
  sameRef: boolean;
  current: Load;
  reload: () => void;
  files: DiffFile[];
  effectiveView: ViewMode;
  collapsedSet: Set<string>;
  toggleFile: (path: string) => void;
  /** Files marked « Viewed » for this pair, and the mark's toggle. */
  viewed: Set<string>;
  toggleViewed: (path: string) => void;
  registerEl: (path: string, el: HTMLDivElement | null) => void;
  entriesByPath: Map<string, ReviewEntry[]>;
  commentsApi: ReviewCommentsApi;
  /** What « Send all » sends: this pair's drafts, then those of the other repositories (CORE-384). */
  sendDrafts: ReviewDraft[];
  sentCount: number;
  sendingKeys: ReadonlySet<string>;
  managerRunning: boolean;
  sendDisabledReason: string | null;
  /** CORE-384: the repository of a draft of another repository, as the send bar names it. */
  otherRepoOf?: (draft: ReviewDraft) => string | null;
  /** Show a draft, in its repository and pair. */
  jumpToDraft: (draft: ReviewDraft) => void;
  send: (keys: string[]) => Promise<void>;
}

/**
 * The body of the Review page (#749): an archived Run, a pair with nothing to
 * compare, the loading and error states, no changes, or every file card of the
 * diff followed by the sticky send bar of the pair's drafts (#750).
 */
export default function ReviewDiffBody({
  runId,
  pair,
  isArchived,
  sameRef,
  current,
  reload,
  files,
  effectiveView,
  collapsedSet,
  toggleFile,
  viewed,
  toggleViewed,
  registerEl,
  entriesByPath,
  commentsApi,
  sendDrafts,
  sentCount,
  sendingKeys,
  managerRunning,
  sendDisabledReason,
  otherRepoOf,
  jumpToDraft,
  send,
}: Props) {
  return (
    <>
      {isArchived ? (
        <EmptyState
          testId="review-archived"
          icon={<Archive size={22} className="text-text-3" />}
          title="Diff not preserved for archived runs"
          hint="The run branch was deleted when the run was archived."
        />
      ) : current.kind === "no_repo" ? (
        <EmptyState
          testId="review-no-repo"
          icon={<FolderX size={22} className="text-text-3" />}
          title="This Run has no repository"
          hint="It worked in a scratch folder: no branch, no diff to review. Its artifacts are on the Run."
        />
      ) : sameRef ? (
        <EmptyState
          testId="review-empty"
          icon={<span className="text-text-3 text-xl">≡</span>}
          title="Nothing to compare"
          hint="Source and destination are the same ref. Pick another destination."
        />
      ) : current.kind === "none" ? (
        <div className="px-4 py-10 text-center text-text-3 text-xs" data-testid="review-loading">
          Loading diff…
        </div>
      ) : current.kind === "error" ? (
        <div className="flex flex-col items-center gap-2 px-4 py-14 text-center" data-testid="review-error">
          <div className="text-text-3 text-sm">
            {current.status === 404 ? "Run branch not found" : "Could not load the diff"}
          </div>
          <div className="text-text-3 text-xs">
            {current.message}
          </div>
          <button
            type="button"
            onClick={reload}
            className="d-btn d-btn--sm mt-1"
          >
            Retry
          </button>
        </div>
      ) : files.length === 0 ? (
        <EmptyState
          testId="review-empty"
          icon={<span className="text-text-3 text-xl">≡</span>}
          title="No changes"
          hint="The two refs have identical trees."
        />
      ) : (
        <>
          {files.map((f) => {
            const p = filePath(f);
            return (
              <ReviewFileCard
                // The diff's key: a card holds the text of its file at the refs
                // of one loaded diff, never under the hunks of the next.
                key={`${current.kind === "ready" ? current.key : ""}|${p}`}
                runId={runId}
                file={f}
                pair={pair}
                view={effectiveView}
                collapsed={collapsedSet.has(p)}
                onToggle={() => toggleFile(p)}
                viewed={viewed.has(p)}
                onViewed={() => toggleViewed(p)}
                registerEl={registerEl}
                entries={entriesByPath.get(p)}
                comments={commentsApi}
              />
            );
          })}
          <ReviewSendBar
            drafts={sendDrafts}
            sentCount={sentCount}
            sending={sendingKeys.size > 0}
            managerRunning={managerRunning}
            sendDisabledReason={sendDisabledReason}
            sendRefused={commentsApi.sendRefused}
            otherRepoOf={otherRepoOf}
            onJump={jumpToDraft}
            onSendAll={() => void send(sendDrafts.map((d) => d.key))}
          />
          <div className="h-[calc(40vh/var(--app-zoom,1))]" />
        </>
      )}
    </>
  );
}

function EmptyState({
  testId,
  icon,
  title,
  hint,
}: {
  testId: string;
  icon: React.ReactNode;
  title: string;
  hint: string;
}) {
  return (
    <div className="flex flex-col items-center gap-1 px-4 pt-20 text-center" data-testid={testId}>
      <div className="mb-1">{icon}</div>
      <div className="text-text-3 text-sm">
        {title}
      </div>
      <div className="text-text-3 text-xs">
        {hint}
      </div>
    </div>
  );
}
