import { useEffect, useMemo, useState } from "react";
import type { WsMessage } from "../../run/model/liveStream";
import { subscribe } from "../../run/store/useDaemonSocket";
import type { PageCounter } from "../generated/PageCounter";
import { request } from "../http/client";
import { useSettingsPages } from "./catalogue";

/** How long the counter waits for a burst of events to end before it reads. */
export const COUNTER_SETTLE_MS = 150;

/** What the icon shows for a count above 0: the number up to 99, a solid dot
 *  above, so a long count never hides the glyph (the exact count goes to the
 *  tooltip and the accessible name). */
export type CounterBadge = { kind: "number"; text: string } | { kind: "dot" };

export function badgeOf(count: number): CounterBadge {
  return count > 99 ? { kind: "dot" } : { kind: "number", text: String(count) };
}

/** The tooltip's line under the icon's label: `detail`, led by the exact count
 *  when the icon shows a dot (« 150 · 3 waiting »). */
export function counterDescription(count: number, detail?: string | null): string | undefined {
  if (badgeOf(count).kind === "number") return detail || undefined;
  return detail ? `${count} · ${detail}` : String(count);
}

/** Whether `msg` is an event of the extension `extension`: one it published,
 *  or one about one of its Sessions hébergées. */
export function isEventOf(msg: WsMessage, extension: string): boolean {
  switch (msg.type) {
    case "extension_event":
    case "hosted_live_artifacts_changed":
      return msg.extension === extension;
    case "hosted_session_changed":
    case "hosted_session_forgotten":
      return msg.session?.extension === extension;
    default:
      return false;
  }
}

/**
 * Read the counter `path` answers for the current Actor, at once, again at each
 * event of `extension` on `/ws` (a burst read once) and at each resync. `read`
 * receives `null` when it fails. Returns what stops it. It listens to the App's
 * stream without opening one: its icons live in the App.
 */
function watchCounter(extension: string, path: string, read: (counter: PageCounter | null) => void): () => void {
  let alive = true;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const ask = () =>
    request<PageCounter>("GET", path, { label: "counter" }).then(
      (value) => alive && read(value),
      () => alive && read(null),
    );
  const soon = () => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void ask(), COUNTER_SETTLE_MS);
  };
  void ask();
  const unsubscribe = subscribe((msg) => {
    if (msg.type === "resync" || isEventOf(msg, extension)) soon();
  });
  return () => {
    alive = false;
    if (timer) clearTimeout(timer);
    unsubscribe();
  };
}

/**
 * The counter of a Page's icon (API 0.19, `UiContribution::counter`): what
 * `path` answers for the current Actor, live. `null` without a path, before
 * the first answer, and when it fails (the icon then shows none).
 */
export function usePageCounter(extension: string, path: string | null | undefined): PageCounter | null {
  const [counter, setCounter] = useState<{ path: string; value: PageCounter | null } | null>(null);
  useEffect(() => {
    if (!path) return undefined;
    return watchCounter(extension, path, (value) => setCounter({ path, value }));
  }, [extension, path]);
  return path && counter?.path === path ? counter.value : null;
}

/** What several counters say together: the sum of their counts, their details. */
export interface CounterSum {
  count: number;
  detail: string | undefined;
}

/**
 * The counters of the pages of `settings/page` (contract 1.10), summed: what the
 * Settings' icon shows. A page that declares none, or whose read fails, counts for 0.
 */
export function useSettingsAttention(): CounterSum {
  const pages = useSettingsPages();
  // One line per counted page: the effect starts over only when one comes, goes or moves.
  const watched = pages
    .flatMap((page) => (page.contribution.counter ? [`${page.extension.id}\n${page.contribution.counter}`] : []))
    .join("\n\n");
  const [read, setRead] = useState<Record<string, PageCounter | null>>({});
  useEffect(() => {
    if (!watched) return undefined;
    const stops = watched.split("\n\n").map((line) => {
      const [extension, path] = line.split("\n");
      return watchCounter(extension, path, (value) => setRead((before) => ({ ...before, [line]: value })));
    });
    return () => stops.forEach((stop) => stop());
  }, [watched]);
  return useMemo(() => {
    const shown = watched.split("\n\n").flatMap((line) => {
      const counter = read[line];
      return counter && counter.count > 0 ? [counter] : [];
    });
    return {
      count: shown.reduce((sum, counter) => sum + counter.count, 0),
      detail: shown.flatMap((counter) => (counter.detail ? [counter.detail] : [])).join(" · ") || undefined,
    };
  }, [watched, read]);
}
