import { Pencil, Send, Trash2 } from "lucide-react";
import type { ReviewEntry } from "../model/entries";
import { anchorLabel } from "../model/drafts";
import { Badge, Refusable, Spinner } from "./commentBits";
import ReviewMarkdown from "./ReviewMarkdown";
import SentCard from "./SentCard";
import type { SentDelivery } from "../model/commentsApi";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";

/**
 * One review comment rendered under its diff line (#750): a **draft** card
 * (amber `✎ Draft`, edit / delete on hover, footer "Only in this browser until
 * sent" + `↗ Send to manager` always visible), a **sending** card (greyed,
 * spinner, "starting the manager…" when the send has to start it), or a
 * **sent** card. No edit, no delete on a sent comment: it is a Run event.
 *
 * #751 — the sent card is a **thread**: the agent's replies stack between the
 * body and the footer, one row per reply (author icon — person you, bot
 * manager, chip + id for a node —, time, an hourglass when the reply proposes a
 * resolution, a blue dot while unread). State is one icon plus a 2px left
 * border on the header: message-square open (blue), hourglass **Resolution
 * proposed** (amber), check-circle resolved (green); no filled pills, names
 * live in tooltips. The footer carries the decision: `Resolve` on an open or
 * proposed comment, `Reopen` on a resolved one — and on a proposal, where it
 * declines it and keeps the comment open for the agent. A resolved card
 * **collapses** to one line (icon · anchor · time · first words · reply count ·
 * resolved-by); its header click expands it. A reply that lands live flashes
 * the card's outline for two seconds.
 *
 * #752 — re-mapped comments (ADR-0067 §5). A **reported** card is identical to a
 * plain one; only when the line *number* differs does a discreet `↳ from R212`
 * chip sit in the header. An **outdated** card (its line changed on the displayed
 * destination) is collapsed by default — history glyph in the stale amber, state
 * icon, author, `R239 on <ref>`, time, first words, reply count, lock — and
 * expands to the **original hunk** first (the excerpt stored at send time, the
 * commented line in the stale tint, captioned with the ref it was written on),
 * then body, replies and the usual footer: outdated is a display property, not a
 * state, so Resolve / Reopen work as on any sent card.
 */

interface Props {
  entry: ReviewEntry;
  /** True while this draft travels in a send. */
  sending: boolean;
  /** The send is starting the manager first (message nuance while sending). */
  startingManager: boolean;
  /** Labels of the pair for the sent footer (`Fork point → Run tip`). */
  pairLabel: string;
  sendDisabledReason: string | null;
  /** CORE-205: why the caller may not send on this Run: Send stays, greyed. */
  sendRefused?: string;
  onEdit: () => void;
  onDelete: () => void;
  onSend: () => void;
  /** Sent cards only (CORE-725): folded to its header, and the header's click. */
  folded?: boolean;
  onToggle?: () => void;
  /** #751 — sent cards only. Replies this browser has not seen yet (the last N rows). */
  unread?: number;
  /** A reply just landed over the WebSocket: outline flash. */
  flash?: boolean;
  /** A Resolve / Reopen request is in flight for this comment. */
  deciding?: boolean;
  onResolve?: () => void;
  onReopen?: () => void;
  /** CORE-205 — sent cards only: why the caller may not resolve / reopen it. */
  resolveRefused?: string;
  reopenRefused?: string;
  /** The card was looked at (hovered, or in view for a moment): clear its unread dots. */
  onSeen?: () => void;
  /** #752 — sent cards only: the line changed on the displayed destination. `writtenOn` labels the ref it was written against. */
  outdated?: { writtenOn: string };
  /** #752 — sent cards only: the written line, when the reported number differs. */
  movedFrom?: number;
  /** CORE-239 — sent cards only: held on its way to the manager, and « Send again ». */
  delivery?: SentDelivery;
}

export default function CommentCard({
  entry,
  sending,
  startingManager,
  pairLabel,
  sendDisabledReason,
  sendRefused,
  onEdit,
  onDelete,
  onSend,
  folded = false,
  onToggle,
  unread = 0,
  flash = false,
  deciding = false,
  onResolve,
  onReopen,
  resolveRefused,
  reopenRefused,
  onSeen,
  outdated,
  movedFrom,
  delivery,
}: Props) {
  const label = anchorLabel(entry.anchor);
  const body = (text: string) => (
    <div
      className="artifact-markdown rv-ct__body [&_ol]:list-decimal [&_ol]:pl-5 [&_ul]:list-disc [&_ul]:pl-5"
      data-testid="review-comment-body"
    >
      <ReviewMarkdown text={text} />
    </div>
  );

  if (entry.kind === "sent") {
    return (
      <SentCard
        comment={entry.comment}
        label={label}
        body={body}
        pairLabel={pairLabel}
        folded={folded}
        onToggle={onToggle}
        unread={unread}
        flash={flash}
        deciding={deciding}
        onResolve={onResolve}
        onReopen={onReopen}
        resolveRefused={resolveRefused}
        reopenRefused={reopenRefused}
        onSeen={onSeen}
        outdated={outdated}
        movedFrom={movedFrom}
        delivery={delivery}
      />
    );
  }

  const d = entry.draft;
  // A send the run itself refuses keeps its own reason; else the caller's rights'.
  const refused = sendDisabledReason ? undefined : sendRefused;
  if (sending) {
    return (
      <div
        className="rv-ct rv-ct--muted"
        data-testid="review-comment"
        data-state="sending"
        data-anchor={label}
      >
        <div className="rv-ct__head rv-ct__head--open">
          <Badge kind="sent">
            <Spinner /> Sending
          </Badge>
          <span className="font-medium text-text-2">you</span>
          <span className="rv-ct__fit font-mono text-text-3 text-2xs" title={label}>
            {label}
          </span>
          <span className="text-text-3">· {startingManager ? "starting the manager…" : "handing over…"}</span>
        </div>
        {body(d.text)}
      </div>
    );
  }

  return (
    <div
      className="group rv-ct"
      data-testid="review-comment"
      data-state="draft"
      data-anchor={label}
    >
      <div className="rv-ct__head rv-ct__head--open">
        <Badge kind="draft">✎ Draft</Badge>
        <span className="font-medium text-text-2">you</span>
        <span className="rv-ct__fit font-mono text-text-3 text-2xs" title={label}>
          {label}
        </span>
        <span className="text-text-3">· <RelativeDate at={d.updated_at} form="long" /></span>
        <span className="ml-auto inline-flex gap-0.5 opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
          <button
            type="button"
            onClick={onEdit}
            title="Edit draft"
            data-testid="review-comment-edit"
            className="d-icon d-icon--sm"
          >
            <Pencil size={12} strokeWidth={1.5} />
          </button>
          <button
            type="button"
            onClick={onDelete}
            title="Delete draft"
            data-testid="review-comment-delete"
            className="d-icon d-icon--sm d-icon--danger"
          >
            <Trash2 size={12} strokeWidth={1.5} />
          </button>
        </span>
      </div>
      {body(d.text)}
      <div className="rv-ct__foot">
        <span className="rv-ct__fit" title="Only in this browser until sent.">Only in this browser until sent.</span>
        <span className="ml-auto">
          <Refusable reason={refused} label="Send to manager">
            <button
              type="button"
              onClick={refused ? undefined : onSend}
              disabled={!!sendDisabledReason}
              aria-disabled={refused ? true : undefined}
              title={refused ? undefined : (sendDisabledReason ?? "Send this comment to the manager (one message)")}
              data-testid="review-comment-send"
              className="d-btn d-btn--sm"
            >
              <Send size={11} strokeWidth={1.5} aria-hidden /> Send to manager
            </button>
          </Refusable>
        </span>
      </div>
    </div>
  );
}
