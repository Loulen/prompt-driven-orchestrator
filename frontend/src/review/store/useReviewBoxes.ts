import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import type { DiffFile } from "../../shared/generated/DiffFile";
import { addDraft, repoOf, updateDraft, wipKey, writeWip } from "../model/drafts";
import type { Anchor, ReviewDraft, ReviewScope } from "../model/drafts";
import { createBoxMemory, placeOf } from "../model/openBoxes";
import type { NewBox } from "../model/openBoxes";
import type { ReviewCommentState } from "./useReviewCommentState";
import type { Load } from "./useReviewDiff";
import { TYPING_PAUSE_MS } from "./useReviewKeyboard";

const FILE_GONE = "This file is no longer in the diff. Your comment is kept as a draft.";
const PAIR_GONE = "This comparison is no longer available. Your comment is kept as a draft.";

interface Args {
  runId: string;
  /** The pair on display, in its repository. */
  scope: ReviewScope;
  shown: Load;
  files: DiffFile[];
  isArchived: boolean;
  state: ReviewCommentState;
  /** Unfolds the files only the default folding hides (`useReviewLayout`). */
  unfoldDefault: (paths: string[]) => void;
  /** Called right before another diff takes the place of the one on screen (`useReviewDiff`). */
  beforeShowRef: MutableRefObject<() => void>;
  /** Keeps an editor in view while the cards of a new diff settle (`useReviewLayout`). */
  keepInView: (find: () => HTMLElement | undefined) => void;
}

/**
 * The boxes a person types in (CORE-725): the new comments open under a line,
 * at most one per file, and what every box holds, the draft being edited
 * included (`state.editingKey`). The page keeps them, the diff view only
 * displays them: a new diff or a file text that arrives mounts that view again,
 * and each box comes back with its text, its caret and the keyboard.
 *
 * A diff without the box's file, another pair after a reload, or an archived
 * Run leaves the box nowhere to be: its text is kept as a draft and the page
 * says so. The person picking another pair closes the boxes (`closeAll`).
 *
 * The box the person is at stays in view under the new diff, wherever its line
 * went. One closed under their hands leaves the page's shortcuts quiet until
 * they stop typing (`quietUntil`).
 */
export function useReviewBoxes({ runId, scope, shown, files, isArchived, state, unfoldDefault, beforeShowRef, keepInView }: Args) {
  const [newBoxes, setNewBoxes] = useState<NewBox[]>([]);
  const [memory] = useState(createBoxMemory);
  const quietUntil = useRef(0);
  const { drafts, changeDrafts, editingKey, setEditingKey, showToast } = state;

  /** The gestures that end a box go through here: none of its text comes back. */
  const closeBox = useCallback(
    (id: string) => {
      memory.forget(id);
      setNewBoxes((open) => (open.some((b) => b.id === id) ? open.filter((b) => b.id !== id) : open));
      setEditingKey((key) => (key === id ? null : key));
    },
    [memory, setEditingKey],
  );

  /** Opens a new comment under a line; it takes the place of the one open in the same file. */
  const openNew = useCallback(
    (anchor: Anchor, shownIn: object) => {
      const id = wipKey(runId, anchor, scope);
      for (const b of newBoxes) if (b.anchor.path === anchor.path && b.id !== id) memory.forget(b.id);
      memory.focus(id);
      setNewBoxes([...newBoxes.filter((b) => b.anchor.path !== anchor.path), { id, anchor, scope, shownIn }]);
    },
    [runId, scope, newBoxes, memory],
  );

  /** Edits a draft, instead of the one being edited. */
  const openDraft = useCallback(
    (key: string) => {
      const replaced = drafts.find((d) => d.key === editingKey && d.key !== key);
      if (replaced) {
        memory.forget(replaced.key);
        writeWip(wipKey(runId, replaced, replaced), "");
      }
      setEditingKey(key);
    },
    [runId, drafts, editingKey, memory, setEditingKey],
  );

  const closeAll = useCallback(() => {
    for (const b of newBoxes) closeBox(b.id);
    if (editingKey !== null) closeBox(editingKey);
  }, [newBoxes, editingKey, closeBox]);
  // Back / forward shows another pair: the person's choice, like the pickers.
  useEffect(() => {
    window.addEventListener("popstate", closeAll);
    return () => window.removeEventListener("popstate", closeAll);
  }, [closeAll]);

  /** The text of a box with nowhere to be becomes its draft; whether a draft holds it. */
  const keepAsDraft = useCallback(
    (id: string, anchor: Anchor, pair: ReviewScope, draft?: ReviewDraft): boolean => {
      if (memory.hasKeyboard(id)) quietUntil.current = performance.now() + TYPING_PAUSE_MS;
      const text = memory.get(id)?.text ?? "";
      const typed = text.trim().length > 0;
      if (typed && !draft) changeDrafts((d) => addDraft(d, anchor, pair, text));
      if (typed && draft && text !== draft.text) changeDrafts((d) => updateDraft(d, id, text));
      writeWip(wipKey(runId, anchor, pair), "");
      closeBox(id);
      return typed || draft !== undefined;
    },
    [memory, changeDrafts, runId, closeBox],
  );

  // Settles the open boxes on what the page shows now. Before the paint, so the
  // keyboard is never nowhere between two diffs.
  const editing = drafts.find((d) => d.key === editingKey);
  useLayoutEffect(() => {
    const whyGone = (anchor: Anchor, pair: ReviewScope): string | null => {
      if (isArchived) return FILE_GONE;
      if (pair.from !== scope.from || pair.to !== scope.to || repoOf(pair) !== repoOf(scope)) return PAIR_GONE;
      return shown.kind === "ready" && placeOf(anchor, files) === "gone" ? FILE_GONE : null;
    };
    const boxes = newBoxes.map((b) => ({ id: b.id, anchor: b.anchor, pair: b.scope, draft: undefined as ReviewDraft | undefined }));
    if (editing) {
      const { path, side, line } = editing;
      boxes.push({ id: editing.key, anchor: { path, side, line }, pair: editing, draft: editing });
    }
    const still: string[] = [];
    for (const { id, anchor, pair, draft } of boxes) {
      const why = whyGone(anchor, pair);
      if (why === null) still.push(anchor.path);
      // eslint-disable-next-line react-hooks/set-state-in-effect -- once per box left nowhere to be: it closes, and its text moves to the drafts.
      else if (keepAsDraft(id, anchor, pair, draft)) showToast(why);
    }
    if (shown.kind === "ready") unfoldDefault(still);
  }, [shown, files, scope, isArchived, newBoxes, editing, keepAsDraft, showToast, unfoldDefault]);

  /** The box the person was at as the diff changed. */
  const heldBox = useRef<string | undefined>(undefined);
  useEffect(() => {
    beforeShowRef.current = () => {
      heldBox.current = memory.inUse();
    };
  }, [beforeShowRef, memory]);
  useLayoutEffect(() => {
    const id = heldBox.current;
    heldBox.current = undefined;
    if (id !== undefined) keepInView(() => memory.editorOf(id));
  }, [shown, memory, keepInView]);

  return { memory, quietUntil, newBoxes, openNew, openDraft, closeBox, closeAll };
}

export type ReviewBoxes = ReturnType<typeof useReviewBoxes>;
