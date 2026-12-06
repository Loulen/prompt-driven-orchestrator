import { ArrowUpCircle, CircleX } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { SettingsIcon } from "../../shared/ui/brand/AccentIcons";
import { Button, IconButton, TextTooltip } from "../../shared/ui/kit";
import { newest, whyNotInstallable } from "../model/listing";
import LetterIcon from "./LetterIcon";

/**
 * One extension of one Source in the list: its icon, name, version, one line
 * of description and its Source, and on the right what can be done with it:
 * Install, the cog of an installed one (with « Update available » when its
 * Source publishes a newer version), or why it cannot be installed here.
 */
export default function ListRow({
  listing,
  selected,
  onSelect,
  onInstall,
  installRefusal,
  hasSettingsPage,
  onOpenSettings,
}: {
  listing: ExtensionListing;
  selected: boolean;
  onSelect: () => void;
  onInstall: () => void;
  /** Why the caller may not install, when they may not. */
  installRefusal?: string;
  hasSettingsPage: boolean;
  onOpenSettings: () => void;
}) {
  const shown = listing.installed?.version ?? newest(listing)?.version ?? "";
  const blocked = whyNotInstallable(listing);
  return (
    <div
      className="mk-row"
      role="option"
      aria-selected={selected}
      data-selected={selected ? "true" : undefined}
      tabIndex={0}
      data-testid={`marketplace-row-${listing.id}`}
      onClick={onSelect}
      onKeyDown={(event) => {
        if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
          event.preventDefault();
          onSelect();
        }
      }}
    >
      <LetterIcon id={listing.id} name={listing.name} />
      <div className="mk-row__body">
        <div className="mk-row__title">
          <span className="mk-row__name">{listing.name}</span>
          <span className="mk-row__version">{shown}</span>
        </div>
        <div className="mk-row__desc">{listing.description}</div>
        <div className="mk-row__foot">
          <span className="mk-row__source" title={listing.source}>
            {listing.source}
          </span>
          <span className="mk-row__act" onClick={(event) => event.stopPropagation()} onKeyDown={(event) => event.stopPropagation()}>
            {listing.installed ? (
              <>
                {listing.installed.update_available && (
                  <TextTooltip text={`Version ${listing.installed.update_available} is available`}>
                    <span className="mk-row__update" data-testid={`marketplace-update-${listing.id}`}>
                      <ArrowUpCircle size={12} aria-hidden /> Update available
                    </span>
                  </TextTooltip>
                )}
                {hasSettingsPage && (
                  <IconButton
                    icon={SettingsIcon}
                    label={`${listing.name} settings`}
                    size="sm"
                    onClick={onOpenSettings}
                  />
                )}
              </>
            ) : blocked ? (
              <TextTooltip text={blocked.reason}>
                <span className="mk-row__why" data-testid={`marketplace-why-${listing.id}`}>
                  <CircleX size={12} aria-hidden /> {blocked.short}
                </span>
              </TextTooltip>
            ) : (
              <Button size="sm" disabledReason={installRefusal} onClick={onInstall}>
                Install
              </Button>
            )}
          </span>
        </div>
      </div>
    </div>
  );
}

