import { useState } from "react";
import { Check, ExternalLink, Link2, RotateCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { ListedPageMount } from "../api/pages";
import { guidedPageUrl } from "../model/mountedPage";
import { portEntryUrl, portWindowName } from "../model/portMount";
import { useMountedPages } from "../store/mountedPages";
import { Chip, IconButton, Menu, Tooltip } from "../../shared/ui/kit";
import { openAppAlone } from "./openAppAlone";
import { usePublicUrlCopy } from "./usePublicUrlCopy";

/**
 * What the tab bar offers for a mount de port shown (CORE-595): where its app runs (the
 * Runner, or the daemon's machine, and its port; red while the app does not answer), Reload, a
 * menu to copy PDO's tab with its guide or the app alone, and the app alone in a browser
 * tab of its own, reused, without an opener (the way out for a login that refuses frames).
 */
export default function PortTabActions({ page, port }: { page: ListedPageMount; port: number }) {
  const { t } = useTranslation("platform");
  const answers = useMountedPages((s) => s.answers[page.name]);
  const reloadPage = useMountedPages((s) => s.reloadPage);
  const copy = usePublicUrlCopy();
  const [copied, setCopied] = useState(false);
  const copyLink = async (linkOf: (base: string) => string) => {
    if (await copy(linkOf)) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    }
  };
  const down = answers?.answers === false;
  // Short in the chip, in words in its tooltip: the daemon's 502 page names it the same way.
  const chipMachine = page.runner ?? t("port.daemon");
  const machine = page.runner ?? t("port.daemonMachine");
  return (
    <>
      {/* A narrow tab bar ellipses a long Runner name, never the port: the tooltip names both. */}
      <span className="sh-tabs__where" data-testid="port-mount-chip" data-state={down ? "down" : "up"}>
        <Chip
          mono
          tone={down ? "failed" : "running"}
          title={
            down
              ? t("port.down", { port, machine, reason: answers?.reason ?? "" })
              : t("port.where", { port, machine })
          }
        >
          <span className="sh-tabs__machine">{chipMachine}</span>
          <span className="sh-tabs__sep">{" · "}</span>
          <span className="sh-tabs__port">{`:${port}`}</span>
        </Chip>
      </span>
      <IconButton
        icon={RotateCw}
        label={t("port.reload")}
        description={t("port.reloadHint")}
        onClick={() => reloadPage(page.name)}
        data-testid="port-mount-reload"
      />
      <Menu
        label={t("copy.menu")}
        align="end"
        trigger={({ toggle }) => (
          <IconButton
            icon={copied ? Check : Link2}
            label={copied ? t("copy.copied") : t("copy.menu")}
            onClick={toggle}
            data-testid="page-copy-link"
          />
        )}
        entries={[
          {
            label: t("copy.withGuide"),
            onSelect: () => void copyLink((base) => guidedPageUrl(base, page.name)),
          },
          {
            label: t("copy.appAlone"),
            onSelect: () => void copyLink((base) => portEntryUrl(base, page.name)),
          },
        ]}
      />
      <Tooltip label={t("port.newTab")}>
        <a
          href={portEntryUrl("", page.name)}
          target={portWindowName(page.name)}
          rel="noopener"
          onClick={(event) => {
            // A modified click (a background tab, a window) stays the browser's, `noopener`.
            if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
            if (openAppAlone(page.name)) event.preventDefault();
          }}
          aria-label={t("port.newTab")}
          className="d-icon"
          data-testid="page-open-alone"
        >
          <ExternalLink size={14} strokeWidth={1.5} aria-hidden />
        </a>
      </Tooltip>
    </>
  );
}
