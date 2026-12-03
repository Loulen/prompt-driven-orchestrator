import { useMemo } from "react";
import type { Components } from "react-markdown";
import type { Element } from "hast";
import MarkdownLink from "../../../shared/markdown/MarkdownLink";
import type { VisualSeries } from "../../../shared/ui/visualSeries";
import { SeriesImage, SeriesMermaid } from "./SeriesVisuals";

/** Where a node starts in the markdown source: its identity in the document's series. */
const offsetOf = (node: Element | undefined): number | undefined => node?.position?.start.offset;

/**
 * The markdown overrides of the artifact viewer: external links open a new tab,
 * deep links open their extension's page, a ```mermaid fence renders as a
 * diagram zoomable in place, and every image and diagram joins the document's
 * series (`useVisualSeries`): a click on an image, Expand on a diagram, opens
 * the Visionneuse on it, with the others of the document around.
 */
export function useMarkdownComponents(series: VisualSeries): Components {
  // #369: memoise the markdown component overrides so their identities survive a
  // poll-driven re-render (see the module-scope note on REMARK_PLUGINS). `series`
  // must be stable (the modal's `useVisualSeries` over a stable setter), which keeps the
  // `pre`/`img` references constant for the modal's whole lifetime — no remount of
  // the routed <ZoomableMermaid> (and of its zoom), hence no flicker.
  return useMemo<Components>(
    () => ({
      // #698: an absolute http(s) link leaves the app in a new tab; #29: a deep link
      // (`#/ext/…`) opens its extension's page. Relative links stay.
      a: MarkdownLink,
      img: ({ node, src, alt }) => (
        <SeriesImage
          src={typeof src === "string" ? src : undefined}
          alt={alt}
          at={offsetOf(node)}
          series={series}
        />
      ),
      // A ```mermaid fenced block parses to
      // <pre><code class="language-mermaid">src</code></pre>. Detect it on the
      // child <code> and unwrap to a rendered SVG diagram, zoomable in place; every other block falls
      // through to a plain <pre>. We override `pre` (not `code`) to avoid emitting a
      // <div> inside a <pre> (invalid nesting). Regular ```ts / ```bash fences are
      // untouched. (#240)
      pre: ({ node, children, ...rest }) => {
        const child = node?.children?.[0];
        const isMermaid =
          child?.type === "element" &&
          child.tagName === "code" &&
          ((child.properties?.className as string[]) ?? []).includes(
            "language-mermaid",
          );
        if (isMermaid) {
          const codeEl = child as Element;
          const text = codeEl.children?.[0];
          const source =
            text && text.type === "text" ? text.value.replace(/\n$/, "") : "";
          return <SeriesMermaid source={source} at={offsetOf(node)} series={series} />;
        }
        return <pre {...rest}>{children}</pre>;
      },
    }),
    [series],
  );
}
