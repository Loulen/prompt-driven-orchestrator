import { History } from "lucide-react";
import { plural } from "../model/commentStatus";
import type { ReviewEntry } from "../model/entries";
import DraftEditor from "./DraftEditor";
import NewCommentEditor from "./NewCommentEditor";
import type { ReviewCommentsApi } from "../model/commentsApi";
import type { NewBox } from "../model/openBoxes";

interface Props {
  runId: string;
  comments: ReviewCommentsApi;
  /** #752: the sent entries whose line changed on the displayed destination. */
  outdatedEntries: ReviewEntry[];
  /** #752: the drafts whose line the displayed hunks no longer show. */
  orphanDrafts: ReviewEntry[];
  /** CORE-725: the new comment being written under a line the diff no longer shows. */
  orphanBox?: NewBox;
  renderCard: (entry: ReviewEntry) => React.ReactNode;
}

/**
 * The comments of a file card that cannot sit under their line (#752): the
 * "N outdated comments" group, collapsed, and the drafts on a line that changed
 * — still editable, sendable, deletable —, the comment being written included.
 */
export default function FileCommentGroups({ runId, comments, outdatedEntries, orphanDrafts, orphanBox, renderCard }: Props) {
  const nOutdated = outdatedEntries.length;
  const nOrphans = orphanDrafts.length + (orphanBox ? 1 : 0);
  const showOutdated = comments.showOutdated;
  return (
    <>
      {nOutdated > 0 && (
        <div data-testid="review-outdated-group" data-hidden={showOutdated ? undefined : "true"} className="border-b border-line pb-1">
          <div className="mx-3 mt-2 flex items-center gap-2 text-text-3 text-xs">
            <span className="inline-flex items-center gap-1 text-st-skipped">
              <History size={10} /> {plural(nOutdated, "outdated comment")}
            </span>
            <span className="h-px flex-1 bg-line" />
            <span
              className="cursor-help"
              title="Its line changed between the destination it was written on and this one. Still answerable, still resolvable."
            >
              what is this?
            </span>
          </div>
          {showOutdated && outdatedEntries.map((e) => <div key={e.kind === "sent" ? e.comment.id : e.anchor.line}>{renderCard(e)}</div>)}
        </div>
      )}
      {nOrphans > 0 && (
        <div data-testid="review-orphan-drafts" className="border-b border-line pb-1">
          <div className="mx-3 mt-2 flex items-center gap-2 text-st-await text-xs">
            ✎ {plural(nOrphans, "draft")} on a line that changed
            <span className="h-px flex-1 bg-line" />
            <span className="cursor-help text-text-3" title="Drafts are never re-mapped: the line this draft was written under is no longer in the diff. Edit, send or delete it.">
              line changed
            </span>
          </div>
          {orphanDrafts.map((e) =>
            e.kind === "draft" && comments.editingKey === e.draft.key ? (
              <div key={e.draft.key} className="mx-3 my-2">
                <DraftEditor key={e.draft.key} runId={runId} draft={e.draft} comments={comments} />
              </div>
            ) : (
              <div key={e.kind === "draft" ? e.draft.key : e.anchor.line}>{renderCard(e)}</div>
            ),
          )}
          {orphanBox && (
            <div className="mx-3 my-2">
              <NewCommentEditor key={orphanBox.id} box={orphanBox} comments={comments} />
            </div>
          )}
        </div>
      )}
    </>
  );
}
