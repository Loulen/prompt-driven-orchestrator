import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import type { Powers } from "../../../shared/generated/Powers";
import { Button, Modal } from "../../../shared/ui/kit";
import CapabilitiesList from "../../../marketplace/components/CapabilitiesList";
import LetterIcon from "../../../marketplace/components/LetterIcon";

/**
 * « Capabilities of <name> » from a row of Settings › Extensions: the block the
 * Marketplace shows before an install, written by the core from what the
 * extension declared, the same for a compiled and an installed one.
 */
export default function CapabilitiesModal({
  extension,
  powers,
  onClose,
}: {
  extension: ExtensionView;
  powers: Powers;
  onClose: () => void;
}) {
  return (
    <Modal
      title={`Capabilities of ${extension.name}`}
      icon={<LetterIcon id={extension.id} name={extension.name} size="sm" />}
      size="m"
      onClose={onClose}
      data-testid="extension-capabilities-modal"
      actions={<Button onClick={onClose}>Close</Button>}
    >
      <CapabilitiesList powers={powers} />
    </Modal>
  );
}
