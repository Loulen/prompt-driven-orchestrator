import type { ReviewComment } from "../../shared/generated/ReviewComment";
import type { Anchor } from "./drafts";

/** CORE-239: what a sent card needs to say a comment is held on its way to the manager. */
export interface SentDelivery {
  /** The Run's `has_manager`; `undefined` when not known. */
  managerRunning?: boolean;
  runHref: string;
  onResend?: () => void;
  resending: boolean;
  resendCount: number;
  resendRefused?: string;
}

/** What the page hands every card to act on comments (#750). */
export interface ReviewCommentsApi {
  /** Draft key currently opened for edit (its card becomes the editor). */
  editingKey: string | null;
  /** Draft keys travelling in a send right now. */
  sendingKeys: ReadonlySet<string>;
  /** The in-flight send has to start the manager first. */
  startingManager: boolean;
  /** `Fork point → Run tip` for the sent card's footer. */
  pairLabel: string;
  sendDisabledReason: string | null;
  /** CORE-205: why the caller may not send on this Run; the Send buttons stay, greyed. */
  sendRefused?: string;
  saveNew: (anchor: Anchor, text: string) => void;
  sendNew: (anchor: Anchor, text: string) => void;
  editDraft: (key: string) => void;
  updateDraft: (key: string, text: string) => void;
  cancelEdit: () => void;
  deleteDraft: (key: string) => void;
  /** Sends the text on screen when the draft is being edited (CORE-703). */
  sendDraft: (key: string) => void;
  /** CORE-703: the text on screen in the draft's editor; `null` once that editor is gone. */
  noteTyped: (key: string, text: string | null) => void;
  /** The `+` landed on a sent comment: nothing to open, the page explains. */
  sentLineClicked: () => void;
  /** #751: the human's decision on a sent comment. */
  resolve: (comment: ReviewComment) => void;
  reopen: (comment: ReviewComment) => void;
  /** CORE-205: why the caller may not resolve / reopen `comment`, absent when allowed. */
  resolveRefused: (comment: ReviewComment) => string | undefined;
  reopenRefused: (comment: ReviewComment) => string | undefined;
  /** Comment ids with a Resolve / Reopen in flight. */
  deciding: ReadonlySet<string>;
  /** Unread replies of a comment in this browser (0 = all seen). */
  unreadOf: (comment: ReviewComment) => number;
  /** Comment ids whose reply just landed live (outline flash). */
  flashing: ReadonlySet<string>;
  markSeen: (comment: ReviewComment) => void;
  /** Eye toggle: false hides resolved cards (their anchor dot stays). */
  showResolved: boolean;
  /** #752: false hides the outdated cards (counts stay). */
  showOutdated: boolean;
  /** #752: the label of the ref a sent comment was written against (its anchored side). */
  writtenOnLabel: (comment: ReviewComment) => string;
  /** CORE-239: whether the manager runs, and « Send again » for the comments it left unanswered. */
  delivery: SentDelivery;
}
