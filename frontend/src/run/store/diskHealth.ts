/**
 * The Santé du disque as the shell shows it (CORE-396): one read of
 * `GET /disk/health` on mount, then every `DISK_HEALTH_POLL_MS` while the tab
 * is visible, shared by the banner and the status bar's indicator (one poll
 * for both). When the level leaves `critical`, a success toast says so once.
 */

import { useEffect, useSyncExternalStore } from "react";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { formatDiskBytes } from "../../shared/lib/formatDiskBytes";
import { toast } from "../../shared/ui/kit";
import { fetchDiskHealth } from "../api/diskHealth";
import { fullestFilesystem } from "../model/diskHealth";

export const DISK_HEALTH_POLL_MS = 60_000;

let health: DiskHealth | null = null;
let readers = 0;
let timer: ReturnType<typeof setInterval> | null = null;
const listeners = new Set<() => void>();

function changed() {
  for (const listener of listeners) listener();
}

/** « Disk back under 90 % · 40 GB free », or without figures for a non-administrator. */
export function recoveryMessage(next: DiskHealth): string {
  const base = `Disk back under ${next.thresholds.critical_pct} %`;
  const fs = fullestFilesystem(next);
  return fs ? `${base} · ${formatDiskBytes(fs.available_bytes)} free` : base;
}

/** Read the disk health now. A failed read keeps the last answer. */
export async function refreshDiskHealth(): Promise<void> {
  let next: DiskHealth;
  try {
    next = await fetchDiskHealth();
  } catch {
    return;
  }
  const previous = health;
  health = next;
  if (previous?.level === "critical" && next.level !== "critical") toast(recoveryMessage(next), "success");
  changed();
}

function onVisible() {
  if (document.visibilityState === "visible") void refreshDiskHealth();
}

function startPolling() {
  void refreshDiskHealth();
  timer = setInterval(() => {
    if (document.visibilityState === "visible") void refreshDiskHealth();
  }, DISK_HEALTH_POLL_MS);
  document.addEventListener("visibilitychange", onVisible);
}

function stopPolling() {
  if (timer !== null) clearInterval(timer);
  timer = null;
  document.removeEventListener("visibilitychange", onVisible);
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The last disk health read, `null` before the first answer; polls while a reader is mounted. */
export function useDiskHealth(): DiskHealth | null {
  useEffect(() => {
    readers += 1;
    if (readers === 1) startPolling();
    return () => {
      readers -= 1;
      if (readers === 0) stopPolling();
    };
  }, []);
  return useSyncExternalStore(subscribe, () => health);
}

/** Tests: forget the last read and stop polling (the readers still mounted unmount on their own). */
export function resetDiskHealth() {
  stopPolling();
  health = null;
  changed();
}
