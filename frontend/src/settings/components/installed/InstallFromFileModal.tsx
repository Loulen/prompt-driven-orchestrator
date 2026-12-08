import { useState } from "react";
import { Button, Field, Modal, TextInput, Banner, usePending } from "../../../shared/ui/kit";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { installExtensionFromFile } from "../../api/installedExtensions";

/**
 * Install an extension from a file of the daemon's machine: the folder or the
 * executable. The extension is started and judged before it joins the instance;
 * a refusal says why and nothing stays.
 */
export default function InstallFromFileModal({
  onClose,
  onInstalled,
}: {
  onClose: () => void;
  onInstalled: (extension: ExtensionView) => void;
}) {
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const install = usePending();
  const ready = path.trim().length > 0;

  const submit = () => {
    if (!ready) return;
    setError(null);
    void install
      .run(() => installExtensionFromFile(path.trim()))
      .then(
        (extension) => {
          if (!extension) return;
          onInstalled(extension);
          onClose();
        },
        (cause: unknown) => setError(cause instanceof Error ? cause.message : "The extension was not installed."),
      );
  };

  return (
    <Modal
      title="Install from a file"
      size="m"
      onClose={onClose}
      onSubmit={submit}
      locked={install.pending ? "Installing…" : undefined}
      data-testid="install-extension-modal"
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={!ready} pending={install.pending ? "Installing…" : false} onClick={submit}>
            Install
          </Button>
        </>
      }
    >
      <Field label="Folder or executable" help="A path on the machine the daemon runs on.">
        <TextInput
          data-autofocus
          value={path}
          placeholder="/path/to/extension"
          onChange={(event) => setPath(event.target.value)}
        />
      </Field>
      {error && (
        <Banner tone="failed" title="Not installed" detail={error} />
      )}
    </Modal>
  );
}
