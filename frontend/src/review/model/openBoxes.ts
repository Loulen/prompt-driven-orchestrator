import type { DiffFile } from "../../shared/generated/DiffFile";
import type { DiffHunk } from "../../shared/generated/DiffHunk";
import { filePath } from "../../run/model/runRefs";
import type { Anchor, ReviewScope } from "./drafts";

// The boxes a person types in on the Review page (CORE-725): a new comment, or
// a draft being edited. The diff view that shows a box is mounted again at each
// new diff and each file text that arrives, so what is typed lives here, out of
// the view, under the box's id (`wipKey` of a new comment, `key` of a draft).

/** The open box of a new comment. */
export interface NewBox {
  id: string;
  anchor: Anchor;
  /** The pair it is written against, in its repository. */
  scope: ReviewScope;
  /**
   * The mounted diff view it was opened in: a line of context unfolded by hand
   * is in no hunk, yet the box stays under it as long as that view lasts.
   */
  shownIn: object;
}

/** Whether the hunks show the line of `anchor`: its **number**, on its side. */
export function showsLine(hunks: DiffHunk[], anchor: Anchor): boolean {
  return hunks.some((h) => h.lines.some((l) => (anchor.side === "old" ? l.old_no : l.new_no) === anchor.line));
}

/** Where a box goes on a diff: under its line, at the top of its file, or nowhere. */
export function placeOf(anchor: Anchor, files: DiffFile[]): "line" | "top" | "gone" {
  const file = files.find((f) => filePath(f) === anchor.path);
  if (!file) return "gone";
  return showsLine(file.hunks, anchor) ? "line" : "top";
}

/** What a box holds, from its opening to the gesture that closes it. */
export interface TypedText {
  text: string;
  /** The selection of its field; `null` before the field was first on screen. */
  caret: [number, number] | null;
  tab: "write" | "preview";
  /** The keyboard was in its field when that field last left the page. */
  hasKeyboard: boolean;
}

/**
 * What the open boxes hold, by box id, and their fields on screen. Not a React
 * state: a key typed renders its editor only, never the whole page.
 */
export interface BoxMemory {
  get: (id: string) => TypedText | undefined;
  type: (id: string, text: string) => void;
  showTab: (id: string, tab: TypedText["tab"]) => void;
  /**
   * The box's field is on the page: it takes its caret back, and the keyboard
   * if it had it (a box just opened takes it). Returns what to call right
   * before the field leaves the page.
   */
  enter: (id: string, field: HTMLTextAreaElement) => () => void;
  /** Puts the keyboard in the box's field, if it is on screen. */
  focus: (id: string) => void;
  /** The box's editor is on the page, whatever its tab. Returns what to call as it leaves. */
  show: (id: string, editor: HTMLElement) => () => void;
  /** Whether the person sees the box: not in a folded file. */
  isShown: (id: string) => boolean;
  /** The box's editor, while it is on the page. */
  editorOf: (id: string) => HTMLElement | undefined;
  /** The box the person is at: the one with the keyboard, else one the page shows. */
  inUse: () => string | undefined;
  /** Whether the keyboard is in the box's field, or was when that field left the page. */
  hasKeyboard: (id: string) => boolean;
  /** The box is closed: nothing of it comes back. */
  forget: (id: string) => void;
}

/** Whether some of `el` shows in the part of the page that scrolls. */
function isInView(el: HTMLElement): boolean {
  const box = el.getBoundingClientRect();
  const main = (el.closest(".rv-main") ?? document.documentElement).getBoundingClientRect();
  return box.bottom > main.top && box.top < main.bottom;
}

export function createBoxMemory(): BoxMemory {
  const typed = new Map<string, TypedText>();
  const fields = new Map<string, HTMLTextAreaElement>();
  const shown = new Map<string, HTMLElement>();
  /** Changes an open box; a closed one stays forgotten. */
  const change = (id: string, part: Partial<TypedText>) => {
    const box = typed.get(id);
    if (box) typed.set(id, { ...box, ...part });
  };
  return {
    get: (id) => typed.get(id),
    type: (id, text) => change(id, { text }),
    showTab: (id, tab) => change(id, { tab }),
    enter: (id, field) => {
      const kept = typed.get(id);
      if (!kept) typed.set(id, { text: field.value, caret: null, tab: "write", hasKeyboard: true });
      fields.set(id, field);
      if (kept?.caret) field.setSelectionRange(...kept.caret);
      if (!kept || kept.hasKeyboard) field.focus();
      return () => {
        if (fields.get(id) === field) fields.delete(id);
        change(id, {
          caret: [field.selectionStart, field.selectionEnd],
          hasKeyboard: field.ownerDocument.activeElement === field,
        });
      };
    },
    focus: (id) => fields.get(id)?.focus(),
    show: (id, editor) => {
      shown.set(id, editor);
      return () => {
        if (shown.get(id) === editor) shown.delete(id);
      };
    },
    isShown: (id) => shown.has(id),
    editorOf: (id) => shown.get(id),
    inUse: () => {
      const open = [...shown];
      const box = open.find(([, el]) => el.contains(el.ownerDocument.activeElement)) ?? open.find(([, el]) => isInView(el));
      return box?.[0];
    },
    hasKeyboard: (id) => {
      const field = fields.get(id);
      return field ? field.ownerDocument.activeElement === field : (typed.get(id)?.hasKeyboard ?? false);
    },
    forget: (id) => {
      typed.delete(id);
    },
  };
}
