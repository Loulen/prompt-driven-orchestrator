import { useEffect } from "react";
import type { ContributionElement } from "../../shared/extensions/catalogue";
import { formatStatsTabLink } from "../../shared/extensions/deepLink";
import { noteScreen } from "../../shared/extensions/pipelineLinkReturn";
import { resolveStatsTabLink } from "../../shared/extensions/resolveDeepLink";
import { useExtensions } from "../../shared/extensions/store";

/**
 * Declare the Stats tab on show as the screen a Pipeline link returns to
 * (« Back to <tab> »), while a deep link shows it again: the extension's tab
 * its link names (its first), with the path it was handed. A core tab, or an
 * extension's other tab, has no such link and declares nothing: « Back ».
 */
export function useStatsScreen<P>(
  label: string | undefined,
  tab: ContributionElement<P> | null,
  path: string | undefined,
): void {
  const extensions = useExtensions();
  const linked = tab
    ? resolveStatsTabLink(
        { extension: tab.extension.id, path: path ?? "" },
        extensions,
      )
    : null;
  const link =
    tab && linked && "tab" in linked && linked.tab.key === tab.key
      ? formatStatsTabLink(tab.extension.id, path ?? "")
      : null;
  useEffect(
    () => (label && link ? noteScreen(label, link) : undefined),
    [label, link],
  );
}
