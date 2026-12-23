import { useEffect, useState, type ComponentType, type ReactElement, type ReactNode } from "react";
import ViewLoadFailed from "../ui/ViewLoadFailed";

/**
 * A view whose code loads when it is first shown, not with the page: the entry
 * file holds what the shell draws at once, and the canvas, the terminal, the
 * Markdown, the diffs, Settings… come in files of their own.
 *
 * Unlike `React.lazy`, a view already loaded when its host mounts renders at
 * once, in the same commit: no Suspense, no flash. (Under `shownWhen`, a host
 * mounted before the code came draws the fallback for one commit at the first
 * opening.) {@link preloadViews} loads them all once the page is idle, so a page
 * left open across an update of the daemon, whose files changed names, still has
 * every view. A file that does not come is said in place of its view
 * (`ViewLoadFailed`), with a reload, and never takes the page down: what is
 * typed elsewhere stays.
 */
export interface LazyViewOptions<P> {
  /** `false`: not loaded in the background (a page of its own, always opened fresh). */
  preload?: boolean;
  /** Whether the view shows something with these props: until it first does,
   *  nothing is loaded nor mounted (a closed modal kept in the tree). Once it
   *  did, it stays mounted, as it would without the split. */
  shownWhen?: (props: P) => boolean;
  /** The view is a window over the page: what closes it. The failure is then a
   *  window too, which closes the same way. */
  closedBy?: (props: P) => () => void;
  /** Drawn while the code loads. */
  fallback?: ReactNode;
  /** Drawn above the view's place until its code is there, and above its
   *  failure: what the view's own header holds for others (a strip of tabs). */
  header?: ReactNode;
}

type Module<P> = { default: ComponentType<P> };

const preloads = new Set<() => Promise<unknown>>();

export function lazyView<P extends object>(
  load: () => Promise<Module<P>>,
  { preload = true, shownWhen, closedBy, fallback = null, header = null }: LazyViewOptions<P> = {},
  /** The component itself, when the bundler inlined it (the unit tests: `vite.config.ts`). */
  inlined?: () => ComponentType<P>,
): (props: P) => ReactElement | null {
  let ready: ComponentType<P> | null = null;
  let loading: Promise<ComponentType<P>> | null = null;
  const ensure = () => {
    loading ??= load().then(
      (module) => {
        ready = module.default;
        preloads.delete(ensure);
        return module.default;
      },
      (cause) => {
        // The next opening asks again. Chromium answers a file that failed once
        // from its module map, until the page reloads: hence the reload offered.
        loading = null;
        throw cause;
      },
    );
    return loading;
  };
  if (preload && !inlined) preloads.add(ensure);

  function View(props: P) {
    // In state, never read from the closure in render: a component drawn
    // before the code arrived must be drawn again once it has.
    const [Component, setComponent] = useState<ComponentType<P> | null>(() => ready ?? inlined?.() ?? null);
    const [failed, setFailed] = useState(false);
    const [mounted, setMounted] = useState(false);
    const shown = !shownWhen || shownWhen(props);
    if (shown && Component && !mounted) setMounted(true);
    // Closed on a failure: the next opening asks for the code again.
    if (!shown && failed) setFailed(false);
    const missing = shown && !Component;
    useEffect(() => {
      if (!missing) return;
      let gone = false;
      ensure().then(
        (loaded) => !gone && setComponent(() => loaded),
        () => !gone && setFailed(true),
      );
      return () => {
        gone = true;
      };
    }, [missing]);
    if (Component && (shown || mounted)) return <Component {...props} />;
    if (!shown) return null;
    return (
      <>
        {header}
        {failed ? <ViewLoadFailed onClose={closedBy?.(props)} /> : fallback}
      </>
    );
  }
  return View;
}

const whenIdle = (work: () => void) =>
  typeof requestIdleCallback === "function" ? void requestIdleCallback(work, { timeout: 4_000 }) : void setTimeout(work, 200);

/**
 * Load every view (but those that opted out), one after the other, each at an
 * idle moment; a view just loaded may bring others. Not on a link that asks to
 * save data.
 */
export function preloadViews(): void {
  const { connection } = navigator as Navigator & { connection?: { saveData?: boolean } };
  if (connection?.saveData) return;
  const next = () => {
    const [ensure] = preloads;
    if (!ensure) return;
    preloads.delete(ensure);
    void ensure()
      .catch(() => {})
      .then(() => whenIdle(next));
  };
  whenIdle(next);
}
