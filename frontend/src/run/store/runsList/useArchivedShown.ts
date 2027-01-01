import { useEffect, useState, type RefObject } from "react";
import { archivedShown, useArchiveOutcome } from "./archiveOutcome";

/** Past this, the section did not come (a filter hides it): the list is left where the person put it. */
const GIVE_UP_MS = 5000;

/**
 * « Show », in the message of an archive's end: `open` the section Archived,
 * then scroll to its header, again once its first page is there (`loading`).
 * The list may mount after the click: collapsed until then, it answers as it
 * comes back.
 */
export function useArchivedShown(
  open: () => void,
  scrollRef: RefObject<HTMLElement | null>,
  { loading, total }: { loading: boolean; total: number | null },
): void {
  const { asked, answered, at } = useArchiveOutcome((s) => s.show);
  const [opened, setOpened] = useState(answered);
  if (opened !== asked) {
    setOpened(asked);
    if (asked > opened) open();
  }
  useEffect(() => {
    if (asked === answered) return;
    if (Date.now() - at > GIVE_UP_MS) return archivedShown();
    const section = scrollRef.current?.querySelector('[data-testid="run-archived-section"]');
    if (!section) return;
    section.scrollIntoView?.({ block: "start" });
    if (!loading) archivedShown();
  }, [asked, answered, at, loading, total, scrollRef]);
}
