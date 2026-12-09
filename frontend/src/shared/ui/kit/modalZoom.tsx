/**
 * The Zoom de modale's control in the title bar of the cadre de modale
 * (`modalFrame.tsx`).
 */
import { Minus, Plus } from "lucide-react";
import { IconButton, Segmented } from "./controls";
import { Popover } from "./menu";
import { Tooltip } from "./tip";
import { DEFAULT_MODAL_ZOOM, MAX_MODAL_ZOOM, MIN_MODAL_ZOOM, stepModalZoom } from "./modalFrameMemory";

/** The steps of the popover's zoom, plus the live one when it is between. */
const MODAL_ZOOM_PRESETS = [75, 100, 125, 150, 200] as const;

/** The presets of the popover, the live zoom in its place when it is between two. */
function presetsWith(zoom: number) {
  const zooms: number[] = (MODAL_ZOOM_PRESETS as readonly number[]).includes(zoom)
    ? [...MODAL_ZOOM_PRESETS]
    : [...MODAL_ZOOM_PRESETS, zoom].sort((a, b) => a - b);
  return zooms.map((z) => ({ value: String(z), label: `${z}%` }));
}

/**
 * The Zoom de modale control: inline − % + (a click on % gives 100 %), or the
 * `%` chip alone opening a popover laid out as the Zoom du terminal. The `%`
 * is lit (`--active`) while the zoom is not 100.
 */
export function ModalZoomControl({ zoom, inline, onChange }: { zoom: number; inline: boolean; onChange: (zoom: number) => void }) {
  const off = zoom === DEFAULT_MODAL_ZOOM ? "" : undefined;
  const out = (
    <IconButton
      icon={Minus}
      label="Zoom out"
      kbd="Ctrl −"
      size="sm"
      disabled={zoom <= MIN_MODAL_ZOOM}
      data-testid="modal-zoom-out"
      onClick={() => onChange(stepModalZoom(zoom, -1))}
    />
  );
  const into = (
    <IconButton
      icon={Plus}
      label="Zoom in"
      kbd="Ctrl +"
      size="sm"
      disabled={zoom >= MAX_MODAL_ZOOM}
      data-testid="modal-zoom-in"
      onClick={() => onChange(stepModalZoom(zoom, 1))}
    />
  );
  if (inline) {
    return (
      <div className="d-zoom" role="group" aria-label="Modal zoom" data-testid="modal-zoom" data-zoom={zoom}>
        {out}
        <Tooltip label="Reset modal zoom" kbd="Ctrl 0">
          <button
            type="button"
            className="d-zoompct"
            data-off={off}
            aria-label={`Modal zoom ${zoom}%, reset to 100%`}
            data-testid="modal-zoom-reset"
            onClick={() => onChange(DEFAULT_MODAL_ZOOM)}
          >
            {zoom}%
          </button>
        </Tooltip>
        {into}
      </div>
    );
  }
  return (
    <Popover
      label="Modal zoom"
      align="end"
      trigger={({ open, toggle }) => (
        <Tooltip label="Modal zoom" kbd="Ctrl + / −" disabled={open}>
          <button
            type="button"
            className="d-zoompct"
            data-off={off}
            aria-label={`Modal zoom ${zoom}%`}
            aria-haspopup="dialog"
            aria-expanded={open}
            data-testid="modal-zoom"
            data-zoom={zoom}
            onClick={toggle}
          >
            {zoom}%
          </button>
        </Tooltip>
      )}
    >
      <div className="d-zoompanel">
        <div className="d-zoompanel__head">
          <span className="d-zoompanel__title">Modal zoom</span>
          <span className="d-zoompanel__hint">this kind of modal, this browser</span>
        </div>
        <div className="d-zoompanel__row">
          {out}
          <Segmented label="Modal zoom" size="sm" items={presetsWith(zoom)} value={String(zoom)} onChange={(v) => onChange(Number(v))} />
          {into}
        </div>
      </div>
    </Popover>
  );
}
