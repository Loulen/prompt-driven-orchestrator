import { useCallback, useState } from "react";
import { ConfirmDialog, toast } from "../../shared/ui/kit";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { switchVersion } from "../api/marketplace";
import { confirmationFor, listingKey } from "../model/listing";
import { useMarketplaceStore } from "../store/marketplaceStore";
import { useVersionChangeStore } from "../store/versionChangeStore";

interface Options {
  /** Whether the extension has a screen to open from the toast. */
  hasScreen?: (id: string) => boolean;
  open?: (id: string) => void;
}

/**
 * Change the version an installed extension runs (an update, a roll back, any
 * published version), the one way both the Marketplace and Settings › Installed
 * do it. `request` asks the confirmation the change needs, if any, then runs it;
 * `dialog` is that confirmation, to render. A refusal stays in the store
 * (« Update refused ») until dismissed; success closes with a toast.
 */
export function useVersionChange({ hasScreen, open }: Options = {}) {
  const [asking, setAsking] = useState<{ listing: ExtensionListing; version: string } | null>(null);
  const store = useVersionChangeStore();

  const run = useCallback(
    async (listing: ExtensionListing, version: string) => {
      const key = listingKey(listing);
      store.begin(key, version);
      try {
        const extension = await switchVersion(listing.source, listing.id, version, true);
        toast(`${extension.name} now runs ${extension.version}.`, "success", {
          actionLabel: hasScreen?.(extension.id) ? "Open" : undefined,
          onAction: () => open?.(extension.id),
        });
      } catch (cause) {
        // The operation's own toast already said it; the banner keeps the reason.
        store.refuse(key, { version, reason: cause instanceof Error ? cause.message : "The update was refused." });
      } finally {
        store.end(key);
        void useMarketplaceStore.getState().reload();
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the store's actions are stable.
    [hasScreen, open],
  );

  const request = useCallback(
    (listing: ExtensionListing, version: string) => {
      if (confirmationFor(listing, version)) setAsking({ listing, version });
      else void run(listing, version);
    },
    [run],
  );

  const ask = asking ? confirmationFor(asking.listing, asking.version) : null;
  const dialog =
    asking && ask ? (
      <ConfirmDialog
        title={ask.title}
        consequence={ask.consequence}
        target={ask.target}
        actionLabel={ask.action}
        danger={ask.action === "Roll back"}
        onClose={() => setAsking(null)}
        onConfirm={() => {
          setAsking(null);
          void run(asking.listing, asking.version);
        }}
        data-testid="marketplace-version-confirm"
      >
        {ask.lines.map((line) => (
          <p className="d-confirm__line" key={line}>
            {line}
          </p>
        ))}
      </ConfirmDialog>
    ) : null;

  return {
    request,
    dialog,
    pending: store.pending,
    refusals: store.refusals,
    dismiss: store.dismiss,
  };
}
