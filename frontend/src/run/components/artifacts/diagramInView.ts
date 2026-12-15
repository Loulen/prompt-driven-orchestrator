/**
 * The artifact modal's preferred target of the Agrandir shortcut (CORE-544):
 * while a mermaid diagram of its document shows in its body, even in part,
 * the shortcut opens the first one in the Visionneuse, as its own Expand
 * does; with none in view, the modal itself is the target (its cadre's Expand).
 */
import type { TargetSurface } from "../../../shared/lib/foreground";

/** The Expand of the first diagram showing in the modal's scrolled body, if any. */
export function firstDiagramInView(modal: HTMLElement | null): HTMLElement | null {
  const body = modal?.querySelector(".art__body");
  if (!body) return null;
  const view = body.getBoundingClientRect();
  for (const expand of body.querySelectorAll<HTMLElement>('[data-testid="mermaid-expand"]')) {
    const box = (expand.closest('[data-testid="mermaid-zoom"]') ?? expand).getBoundingClientRect();
    if (box.height > 0 && box.bottom > view.top && box.top < view.bottom) return expand;
  }
  return null;
}

/** That diagram as a target: the shortcut presses its Expand. */
export function diagramTarget(modal: HTMLElement | null): TargetSurface | null {
  const expand = firstDiagramInView(modal);
  return expand ? { kind: "target", layer: "modal", toggle: () => expand.click() } : null;
}
