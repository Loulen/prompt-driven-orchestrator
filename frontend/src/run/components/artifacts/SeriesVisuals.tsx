import { useLayoutEffect, useMemo } from "react";
import ZoomableMermaid, { type SeriesSlot } from "../../../shared/ui/ZoomableMermaid";
import type { VisualSeries } from "../../../shared/ui/visualSeries";
import ZoomButton from "./ZoomButton";

/** An embedded image: a visual of the series, opened on a click. */
export function SeriesImage({
  src,
  alt,
  at,
  series,
}: {
  src: string | undefined;
  alt: string | undefined;
  at: number | undefined;
  series: VisualSeries;
}) {
  useLayoutEffect(() => {
    if (src === undefined || at === undefined) return;
    return series.register(at, { kind: "image", src, alt: alt || undefined });
  }, [series, at, src, alt]);
  return (
    <ZoomButton
      name={alt || undefined}
      className="rounded"
      onClick={() => {
        if (src === undefined) return;
        if (at === undefined) series.openAlone({ kind: "image", src, alt: alt || undefined });
        else series.open(at);
      }}
    >
      <img src={src} alt={alt ?? ""} className="rounded transition-opacity hover:opacity-90" />
    </ZoomButton>
  );
}

/** A mermaid fence: a visual of the series once it renders, opened by Expand. */
export function SeriesMermaid({ source, at, series }: { source: string; at: number | undefined; series: VisualSeries }) {
  const slot = useMemo<SeriesSlot | undefined>(
    () =>
      at === undefined
        ? undefined
        : { register: () => series.register(at, { kind: "mermaid", source }), open: () => series.open(at) },
    [series, at, source],
  );
  return <ZoomableMermaid source={source} series={slot} />;
}
