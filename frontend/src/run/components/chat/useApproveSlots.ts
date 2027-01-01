import { useMemo, useState } from "react";
import type { ApproveSlots } from "./approveSlots";

/**
 * The places of Approve and of its refusal (`approveSlots.ts`), and the refs the
 * page puts on them. The head's Approve is the bottom node's: shown only while
 * the head names that node (`headApprove`). A refusal reads under the head, or in
 * the Path's drawer while it covers the head (`pathCovers`).
 */
export function useApproveSlots({ headApprove, pathCovers }: { headApprove: boolean; pathCovers: boolean }) {
  const [headSlot, setHeadSlot] = useState<HTMLElement | null>(null);
  const [pathSlot, setPathSlot] = useState<HTMLElement | null>(null);
  const [headVerdict, setHeadVerdict] = useState<HTMLElement | null>(null);
  const [pathVerdict, setPathVerdict] = useState<HTMLElement | null>(null);
  const verdict = pathCovers ? pathVerdict : headVerdict;
  const slots = useMemo<ApproveSlots>(
    () => ({ head: headApprove ? headSlot : null, path: pathSlot, verdict }),
    [headApprove, headSlot, pathSlot, verdict],
  );
  return { slots, setHeadSlot, setPathSlot, setHeadVerdict, setPathVerdict };
}
