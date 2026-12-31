import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useLocationContext } from "../../shared/extensions/catalogue";
import type { ReviewComposerContext } from "../../shared/extensions/contract";
import { useCompletion, type CompletionItem } from "../../shared/extensions/useCompletion";
import type { RefPair } from "../../run/model/runRefs";
import type { Anchor } from "../model/drafts";
import { anchorLabel, readWip, sideLabel, writeWip } from "../model/drafts";
import type { BoxMemory } from "../model/openBoxes";
import CompletionList from "./CompletionList";
import ReviewMarkdown from "./ReviewMarkdown";
import { Refusable } from "./commentBits";

/**
 * The inline comment editor of the Review page (#750), opened under a diff line
 * from the `+` widget (new comment) or from a draft card (edit). Draft-first:
 * **Save draft** is the primary action (⌘/Ctrl+Enter), **Send now** the quick
 * path for a single remark, **Cancel** (Esc) closes. Write | Preview tabs render
 * the markdown the manager will read.
 *
 * The half-typed text is mirrored to `sessionStorage` under `wipKey` on every
 * keystroke and cleared on save/cancel, so a stray reload never loses a remark.
 *
 * CORE-725: the diff view mounts this editor again at each new diff, in the
 * middle of a word. The page's `memory` holds its text, caret, tab and keyboard
 * under `boxId`; the editor starts from them and never forgets them itself: the
 * gestures that close the box do.
 *
 * CORE-63: the extensions' sources of completion (`review/composer`) open their
 * list on their trigger; the list takes the arrows, Enter, Tab and Escape while
 * it is open. Without a source, the editor is unchanged.
 */

interface Props {
  anchor: Anchor;
  /** The pair the comment is written against: the sources of completion receive it. */
  pair: RefPair;
  /** Editing an existing draft: its current text. */
  initial?: string;
  /** The box this editor is on screen for, and where the page keeps what it holds. */
  boxId: string;
  memory: BoxMemory;
  /** The sessionStorage key of the work-in-progress text. */
  wipKey: string;
  /** Null when sending is allowed; else the reason shown as the button's title. */
  sendDisabledReason: string | null;
  /** CORE-205: why the caller may not send on this Run: Send now stays, greyed. */
  sendRefused?: string;
  onSave: (text: string) => void;
  onSend: (text: string) => void;
  onCancel: () => void;
}

export default function CommentEditor({ anchor, pair, initial, boxId, memory, wipKey, sendDisabledReason, sendRefused, onSave, onSend, onCancel }: Props) {
  const refused = sendDisabledReason ? undefined : sendRefused;
  const [text, setText] = useState<string>(() => memory.get(boxId)?.text ?? initial ?? readWip(wipKey));
  const [tab, setTab] = useState(() => memory.get(boxId)?.tab ?? "write");
  const show = (next: typeof tab) => {
    setTab(next);
    memory.showTab(boxId, next);
  };
  const ref = useRef<HTMLTextAreaElement | null>(null);
  const editing = initial !== undefined;
  const composerExtra = useMemo(
    () => ({ review: { from: pair.from, to: pair.to }, anchor: { path: anchor.path, side: anchor.side, line: anchor.line } }),
    [pair.from, pair.to, anchor.path, anchor.side, anchor.line],
  );
  const composerContext = useLocationContext<ReviewComposerContext>("review/composer", composerExtra);
  const completion = useCompletion("review/composer", composerContext);

  const root = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => memory.show(boxId, root.current!), [memory, boxId]);
  // As the field enters the page and right before it leaves it: no key is lost in between.
  const field = useCallback(
    (el: HTMLTextAreaElement) => {
      ref.current = el;
      const leave = memory.enter(boxId, el);
      return () => {
        ref.current = null;
        leave();
      };
    },
    [memory, boxId],
  );

  const change = (v: string) => {
    setText(v);
    writeWip(wipKey, v);
    memory.type(boxId, v);
  };
  const clearWip = () => writeWip(wipKey, "");
  const pickSuggestion = (item: CompletionItem) => {
    const done = completion.pick(text, item);
    if (!done) return;
    change(done.text);
    window.setTimeout(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(done.caret, done.caret);
    }, 0);
  };
  const canSubmit = text.trim().length > 0;

  const save = () => {
    if (!canSubmit) return;
    clearWip();
    onSave(text);
  };
  const send = () => {
    if (!canSubmit || sendDisabledReason || refused) return;
    clearWip();
    onSend(text);
  };
  const cancel = () => {
    clearWip();
    onCancel();
  };

  return (
    <div
      ref={root}
      // Brought into view, it clears the file's sticky header and the send bar.
      className="rv-ct scroll-mt-10 scroll-mb-12"
      data-testid="review-comment-editor"
      data-anchor={anchorLabel(anchor)}
    >
      <div className="rv-ct__head rv-ct__head--open">
        <span className="font-medium text-text-2">{editing ? "Edit draft" : "New comment"}</span>
        <span className="rv-ct__fit font-mono text-text-3 text-2xs" title={`${anchorLabel(anchor)} · ${sideLabel(anchor.side)}`}>
          {anchorLabel(anchor)} · {sideLabel(anchor.side)}
        </span>
        <span className="ml-auto inline-flex overflow-hidden rounded border border-line-strong" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "write"}
            onClick={() => show("write")}
            data-testid="review-editor-write"
            className={`text-2xs cursor-pointer px-2 py-px ${tab === "write" ? "bg-surface-2 text-text" : "text-text-3 hover:text-text-2"}`}
          >
            Write
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "preview"}
            onClick={() => show("preview")}
            data-testid="review-editor-preview"
            className={`text-2xs cursor-pointer border-l border-line-strong px-2 py-px ${tab === "preview" ? "bg-surface-2 text-text" : "text-text-3 hover:text-text-2"}`}
          >
            Preview
          </button>
        </span>
      </div>

      {tab === "write" ? (
        <textarea
          ref={field}
          value={text}
          onChange={(e) => {
            change(e.target.value);
            completion.update(e.target.value, e.target.selectionStart ?? e.target.value.length);
          }}
          onClick={(e) => completion.update(e.currentTarget.value, e.currentTarget.selectionStart ?? 0)}
          onBlur={completion.close}
          onKeyUp={(e) => {
            // The caret moved without a change: the list follows it.
            if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) {
              completion.update(e.currentTarget.value, e.currentTarget.selectionStart ?? 0);
            }
          }}
          onKeyDown={(e) => {
            if (completion.onKeyDown(e, pickSuggestion)) return;
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              cancel();
            } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && !e.nativeEvent.isComposing) {
              e.preventDefault();
              save();
            }
          }}
          placeholder="Leave a comment for the manager… Markdown supported."
          data-testid="review-editor-text"
          className="block w-full resize-y border-0 border-b border-line bg-surface-0 px-2.5 py-2 text-md leading-[1.45] text-text outline-none focus:shadow-[inset_0_-1px_0_var(--primary)]"
          style={{ minHeight: 72, fontFamily: "inherit" }}
        />
      ) : (
        <div
          className="artifact-markdown border-b border-line px-2.5 py-2 text-md leading-[1.45] text-text [&_ol]:list-decimal [&_ol]:pl-5 [&_ul]:list-disc [&_ul]:pl-5"
          style={{ minHeight: 72 }}
          data-testid="review-editor-preview-body"
        >
          {text.trim() ? (
            <ReviewMarkdown text={text} />
          ) : (
            <span className="italic text-text-3">Nothing to preview</span>
          )}
        </div>
      )}

      {tab === "write" && <CompletionList completion={completion} textarea={ref} onPick={pickSuggestion} />}

      <div className="rv-ct__foot rv-ct__foot--wrap">
        <span className="ml-auto inline-flex gap-1.5">
          <button
            type="button"
            onClick={cancel}
            title="Cancel (Esc)"
            data-testid="review-editor-cancel"
            className="d-btn d-btn--ghost d-btn--sm"
          >
            Cancel
          </button>
          <Refusable reason={refused} label="Send now">
            <button
              type="button"
              onClick={refused ? undefined : send}
              disabled={!refused && (!canSubmit || !!sendDisabledReason)}
              aria-disabled={refused ? true : undefined}
              title={refused ? undefined : (sendDisabledReason ?? "Save as draft and send this one comment now")}
              data-testid="review-editor-send"
              className="d-btn d-btn--sm"
            >
              Send now
            </button>
          </Refusable>
          <button
            type="button"
            onClick={save}
            disabled={!canSubmit}
            title="Save as draft (Ctrl+Enter); Markdown"
            data-testid="review-editor-save"
            className="d-btn d-btn--primary d-btn--sm"
          >
            {editing ? "Update draft" : "Save draft"}
          </button>
        </span>
      </div>
    </div>
  );
}

