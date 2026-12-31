/** The Settings surface's hooks: what a search finds, the Save shortcut, its guarded close. */

import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { isLeaving, requestLeave } from "../../../shared/extensions/closeGuard";
import { useIsBehind } from "../../../shared/lib/behindLayer";
import { SEARCH_HIT } from "./search";

/** What a search counts: the setting rows, and the other rows it finds (a tour). */
const HITS = `.set-row, [${SEARCH_HIT}]`;

/**
 * Under a search: how many rows show (setting rows, and the rows marked {@link SEARCH_HIT}),
 * and how many sections. A section with no row found and whose name is not found hides;
 * read from the page after each change.
 */
export function useFound(pagesRef: RefObject<HTMLDivElement | null>, active: boolean) {
  const [found, setFound] = useState({ rows: 0, sections: 1 });
  const measure = useCallback(() => {
    const pages = pagesRef.current;
    if (!pages) return;
    let sections = 0;
    for (const section of pages.querySelectorAll<HTMLElement>(".set-sec")) {
      const show = !active || !!section.dataset.labelMatch || !!section.querySelector(HITS);
      section.hidden = !show;
      if (show) sections += 1;
    }
    const rows = pages.querySelectorAll(HITS).length;
    setFound((current) =>
      current.rows === rows && current.sections === sections ? current : { rows, sections },
    );
  }, [pagesRef, active]);
  useLayoutEffect(measure);
  useEffect(() => {
    const pages = pagesRef.current;
    if (!active || !pages || typeof MutationObserver === "undefined") return;
    const observer = new MutationObserver(measure);
    observer.observe(pages, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, [pagesRef, active, measure]);
  return found;
}

/**
 * Ctrl+S (Cmd+S) runs `save` while the surface is open and in front (not behind New Run);
 * `null`: the shortcut does nothing.
 */
export function useSaveShortcut(open: boolean, save: (() => Promise<boolean>) | null) {
  const behind = useIsBehind();
  const saveNow = useRef(save);
  useLayoutEffect(() => {
    saveNow.current = save;
  });
  useEffect(() => {
    if (!open || behind) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "s" || !(event.ctrlKey || event.metaKey) || event.defaultPrevented) return;
      if (!saveNow.current) return;
      event.preventDefault();
      void saveNow.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, behind]);
}

/**
 * A close asked from outside (CORE-183: the gear of the top bar clicked again): each new
 * `closeRequest` takes the ✕'s path, `requestClose`, behind the dirty-draft guard.
 */
export function useCloseRequest(closeRequest: number, open: boolean, requestClose: () => void) {
  const requestCloseRef = useRef(requestClose);
  useEffect(() => {
    requestCloseRef.current = requestClose;
  });
  const seen = useRef(closeRequest);
  useEffect(() => {
    if (closeRequest === seen.current) return;
    seen.current = closeRequest;
    if (open) requestCloseRef.current();
  }, [closeRequest, open]);
}

/**
 * The Settings' close, through its guards: the close guard of the extension page on screen
 * (IIP-11) first, then the dirty draft (story 16).
 */
export function useGuardedClose({
  isDirty,
  closeNow,
  setConfirmClose,
  afterClose,
  onCloseCancelled,
}: {
  isDirty: boolean;
  closeNow: () => void;
  setConfirmClose: (open: boolean) => void;
  /** What waits for the surface to actually close: a tour (#823), Update, What's new. */
  afterClose: RefObject<(() => void) | null>;
  onCloseCancelled?: () => void;
}) {
  /** The close behind the dirty draft only: an extension page's `shell.close()`. */
  const closeUnlessDirty = () => {
    if (isDirty) setConfirmClose(true);
    else closeNow();
  };
  /** A close that does not happen: a parked action or switch (CORE-183) is cancelled. */
  const closeKept = () => {
    afterClose.current = null;
    onCloseCancelled?.();
  };
  /** ✕, Cancel, Escape, a close asked from outside. */
  const requestClose = () => requestLeave("settings", closeUnlessDirty, closeKept);
  /** The dirty-draft confirm answered by staying. */
  const keepEditing = () => {
    setConfirmClose(false);
    closeKept();
  };
  /** Leave Settings through the SAME guards as every exit, then `run` (kept: nothing runs):
   *  a tour (#823), Update, What's new. */
  const leaveThen = (run: () => void) => {
    // A guard waits for an answer: this gesture is ignored, and parks nothing.
    if (isLeaving("settings")) return;
    afterClose.current = run;
    requestClose();
  };
  /** An entry that opens over the app: it leaves Settings first. Absent, it stays absent. */
  const leavingFor = (run?: () => void) => run && (() => leaveThen(run));
  return { closeUnlessDirty, requestClose, keepEditing, leaveThen, leavingFor };
}
