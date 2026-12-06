import { useState } from "react";
import { Download } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { ExtensionView } from "../../shared/generated/ExtensionView";
import { Banner, Button, Field, Modal, Select, usePending } from "../../shared/ui/kit";
import { installFromSource } from "../api/marketplace";
import { newestCompatible } from "../model/listing";
import CapabilitiesList from "./CapabilitiesList";
import LetterIcon from "./LetterIcon";

/**
 * « Install <name> »: the version to take, then what the extension declares it
 * will do (its Capabilities). The primary button is the confirmation: nothing
 * is installed before it, and nothing else is asked.
 */
export default function InstallModal({
  listing,
  refusal,
  onClose,
  onInstalled,
}: {
  listing: ExtensionListing;
  /** Why the caller may not install, when they may not. */
  refusal?: string;
  onClose: () => void;
  onInstalled: (extension: ExtensionView) => void;
}) {
  const [version, setVersion] = useState(newestCompatible(listing)?.version ?? "");
  const [error, setError] = useState<string | null>(null);
  const install = usePending();
  const chosen = listing.versions.find((item) => item.version === version);
  const latest = listing.versions[0]?.version;

  const submit = () => {
    if (!chosen || !chosen.compatible || refusal) return;
    setError(null);
    void install
      .run(() => installFromSource(listing.source, listing.id, chosen.version))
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
      title={`Install ${listing.name}`}
      icon={<LetterIcon id={listing.id} name={listing.name} size="sm" />}
      size="m"
      onClose={onClose}
      onSubmit={submit}
      locked={install.pending ? "Installing…" : undefined}
      data-testid="marketplace-install-modal"
      actions={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button
            tone="primary"
            icon={Download}
            disabledReason={refusal}
            disabled={!chosen?.compatible}
            pending={install.pending ? "Installing…" : false}
            onClick={submit}
          >
            {chosen ? `Install ${chosen.version}` : "Install"}
          </Button>
        </>
      }
    >
      <Field label="Version">
        <Select
          label="Version"
          mono
          value={version || null}
          onChange={setVersion}
          options={listing.versions.map((item) => ({
            value: item.version,
            label: item.version === latest ? `${item.version} · latest` : item.version,
            hint: item.compatible ? undefined : item.incompatibility?.short,
            title: item.incompatibility?.reason,
            disabled: !item.compatible,
          }))}
        />
      </Field>
      <p className="mk-note">Capabilities of {listing.name}:</p>
      <CapabilitiesList capabilities={chosen?.capabilities ?? []} />
      {error && <Banner tone="failed" title="Not installed" detail={error} />}
    </Modal>
  );
}
