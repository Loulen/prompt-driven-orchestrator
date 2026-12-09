import { useMemo } from "react";
import { Network, X } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";
import { useBackdropDismiss } from "../../../shared/ui/kit/backdropDismiss";
import { withOwnId, type HostedDiagram } from "../../../shared/ui/diagramHost";
import { useLightboxLayer } from "../../../shared/ui/useLightboxLayer";

/**
 * CORE-427: a diagram opened large, in the lightbox layer (z-60, above the
 * artefact modal, like `ImageLightbox`): `inset: 16px`, the artefact header,
 * the SVG fitted to the room left (contain). The Agrandir shortcut, Escape,
 * the Close button and a click on the backdrop close it; the modal under it
 * is left as it was (size, scroll).
 */
export default function DiagramOverlay({
  diagram,
  portName,
  path,
  onClose,
}: {
  diagram: HostedDiagram;
  portName: string;
  /** The file the diagram comes from, its name in the header. */
  path?: string;
  onClose: () => void;
}) {
  useLightboxLayer(onClose);

  const backdrop = useBackdropDismiss(onClose, true, { stopPropagation: true });
  const svg = useMemo(() => withOwnId(diagram.svg, diagram.svgId, "large"), [diagram]);
  const file = path?.split("/").pop();

  return (
    <div className="art-scrim art-scrim--enlarged z-[60]" data-testid="diagram-scrim" {...backdrop}>
      <div
        className="art art--enlarged"
        role="dialog"
        aria-modal="true"
        aria-label="Diagram"
        data-testid="diagram-overlay"
      >
        <header className="art__head">
          <span className="art__title">
            <Network size={14} strokeWidth={1.5} aria-hidden />
            <span className="art__port">Diagram</span>
            <span className="art__path">{[portName, file].filter(Boolean).join(" · ")}</span>
          </span>
          <span className="d-grow" />
          <IconButton icon={X} label="Close" kbd="Esc" onClick={onClose} data-testid="diagram-close" />
        </header>
        <div className="art__diagram" data-testid="diagram-large" dangerouslySetInnerHTML={{ __html: svg }} />
      </div>
    </div>
  );
}
