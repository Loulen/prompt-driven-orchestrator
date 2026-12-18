import { useEffect, useRef } from "react";
import { BookOpen, Unplug } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ListedPageMount } from "../api/pages";
import { pageUrl } from "../model/mountedPage";
import { showInFrame } from "../model/pageFrame";
import { portOf } from "../model/portMount";
import { useMountedPages } from "../store/mountedPages";
import { Button, EmptyState } from "../../shared/ui/kit";
import PortMountFrame from "./PortMountFrame";

/**
 * A mounted page in its tab of the center panel: a mount de répertoire in a frame served
 * by the daemon under `/pages/<name>/`, a mount de port in its own (`PortMountFrame`).
 * Every open tab keeps its view, hidden while another tab shows, so its frame keeps its
 * state (CORE-595). A page no longer mounted says so in place of its frame. When the reader
 * folds the guide, its rail stays on the right edge (« Guide · N ») and unfolds it.
 */
export default function MountedPageView({ page, shown = true }: { page: ListedPageMount; shown?: boolean }) {
  const { t } = useTranslation("platform");
  const guideOpen = useMountedPages((s) => s.guideOpen);
  const setGuideOpen = useMountedPages((s) => s.setGuideOpen);
  const gone = useMountedPages((s) => s.gone.includes(page.name));
  const closePage = useMountedPages((s) => s.closePage);
  const entries = page.guide?.length ?? 0;

  let content;
  if (gone) {
    content = (
      <div className="flex min-h-0 min-w-0 flex-1 items-center justify-center" data-testid="mounted-page-gone">
        <EmptyState
          icon={Unplug}
          action={
            <Button onClick={() => closePage(page.name)} data-testid="mounted-page-close">
              {t("page.closeTab")}
            </Button>
          }
        >
          {t("page.gone", { name: page.name })}
        </EmptyState>
      </div>
    );
  } else if (portOf(page) !== null) {
    content = <PortMountFrame page={page} shown={shown} />;
  } else {
    content = <DirectoryFrame name={page.name} />;
  }
  return (
    <div hidden={!shown} className="flex min-h-0 flex-1" data-testid="mounted-page-view" data-page={page.name}>
      {content}
      {entries > 0 && !guideOpen && (
        <button
          type="button"
          onClick={() => setGuideOpen(true)}
          data-testid="guide-rail"
          title={t("guide.show")}
          aria-label={t("guide.show")}
          className="flex w-[30px] shrink-0 cursor-pointer flex-col items-center gap-2 border-l border-line bg-surface-1 pt-2 text-text-2 transition-colors hover:text-text"
        >
          <BookOpen size={14} strokeWidth={1.5} className="text-primary" aria-hidden />
          <span className="font-mono text-xs [writing-mode:vertical-rl]">{t("guide.rail", { count: entries })}</span>
        </button>
      )}
    </div>
  );
}

/** A mount de répertoire, served by the daemon on this origin: its frame is reachable. */
function DirectoryFrame({ name }: { name: string }) {
  const frameRef = useRef<HTMLIFrameElement>(null);
  // Only the guide's requests made while the frame is there: a tab opened again does not
  // replay the last one.
  useEffect(
    () =>
      useMountedPages.subscribe((state, before) => {
        const request = state.frameRequest;
        if (!request || request === before.frameRequest || request.name !== name || request.link === null) return;
        if (frameRef.current) showInFrame(frameRef.current, name, request.link);
      }),
    [name],
  );
  return (
    <div className="flex min-h-0 min-w-0 flex-1 p-2">
      <iframe
        ref={frameRef}
        src={pageUrl("", name)}
        title={name}
        data-testid="mounted-page-frame"
        className="h-full w-full border border-line bg-surface-1"
      />
    </div>
  );
}
