import { TriangleAlert } from "lucide-react";
import type { ContributionElement } from "../../../shared/extensions/catalogue";
import { usePageCounter } from "../../../shared/extensions/pageCounter";

/**
 * The mark of an extension's page on the rail (contract 1.10): a warning
 * triangle while the page's counter is above 0, why in its tooltip.
 */
export default function SettingsPageMark({ page }: { page: Pick<ContributionElement, "key" | "extension" | "contribution"> }) {
  const counter = usePageCounter(page.extension.id, page.contribution.counter);
  if (!counter || counter.count === 0) return null;
  const why = counter.detail || "Needs attention";
  return (
    <span role="img" aria-label={why} title={why} className="set-nav__mark" data-testid={`settings-category-${page.key}-mark`}>
      <TriangleAlert size={13} strokeWidth={1.5} aria-hidden />
    </span>
  );
}
