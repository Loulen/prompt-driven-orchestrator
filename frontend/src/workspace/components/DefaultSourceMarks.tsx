/**
 * What the source-branch field shows of the **default branche source** (ADR
 * draft-la-branche-source-par-defaut-est-distante, design CORE-380): a globe
 * and `default` for the remote's default or the Projet's branch — « Fetching
 * origin… » while the form fetches —, a disk and an amber `local` without a
 * remote. The detail is the field's tooltip, never a help line.
 */

import { Globe, HardDrive, Loader2 } from "lucide-react";
import type { DefaultSource } from "../../shared/generated/DefaultSource";

/** The field's leading glyph for the default branche source. */
export function DefaultSourceIcon({ source }: { source: DefaultSource }) {
  const Icon = source.kind === "local_head" ? HardDrive : Globe;
  return <Icon size={13} strokeWidth={1.5} className="shrink-0 text-text-3" aria-hidden />;
}

/** The field's trailing mark for the default branche source. */
export function DefaultSourceChip({
  source,
  fetching,
  testIdPrefix,
}: {
  source: DefaultSource;
  fetching: boolean;
  testIdPrefix: string;
}) {
  if (source.kind === "local_head") {
    return (
      <span className="ln-branch__local" data-testid={`${testIdPrefix}-local`}>
        local
      </span>
    );
  }
  if (fetching) {
    return (
      <span className="ln-sel__count ln-branch__fetching" data-testid={`${testIdPrefix}-fetching`}>
        <Loader2 size={11} className="animate-spin" aria-hidden />
        Fetching origin…
      </span>
    );
  }
  return (
    <span className="ln-sel__count" data-testid={`${testIdPrefix}-default`}>
      default
    </span>
  );
}
