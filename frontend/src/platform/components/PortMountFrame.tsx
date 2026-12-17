import { useEffect, useRef, useState } from "react";
import { AppWindow } from "lucide-react";
import { useTranslation } from "react-i18next";
import { fetchPortAnswers, type ListedPageMount } from "../api/pages";
import { guidedAppPath, PORT_FRAME_SANDBOX, portEntryUrl, portFrameUrl } from "../model/portMount";
import { useMountedPages } from "../store/mountedPages";
import { EmptyState } from "../../shared/ui/kit";
import { usePageGone } from "./usePageGone";

/** How often the app of the mount de port shown is probed. */
export const PROBE_EVERY_MS = 10_000;

/**
 * The app of a mount de port in its tab (CORE-595): a sandboxed frame on its entry link
 * through PDO (`/pages/<name>/open`: a ticket, then the cookie of its own origin), « Opening »
 * until the frame loads. Whether the app answers is probed while the tab shows (at once, on
 * Reload, then every {@link PROBE_EVERY_MS}); the daemon's 502 page shows in the frame. A
 * probe that finds the page unmounted says so (`usePageGone`).
 */
export default function PortMountFrame({ page, shown }: { page: ListedPageMount; shown: boolean }) {
  const { t } = useTranslation("platform");
  const frameRef = useRef<HTMLIFrameElement>(null);
  const [opening, setOpening] = useState(true);
  // What the frame loads: a reload mounts it again (`key`) at the last place it was sent to.
  const [load, setLoad] = useState(() => ({ key: 0, src: portEntryUrl("", page.name) }));
  const setAnswers = useMountedPages((s) => s.setAnswers);
  const reportGone = usePageGone();
  // The last place the frame was sent to, which Reload loads again, and the path of the app
  // it was (an anchor of the guide scrolls that page).
  const last = useRef(load.src);
  const lastPath = useRef("/");

  // A guide entry moves the frame; Reload mounts it again at the last place it was sent to.
  useEffect(
    () =>
      useMountedPages.subscribe((state, before) => {
        const request = state.frameRequest;
        if (!request || request === before.frameRequest || request.name !== page.name) return;
        if (request.link === null) {
          setOpening(true);
          setLoad((current) => ({ key: current.key + 1, src: last.current }));
          return;
        }
        lastPath.current = guidedAppPath(request.link, lastPath.current);
        last.current = portFrameUrl(page.name, page.origin, lastPath.current);
        if (frameRef.current) frameRef.current.src = last.current;
      }),
    [page.name, page.origin],
  );

  useEffect(() => {
    if (!shown) return;
    let live = true;
    let busy = false; // A slow answer (a Runner far away) is not asked again meanwhile.
    const probe = async () => {
      if (busy) return;
      busy = true;
      let answers;
      try {
        answers = await fetchPortAnswers(page.name);
      } catch {
        return; // Unreachable daemon: the chip keeps what it last knew.
      } finally {
        busy = false;
      }
      if (!live) return;
      if (answers) setAnswers(page.name, answers);
      else reportGone(page.name);
    };
    void probe();
    const every = window.setInterval(() => void probe(), PROBE_EVERY_MS);
    return () => {
      live = false;
      window.clearInterval(every);
    };
  }, [shown, load.key, page.name, setAnswers, reportGone]);

  return (
    <div className="relative flex min-h-0 min-w-0 flex-1 p-2">
      <iframe
        key={load.key}
        ref={frameRef}
        src={load.src}
        title={page.name}
        name={`pdo-frame-${page.name}`}
        sandbox={PORT_FRAME_SANDBOX}
        onLoad={() => setOpening(false)}
        data-testid="mounted-page-frame"
        className="h-full w-full border border-line bg-surface-1"
      />
      {opening && (
        <div className="absolute inset-2 flex items-center justify-center bg-surface-1" data-testid="port-mount-opening">
          <EmptyState icon={AppWindow} spin>
            {t("port.opening", { name: page.name })}
          </EmptyState>
        </div>
      )}
    </div>
  );
}
