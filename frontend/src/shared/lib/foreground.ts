/**
 * The surfaces in the foreground (CONTEXT.md › *Surface au premier plan*): the
 * target of the Agrandir shortcut is the highest of the registered surfaces,
 * never the one with the focus or under the pointer. A surface registers while
 * it may be aimed at, in its layer; a modal that cannot enlarge registers as a
 * **screen**: it hides what is under it without being a target.
 */

/** The layers, lowest first: the node's terminal, a modal, the Visionneuse (a visual opened large). */
export type SurfaceLayer = "terminal" | "modal" | "lightbox";

const LAYER_RANK: Record<SurfaceLayer, number> = { terminal: 0, modal: 1, lightbox: 2 };

/** A surface the shortcut enlarges or collapses. */
export interface TargetSurface {
  kind: "target";
  layer: SurfaceLayer;
  /** Enlarge it, or bring it back to its place. */
  toggle: () => void;
  /** A surface inside it that goes first when there is one (the artefact
   *  modal's first visible diagram). */
  preferred?: () => TargetSurface | null;
  /** Whether it is on screen now; absent: while registered. A surface kept
   *  mounted under a hidden pane neither aims nor hides. */
  shown?: () => boolean;
  /** Its element: within a layer, a surface inside another is above it,
   *  whatever their order of registration (React registers a child first). */
  node?: () => Element | null;
}

/** A surface that is no target, and hides everything under it. */
export interface ScreenSurface {
  kind: "screen";
  layer: SurfaceLayer;
  shown?: () => boolean;
  node?: () => Element | null;
}

export type Surface = TargetSurface | ScreenSurface;

/**
 * The target of the shortcut in a stack listed in order of registration: the
 * highest layer, the last registered within it unless it holds the other (a
 * modal and the confirmation opened in it); nothing when that is a screen.
 */
export function resolveForeground(stack: readonly Surface[]): TargetSurface | null {
  let top: Surface | null = null;
  for (const surface of stack) {
    if (surface.shown && !surface.shown()) continue;
    if (top === null || LAYER_RANK[surface.layer] > LAYER_RANK[top.layer]) top = surface;
    else if (LAYER_RANK[surface.layer] === LAYER_RANK[top.layer] && !holds(surface, top)) top = surface;
  }
  if (top === null || top.kind === "screen") return null;
  return top.preferred?.() ?? top;
}

/** Whether `outer`'s element contains `inner`'s. */
function holds(outer: Surface, inner: Surface): boolean {
  const a = outer.node?.();
  const b = inner.node?.();
  return !!a && !!b && a !== b && a.contains(b);
}

export interface ForegroundRegistry {
  /** Register a surface; the returned function unregisters it (once). */
  register: (surface: Surface) => () => void;
  resolve: () => TargetSurface | null;
}

export function createForegroundRegistry(): ForegroundRegistry {
  // One entry per registration, so registering the same surface twice and
  // unregistering one leaves the other.
  const stack: { surface: Surface }[] = [];
  return {
    register(surface) {
      const entry = { surface };
      stack.push(entry);
      return () => {
        const at = stack.indexOf(entry);
        if (at >= 0) stack.splice(at, 1);
      };
    },
    resolve: () => resolveForeground(stack.map((entry) => entry.surface)),
  };
}

/** Is the element on screen: attached, and under no `hidden` (an inactive tab kept mounted) nor `inert` ancestor? */
export function isOnScreen(el: Element | null): boolean {
  return !!el && el.isConnected && el.closest("[hidden], [inert]") === null;
}

/** The interface's registry: one foreground for the whole app. */
export const foreground = createForegroundRegistry();
