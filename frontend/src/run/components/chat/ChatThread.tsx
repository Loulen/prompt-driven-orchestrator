import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowDown } from "lucide-react";
import { Button } from "../../../shared/ui/kit";
import type { RunState } from "../../../shared/generated/RunState";
import { useFollowBottom } from "../../../hooks/useFollowBottom";
import { formatClock } from "../../model/nodeDetailFormat";
import { lastSectionOf, sectionAtLine, type SectionBox, type ThreadSection } from "../../model/threadSections";
import NodeSection, { type SectionExtras } from "./NodeSection";

/** How close to the screen a section loads, and its older pages, in px. */
export const LOAD_MARGIN = 400;
/** The reading line, as a share of the thread's height from its top: the section it crosses is on screen. */
export const READING_LINE = 0.4;
/** How long a sent Réponse's bubble is waited for before the thread stops waiting, in ms. */
const REVEAL_WAIT_MS = 60_000;

/** A request to bring a node's last section into view; `n` repeats it for the same node. */
export interface ThreadFocus {
  nodeId: string | null;
  n: number;
}

const sameSet = (a: ReadonlySet<string>, b: ReadonlySet<string>) => a.size === b.size && [...a].every((k) => b.has(k));

/** The sections of the list, in order. */
const sectionEls = (list: HTMLElement) => [...list.querySelectorAll<HTMLElement>(":scope > [data-section]")];

/**
 * The Mode Chat's thread over the whole Run (CONTEXT.md « Fil », CORE-489):
 * the line of the Run's start, then one section per (node, iteration) in the
 * order they started. It opens at its bottom, on the live node, and follows
 * what arrives while the reader is there; a node that starts adds its section
 * at the bottom. Reading up, the sections load as they near the screen
 * (`LOAD_MARGIN`), the reader kept where they are. The section the reading
 * line crosses is the one on screen (`onScreen`, `null` at the bottom): the
 * Path follows it, the Sélection does not change. « Back to … (live) » and
 * the Path's « Live node » (`liveRequest`) bring the reader back down.
 */
export default function ChatThread({
  run,
  sections,
  showBrief,
  focus,
  liveRequest,
  sent,
  liveName,
  onScreen,
  onReaderMove,
  onOpenTerminal,
  extras,
  note,
}: {
  run: RunState;
  sections: readonly ThreadSection[];
  showBrief: boolean;
  /** The node whose last section comes into view (the address's, a Path card's); `null`: the bottom. */
  focus: ThreadFocus;
  /** Each new count brings the reader back to the bottom. */
  liveRequest: number;
  /**
   * The Réponses sent from under the thread, counted as they leave: each new
   * count brings the reader back to the bottom, then the person's bubble in
   * the live section of `nodeId`, once its Transcript has it, into view.
   */
  sent: { count: number; nodeId: string | null };
  /** The node the bottom of the thread is about, for « Back to … ». */
  liveName: { name: string; live: boolean } | null;
  /** The section on screen changed: its key, `null` at the bottom. */
  onScreen: (key: string | null) => void;
  /** The reader moves in the thread by themselves (wheel, touch, keys). */
  onReaderMove?: () => void;
  onOpenTerminal: () => void;
  /** What the page adds to a section. */
  extras: (section: ThreadSection) => SectionExtras | undefined;
  /** A line under the last section (the current node has none yet). */
  note?: string | null;
}) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const settleRef = useRef<() => void>(() => {});
  const onSettle = useCallback(() => settleRef.current(), []);
  const { followingRef, handleScroll, follow, reveal, scrollTo, offsetOf } = useFollowBottom(scrollRef, listRef, onSettle);

  const [atBottom, setAtBottom] = useState(true);
  // The sections read once: they stay read. The live sections and the last one always are.
  const [loaded, setLoaded] = useState<ReadonlySet<string>>(() => new Set());
  // The sections whose top is near the screen: their older pages load.
  const [near, setNear] = useState<ReadonlySet<string>>(() => new Set());
  // The row the reader's place is kept by, and where it started in the thread.
  const anchorRef = useRef<{ el: HTMLElement; at: number } | null>(null);
  const shownRef = useRef<string | null | undefined>(undefined);
  const pendingFocus = useRef<string | null>(null);
  // The section asked for, held in view while it and the ones around it load, until the reader moves:
  // where the thread put the reader, where the section then started in the thread, and whether the pane
  // was too short to bring it to the top (it is brought there once the rows make room).
  const heldRef = useRef<{ key: string; top: number; at: number; short: boolean } | null>(null);
  const revealAfter = useRef<{ section: string; after: number } | null>(null);
  const sectionsRef = useRef(sections);
  const onScreenRef = useRef(onScreen);
  useLayoutEffect(() => {
    sectionsRef.current = sections;
    onScreenRef.current = onScreen;
  });

  const lastKey = sections[sections.length - 1]?.key;
  const hasSections = sections.length > 0;

  /** Where each section is, which ones load, which one is on screen. */
  const measure = useCallback(() => {
    const el = scrollRef.current;
    const list = listRef.current;
    if (!el || !list) return;
    const view = el.getBoundingClientRect();
    const boxes: SectionBox[] = [];
    // The live sections and the last one are read: once read, a section stays read.
    const all = sectionsRef.current;
    const touched = all.filter((s, i) => s.live || i === all.length - 1).map((s) => s.key);
    const tops = new Set<string>();
    for (const s of sectionEls(list)) {
      const r = s.getBoundingClientRect();
      const key = s.dataset.section ?? "";
      boxes.push({ key, top: r.top, bottom: r.bottom });
      if (r.bottom >= view.top - LOAD_MARGIN && r.top <= view.bottom + LOAD_MARGIN) touched.push(key);
      if (r.top >= view.top - LOAD_MARGIN && r.top <= view.bottom + LOAD_MARGIN) tops.add(key);
    }
    setLoaded((prev) => (touched.every((k) => prev.has(k)) ? prev : new Set([...prev, ...touched])));
    setNear((prev) => (sameSet(prev, tops) ? prev : tops));
    const bottom = followingRef.current;
    setAtBottom(bottom);
    const key = bottom ? null : sectionAtLine(boxes, view.top + view.height * READING_LINE);
    if (key !== shownRef.current) {
      shownRef.current = key;
      onScreenRef.current(key);
    }
  }, [followingRef]);

  /**
   * The first row (or section) that starts in view, and where: what the reader's place is kept by.
   * Searched section by section, then among the rows of the one that crosses the top only.
   */
  const recordAnchor = useCallback(() => {
    const el = scrollRef.current;
    const list = listRef.current;
    if (!el || !list) return;
    const top = el.getBoundingClientRect().top;
    const keep = (chosen: HTMLElement | null) => {
      anchorRef.current = chosen ? { el: chosen, at: offsetOf(chosen) } : null;
    };
    let before: HTMLElement | null = null;
    for (const c of list.querySelectorAll<HTMLElement>(":scope > [data-anchor], :scope > [data-section]")) {
      const r = c.getBoundingClientRect();
      if (r.top >= top - 1) return keep(c);
      before = c;
      if (r.bottom <= top || !c.dataset.section) continue;
      // The section crossing the top: its first row that starts in view, else the row crossing it.
      let crossing: HTMLElement | null = null;
      for (const row of c.querySelectorAll<HTMLElement>(":scope > .chat-node__body > *")) {
        if (row.getBoundingClientRect().top >= top - 1) return keep(row);
        crossing = row;
      }
      if (crossing) before = crossing;
    }
    keep(before);
  }, [offsetOf]);

  /** What landed above moved the anchor: move the reader by as much. */
  const restoreAnchor = useCallback(() => {
    const a = anchorRef.current;
    const el = scrollRef.current;
    if (!a || !el || !a.el.isConnected) return;
    const delta = offsetOf(a.el) - a.at;
    if (Math.abs(delta) >= 1) scrollTo(el.scrollTop + delta);
  }, [scrollTo, offsetOf]);

  /** The bubbles of a person in a section, with their Transcript index. */
  const bubbles = (key: string) => {
    const section = listRef.current && sectionEls(listRef.current).find((s) => s.dataset.section === key);
    if (!section) return [];
    return [...section.querySelectorAll<HTMLElement>(':scope > .chat-node__body > [data-from="human"]')].map((el) => ({
      el,
      entry: Number(el.dataset.entry),
    }));
  };

  // After any change of the rows (this render, a section's): a section asked for comes into view,
  // or a Réponse's bubble; else a reader at the bottom stays there, one reading up stays put.
  const settle = () => {
    const el = scrollRef.current;
    const list = listRef.current;
    if (!el || !list) return;
    const held = heldRef.current;
    const focusKey = pendingFocus.current ?? held?.key;
    const target = focusKey ? sectionEls(list).find((s) => s.dataset.section === focusKey) : undefined;
    const waited = revealAfter.current;
    const bubble = waited ? bubbles(waited.section).find((b) => b.entry > waited.after) : undefined;
    if (target && focusKey) {
      // Held and still where it was put: nothing moved it. A pane too short to bring it to the top
      // reveals it on each settle, which keeps the reader at the bottom until the rows make room.
      if (pendingFocus.current || !held || held.short || Math.abs(offsetOf(target) - held.at) >= 1) {
        pendingFocus.current = null;
        reveal(target);
        const short = el.scrollTop >= el.scrollHeight - el.clientHeight - 1;
        heldRef.current = { key: focusKey, top: el.scrollTop, at: offsetOf(target), short };
      }
    } else if (bubble) {
      revealAfter.current = null;
      reveal(bubble.el);
    } else if (followingRef.current) scrollTo(el.scrollHeight);
    else restoreAnchor();
    recordAnchor();
    measure();
  };
  useLayoutEffect(() => {
    settleRef.current = settle;
    settle();
  });

  // The address (or a Path card) names a node: its last section comes into view; the bottom one is the bottom.
  const lastFocus = useRef<ThreadFocus | null>(null);
  useLayoutEffect(() => {
    if (lastFocus.current && lastFocus.current.nodeId === focus.nodeId && lastFocus.current.n === focus.n) return;
    // Opened at a node's address before the Run's sections are known: asked again once they are.
    if (sectionsRef.current.length === 0) return;
    heldRef.current = null;
    const first = lastFocus.current === null;
    lastFocus.current = focus;
    const target = focus.nodeId ? lastSectionOf(sectionsRef.current, focus.nodeId) : null;
    if (!target || target.key === sectionsRef.current[sectionsRef.current.length - 1]?.key) {
      if (!first) follow();
      return;
    }
    pendingFocus.current = target.key;
    setLoaded((prev) => (prev.has(target.key) ? prev : new Set([...prev, target.key])));
    settleRef.current();
  }, [focus, follow, hasSections]);

  // « Live node », « Back to … (live) »: down to the bottom.
  const goLive = useCallback(() => {
    pendingFocus.current = null;
    heldRef.current = null;
    follow();
    measure();
  }, [follow, measure]);
  const lastLive = useRef(liveRequest);
  useEffect(() => {
    if (liveRequest === lastLive.current) return;
    lastLive.current = liveRequest;
    goLive();
  }, [liveRequest, goLive]);

  // A Réponse leaving: back to the bottom, and wait for its bubble, the first one newer than the
  // newest shown now in the recipient's live section; for a while, as long as the reader stays.
  const lastSent = useRef(sent.count);
  useLayoutEffect(() => {
    if (sent.count === lastSent.current) return;
    lastSent.current = sent.count;
    pendingFocus.current = null;
    heldRef.current = null;
    follow();
    const target = sent.nodeId ? sectionsRef.current.find((s) => s.live && s.nodeId === sent.nodeId) : undefined;
    if (!target) return;
    revealAfter.current = { section: target.key, after: Math.max(-1, ...bubbles(target.key).map((b) => b.entry)) };
    const timer = window.setTimeout(() => (revealAfter.current = null), REVEAL_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [sent, follow]);

  // The layout is read once per frame of scrolling, not once per scroll event.
  const frame = useRef<number | null>(null);
  useEffect(() => () => {
    if (frame.current !== null) cancelAnimationFrame(frame.current);
  }, []);
  // The reader moves: the section asked for is no longer held.
  const release = () => {
    heldRef.current = null;
  };
  const move = () => {
    release();
    onReaderMove?.();
  };
  const onScroll = () => {
    const el = scrollRef.current;
    if (el && heldRef.current && Math.abs(el.scrollTop - heldRef.current.top) > 1) release();
    handleScroll();
    // The reader scrolled away: a bubble arriving later does not pull them back.
    if (!followingRef.current) revealAfter.current = null;
    if (frame.current !== null) return;
    frame.current = requestAnimationFrame(() => {
      frame.current = null;
      recordAnchor();
      measure();
    });
  };

  const started = formatClock(run.started_at);
  return (
    <div className="chat-page__body">
      <div className="ri-cv chat-thread" data-testid="conversation-view">
        <div
          ref={scrollRef}
          onScroll={onScroll}
          onWheel={move}
          onTouchMove={move}
          onKeyDown={move}
          className="ri-cv__scroll"
          data-testid="conversation-scroll"
        >
          <div ref={listRef} className="ri-cv__list chat-thread__list" data-testid="chat-thread-list">
            <p className="chat-thread__start" data-anchor data-testid="chat-run-started">
              Run started{started ? ` · ${started}` : ""} · {run.pipeline_name}
            </p>
            {sections.map((section) => (
              <NodeSection
                key={section.key}
                runId={run.run_id}
                runStatus={run.status}
                section={section}
                node={run.nodes[section.nodeId]}
                secretRequests={run.secrets?.requests}
                loaded={loaded.has(section.key) || section.live || section.key === lastKey}
                near={near.has(section.key)}
                showBrief={showBrief}
                onOpenTerminal={onOpenTerminal}
                onSettle={onSettle}
                extras={extras(section)}
              />
            ))}
            {note && (
              <p className="chat-thread__note" data-testid="chat-thread-note">
                {note}
              </p>
            )}
          </div>
        </div>
        {!atBottom && liveName && (
          <div className="chat-thread__back">
            <Button size="sm" icon={ArrowDown} onClick={goLive} data-testid="chat-back-live">
              {`Back to ${liveName.name}${liveName.live ? " (live)" : ""}`}
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}
