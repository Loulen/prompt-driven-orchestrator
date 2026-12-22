import { AppWindow, ArrowRight, ExternalLink } from "lucide-react";
import { useTranslation } from "react-i18next";
import { fetchPageMounts, type ListedPageMount } from "../api/pages";
import { pageUrl } from "../model/mountedPage";
import { portEntryUrl, portOf, portWindowName } from "../model/portMount";
import { openMountedPage } from "../store/openMountedPage";
import { usePageGone } from "./usePageGone";
import { Button, IconButton, Section, Tooltip } from "../../shared/ui/kit";
import { RelativeDate } from "../../shared/ui/kit/RelativeDate";
import { brandName } from "../../shared/ui/brand/brand";
import { openFromAnywhere } from "../../run/components/nodeDetail/openFromAnywhere";

/**
 * The pages a node mounted (CORE-628), in its panel's I/O tab under the Live artifacts: one
 * card per page, the newest first, with when it was mounted. A click on the card, or →,
 * opens it in the center panel as its tab does; ↗ opens it alone in a browser tab (a mount
 * de port through its entry link). Nothing for a node without a page.
 */
export default function NodePagesSection({ pages }: { pages: ListedPageMount[] }) {
  const { t } = useTranslation("platform");
  const open = useOpenNodePage();
  if (pages.length === 0) return null;
  return (
    <div data-testid="node-pages-section">
      <Section title={t("nodePages.title")} count={pages.length} flush>
        <div className="ri-ports ri-pages">
          {pages.map((page) => {
            const port = portOf(page);
            const alone = t("nodePages.openAlone", { name: page.name });
            const inProduct = t("nodePages.openInProduct", { name: page.name, product: brandName() });
            return (
              <div
                key={page.name}
                data-testid="node-page-row"
                data-page={page.name}
                data-open
                className="ri-port ri-port--card"
                onClick={openFromAnywhere(() => open(page))}
              >
                <div className="ri-port__line">
                  <AppWindow size={14} strokeWidth={1.5} className="ri-port__ic" aria-hidden />
                  <button
                    type="button"
                    className="ri-port__name"
                    aria-label={inProduct}
                    data-testid="node-page-open"
                    onClick={() => open(page)}
                  >
                    {page.name}
                  </button>
                  <span className="ri-port__where ri-port__where--yield" data-testid="node-page-mounted">
                    {t("nodePages.mounted")} <RelativeDate at={page.created_at} form="long" fallback={page.created_at} />
                  </span>
                  <span className="ri-port__tools">
                    <Tooltip label={alone}>
                      <a
                        href={port === null ? pageUrl("", page.name) : portEntryUrl("", page.name)}
                        target={port === null ? "_blank" : portWindowName(page.name)}
                        rel="noopener noreferrer"
                        aria-label={alone}
                        className="d-icon d-icon--sm"
                        data-testid="node-page-open-alone"
                      >
                        <ExternalLink size={12} strokeWidth={1.5} aria-hidden />
                      </a>
                    </Tooltip>
                    <IconButton icon={ArrowRight} size="sm" label={inProduct} onClick={() => open(page)} />
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      </Section>
    </div>
  );
}

/** The wait banner's way to the newest page of the node (CORE-628): it opens in the center. */
export function OpenNodePageButton({ page }: { page: ListedPageMount }) {
  const { t } = useTranslation("platform");
  const open = useOpenNodePage();
  return (
    <Button
      size="sm"
      icon={AppWindow}
      className="ri-banner__page"
      data-testid="awaiting-open-page"
      title={t("nodePages.openInProduct", { name: page.name, product: brandName() })}
      onClick={() => open(page)}
    >
      <span className="ri-banner__page-label">{t("nodePages.open", { name: page.name })}</span>
    </Button>
  );
}

/**
 * Open a page of the node in the center, then read the mounts again: a page unmounted
 * since by someone else than the node (no event tells the panel) says so in its tab, as a
 * tab shown again does.
 */
function useOpenNodePage(): (page: ListedPageMount) => void {
  const reportGone = usePageGone();
  return (page) => {
    openMountedPage(page);
    fetchPageMounts().then(
      (mounts) => {
        if (!mounts.some((mount) => mount.name === page.name)) reportGone(page.name);
      },
      () => {},
    );
  };
}
