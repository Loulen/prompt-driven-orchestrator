/** The title bar's Expand / Collapse button of the kit's dialogs (CORE-428). */
import { Maximize2, Minimize2 } from "lucide-react";
import { IconButton } from "./controls";
import { shortcutKbd } from "../../lib/shortcuts";
import type { EnlargedDialog } from "./useEnlargedDialog";

/** Expand, or Collapse once enlarged, the Agrandir shortcut at the end of its tooltip. */
export function EnlargeButton({ enlarged, toggle }: EnlargedDialog) {
  return (
    <IconButton
      icon={enlarged ? Minimize2 : Maximize2}
      label={enlarged ? "Collapse" : "Expand"}
      kbd={shortcutKbd("agrandir")}
      data-testid="dialog-enlarge"
      data-enlarged={enlarged || undefined}
      onClick={toggle}
    />
  );
}
