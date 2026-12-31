import { useState } from "react";
import { AppWindow, BookOpen, Check, ExternalLink, Link2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { fetchPageMounts, type ListedPageMount } from "../api/pages";
import { guidedPageUrl, pageUrl } from "../model/mountedPage";
import { portOf } from "../model/portMount";
import { useMountedPages } from "../store/mountedPages";
import { IconButton, Tooltip } from "../../shared/ui/kit";
import { DocTab } from "../../shared/ui/DocTab";
import type { TabDrag } from "../../shared/ui/useTabDrag";
import PortTabActions from "./PortTabActions";
import { usePageGone } from "./usePageGone";
import { usePublicUrlCopy } from "./usePublicUrlCopy";

/**
 * The tabs of the mounted pages, after the Run and pipeline tabs of the tab bar. Showing
 * a tab reads its mount again: a page unmounted since (its guide gone with it) says so in
 * its tab, which stays until the reader closes it; a guide written again shows its new
 * entries. A mount de port's tab shows an app window, its tooltip where the app runs.
 */
export function PageTabButtons({ drag }: { drag?: TabDrag } = {}) {
  const { t } = useTranslation("platform");
  const tabs = useMountedPages((s) => s.tabs);
  const active = useMountedPages((s) => s.active);
  const showPage = useMountedPages((s) => s.showPage);
  const closePage = useMountedPages((s) => s.closePage);
  const refreshPage = useMountedPages((s) => s.refreshPage);
  const reportGone = usePageGone();
  const show = async (name: string) => {
    showPage(name);
    let mounts;
    try {
      mounts = await fetchPageMounts();
    } catch {
      return; // Unreachable daemon: the tab shows what it last knew.
    }
    const mount = mounts.find((m) => m.name === name);
    if (useMountedPages.getState().active !== name) return;
    if (mount) refreshPage(mount);
    else reportGone(name);
  };
  const titleOf = (tab: ListedPageMount) => {
    const port = portOf(tab);
    if (port === null) return pageUrl("", tab.name);
    const origin = tab.origin ?? tab.name;
    return tab.runner
      ? t("port.tooltipRunner", { origin, port, runner: tab.runner })
      : t("port.tooltipLocal", { origin, port });
  };
  return (
    <>
      {tabs.map((tab, index) => {
        const Kind = portOf(tab) === null ? BookOpen : AppWindow;
        return (
          <DocTab
            key={`page:${tab.name}`}
            active={tab.name === active}
            title={titleOf(tab)}
            closeLabel={t("page.close", { name: tab.name })}
            kind={<Kind size={13} strokeWidth={1.5} className="sh-tab__kind text-primary" aria-hidden />}
            label={<span className="font-mono">{tab.name}</span>}
            testId={`page-tab-${tab.name}`}
            labelTestId={`page-tab-label-${tab.name}`}
            closeTestId={`page-tab-close-${tab.name}`}
            drag={drag?.props("page", tab.name, index)}
            onActivate={() => void show(tab.name)}
            onClose={() => closePage(tab.name)}
          />
        );
      })}
    </>
  );
}

/**
 * What the tab bar offers for the page shown: for a mount de port, its own tools
 * (`PortTabActions`); for a mount de répertoire, copy the link of PDO's view of it, under
 * the instance's Public URL, and open the page alone in a browser tab. Nothing for a page
 * no longer mounted.
 */
export function PageTabActions({ name }: { name: string }) {
  const page = useMountedPages((s) => s.tabs.find((tab) => tab.name === name));
  const gone = useMountedPages((s) => s.gone.includes(name));
  if (gone) return null;
  const port = page ? portOf(page) : null;
  if (page && port !== null) return <PortTabActions page={page} port={port} />;
  return <DirectoryTabActions name={name} />;
}

function DirectoryTabActions({ name }: { name: string }) {
  const { t } = useTranslation("platform");
  const copy = usePublicUrlCopy();
  const [copied, setCopied] = useState(false);
  const copyLink = async () => {
    if (await copy((base) => guidedPageUrl(base, name))) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    }
  };
  return (
    <>
      <IconButton
        icon={copied ? Check : Link2}
        label={copied ? t("copy.copied") : t("copy.link")}
        onClick={() => void copyLink()}
        data-testid="page-copy-link"
      />
      <Tooltip label={t("page.openAlone")}>
        <a
          href={pageUrl("", name)}
          target="_blank"
          rel="noreferrer"
          aria-label={t("page.openAlone")}
          className="d-icon"
          data-testid="page-open-alone"
        >
          <ExternalLink size={14} strokeWidth={1.5} aria-hidden />
        </a>
      </Tooltip>
    </>
  );
}
