import { useEffect, useState } from "react";
import { fetchPageMounts, type ListedPageMount } from "../api/pages";
import { changesRunPages, nodePagesOf } from "../model/nodePages";
import { subscribe } from "../../run/store/useDaemonSocket";
import { trailingWindow } from "../../shared/lib/trailingWindow";

/**
 * The pages the node `nodeId` of the Run `runId` mounted, the newest first (CORE-628),
 * among those the reader may read (`GET /pages` lists only those). Read again, without a
 * reload, when an agent of the Run mounts, replaces or unmounts a page, when the Run is
 * archived (its pages fall), and on a resync. A failed read keeps the last list.
 */
export function useNodePages(runId: string, nodeId: string): ListedPageMount[] {
  const [read, setRead] = useState<{ key: string; pages: ListedPageMount[] } | null>(null);
  const key = `${runId}/${nodeId}`;
  useEffect(() => {
    let alive = true;
    const load = () =>
      fetchPageMounts()
        .then((mounts) => alive && setRead({ key, pages: nodePagesOf(mounts, runId, nodeId) }))
        .catch(() => {});
    const soon = trailingWindow(() => void load());
    void load();
    const unsubscribe = subscribe((message) => {
      if (changesRunPages(message, runId)) soon();
    });
    return () => {
      alive = false;
      soon.cancel();
      unsubscribe();
    };
  }, [key, runId, nodeId]);
  return read?.key === key ? read.pages : NONE;
}

const NONE: ListedPageMount[] = [];
