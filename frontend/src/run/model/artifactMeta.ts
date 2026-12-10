import { formatBytes } from "./transcript";

/**
 * The meta line of an artifact modal's file: which Run, node and iteration it
 * comes from, its kind and its size. An injected component enlarged names its
 * kind only (CORE-482), as for a component written in a message.
 */
export function artifactMeta(shown: {
  component: boolean;
  runName: string | null;
  nodeId?: string;
  iter?: number;
  portType: string;
  size: number | null | undefined;
}): string {
  const parts = shown.component
    ? [shown.portType]
    : [
        shown.runName,
        shown.nodeId,
        shown.iter != null ? `iter ${shown.iter}` : null,
        shown.portType,
        shown.size != null ? formatBytes(shown.size) : null,
      ];
  return parts.filter(Boolean).join(" · ");
}
