import { CircleX } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { SettingsIcon } from "../../shared/ui/brand/AccentIcons";
import { Banner, Button, IconButton, StatusIcon, TextTooltip } from "../../shared/ui/kit";
import { changingLabel, newest, newestCompatible, whyNotInstallable, type Changing } from "../model/listing";
import type { VersionRefusal } from "../store/versionChangeStore";
import LetterIcon from "./LetterIcon";
import SourceName from "./SourceName";

/**
 * One extension of one Source in the list: its icon, name, version, one line
 * of description and its Source, and on the right what can be done with it:
 * Install, or for an installed one the cog and « Update » when its Source
 * publishes a newer version (the change in flight, in words, replaces the
 * button), or why it cannot be installed here. A refused update stays under
 * the row until dismissed.
 */
export default function ListRow({
  listing,
  selected,
  onSelect,
  onInstall,
  installRefusal,
  onUpdate,
  updateRefusal,
  changing,
  failure,
  onDismiss,
  hasSettingsPage,
  onOpenSettings,
}: {
  listing: ExtensionListing;
  selected: boolean;
  onSelect: () => void;
  onInstall: () => void;
  /** Why the caller may not install, when they may not. */
  installRefusal?: string;
  onUpdate: (version: string) => void;
  /** Why the caller may not update, when they may not. */
  updateRefusal?: string;
  changing: Changing | null;
  failure?: VersionRefusal;
  onDismiss: () => void;
  hasSettingsPage: boolean;
  onOpenSettings: () => void;
}) {
  const shown = listing.installed?.version ?? (newestCompatible(listing) ?? newest(listing))?.version ?? "";
  const blocked = whyNotInstallable(listing);
  const update = listing.installed?.update_available;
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
            <SourceName source={listing.source} />
          </span>
          <span className="mk-row__act" onClick={(event) => event.stopPropagation()} onKeyDown={(event) => event.stopPropagation()}>
            {listing.installed ? (
              <>
                {changing ? (
                  <span className="mk-row__busy" data-testid={`marketplace-changing-${listing.id}`}>
                    <StatusIcon kind="tone" status="running" label={changingLabel(changing)} size="sm" />
                    {changingLabel(changing)}
                  </span>
                ) : (
                  update && (
                    <Button
                      size="sm"
                      tone="primary"
                      data-testid={`marketplace-update-${listing.id}`}
                      disabledReason={updateRefusal}
                      onClick={() => onUpdate(update)}
                    >
                      Update
                    </Button>
                  )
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
        {failure && (
          <div className="mk-row__refused" onClick={(event) => event.stopPropagation()} onKeyDown={(event) => event.stopPropagation()}>
            <Banner
              tone="failed"
              title="Update refused"
              detail={failure.reason}
              detailTestId={`marketplace-refused-${listing.id}`}
              wrap
              actions={
                <Button size="sm" tone="ghost" onClick={onDismiss}>
                  Dismiss
                </Button>
              }
            />
          </div>
        )}
      </div>
    </div>
  );
}
