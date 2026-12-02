/**
 * The node panel's mode the Actor chose (CONTEXT.md « Mode Conversation »),
 * read from their Apparence (`useAppearance`, ADR-0096): the session tabs of
 * every node panel and the « Node panel » row of Settings › Appearance read
 * the same value, and another browser of the same Actor finds it at its next
 * load.
 */
import { nodePanelMode, withNodePanelMode, type NodePanelMode } from "../lib/appearance";
import { updateAppearance, useAppearance } from "./useAppearance";

export function setNodePanelMode(mode: NodePanelMode): void {
  updateAppearance((appearance) => withNodePanelMode(appearance, mode));
}

export function useNodePanelMode(): { mode: NodePanelMode; setMode: (mode: NodePanelMode) => void } {
  return { mode: nodePanelMode(useAppearance()), setMode: setNodePanelMode };
}
