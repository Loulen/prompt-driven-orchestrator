import { useState } from "react";
import { ArrowUpCircle, Download, ListTree, Trash2 } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { SettingsIcon } from "../../shared/ui/brand/AccentIcons";
import { Banner, Button, IconButton, SplitButton, Tabs } from "../../shared/ui/kit";
import {
  changingLabel,
  newest,
  newestCompatible,
  publishedDay,
  sizeLabel,
  whyNotInstallable,
  type Changing,
} from "../model/listing";
import { sourceOrigin } from "../model/source";
import type { VersionRefusal } from "../store/versionChangeStore";
import CapabilitiesList from "./CapabilitiesList";
import LetterIcon from "./LetterIcon";
import SourceName from "./SourceName";
import ReadmeTab from "./ReadmeTab";
import VersionsTab from "./VersionsTab";

type DetailTab = "readme" | "versions" | "capabilities";

/**
 * The selected extension: header (icon, name, description, Source · version ·
 * Extension API · date), its primary action, a row of the repository's other
 * extensions, then the Readme, Versions and Capabilities tabs.
 */
export default function DetailPane({
  listing,
  siblings,
  onSelectSibling,
  onInstall,
  installRefusal,
  onChangeVersion,
  onRemove,
  onPurge,
  refusals,
  changing,
  failure,
  onDismiss,
  hasSettingsPage,
  onOpenSettings,
}: {
  listing: ExtensionListing;
  /** The other extensions of the same repository that are listed, to select. */
  siblings: ExtensionListing[];
  onSelectSibling: (listing: ExtensionListing) => void;
  onInstall: () => void;
  installRefusal?: string;
  /** Run this version (an update, a roll back); the confirmation it needs is asked by the caller. */
  onChangeVersion: (version: string) => void;
  onRemove: () => void;
  onPurge: () => void;
  /** Why the caller may not do each gesture, when they may not. */
  refusals: { update?: string; remove?: string; purge?: string };
  changing: Changing | null;
  failure?: VersionRefusal;
  onDismiss: () => void;
  hasSettingsPage: boolean;
  onOpenSettings: () => void;
}) {
  const [tab, setTab] = useState<DetailTab>("readme");
  const latest = newestCompatible(listing);
  const shown = listing.installed
    ? (listing.versions.find((v) => v.version === listing.installed?.version) ?? newest(listing))
    : (latest ?? newest(listing));
  const blocked = whyNotInstallable(listing);
  const capabilities = (latest ?? newest(listing))?.capabilities ?? [];
  const published = publishedDay(shown?.published_at);
  const update = listing.installed?.update_available;
  const kept = listing.installed ? undefined : listing.kept_data;
  return (
    <div className="mk-detail" data-testid="marketplace-detail">
      <header className="mk-detail__head">
        <LetterIcon id={listing.id} name={listing.name} size="lg" />
        <div className="mk-detail__id">
          <h2 className="mk-detail__name">{listing.name}</h2>
          <p className="mk-detail__desc">{listing.description}</p>
          <div className="mk-detail__meta">
            <span className="mk-mono" title={listing.source}>
              <SourceName source={listing.source} />
            </span>
            {shown && <span className="mk-mono">{shown.version}</span>}
            {shown && <span>Extension API {shown.contract}</span>}
            {published && <span>Published {published}</span>}
          </div>
        </div>
        <div className="mk-detail__acts">
          {listing.installed ? (
            <SplitButton
              tone={update ? "primary" : "default"}
              icon={update ? ArrowUpCircle : undefined}
              data-testid="marketplace-primary"
              disabledReason={update ? refusals.update : undefined}
              pendingReason={update ? undefined : `${listing.installed.version} is the newest version that runs here`}
              pending={changing ? changingLabel(changing) : false}
              onClick={() => update && onChangeVersion(update)}
              menuLabel={`${listing.name} actions`}
              entries={[
                { label: "Choose a version…", icon: ListTree, onSelect: () => setTab("versions") },
                { label: "Remove…", icon: Trash2, danger: true, disabledReason: refusals.remove, onSelect: onRemove },
              ]}
            >
              {update ? `Update to ${update}` : "Installed"}
            </SplitButton>
          ) : latest ? (
            <Button tone="primary" icon={Download} disabledReason={installRefusal} onClick={onInstall}>
              {`Install ${latest.version}`}
            </Button>
          ) : (
            <Button tone="primary" icon={Download} disabledReason={blocked?.reason}>
              Install
            </Button>
          )}
          {listing.installed && hasSettingsPage && (
            <IconButton icon={SettingsIcon} label={`${listing.name} settings`} onClick={onOpenSettings} />
          )}
        </div>
      </header>
      {siblings.length > 0 && (
        <div className="mk-detail__also" data-testid="marketplace-siblings">
          <span>Also from {sourceOrigin(listing.source)}:</span>
          {siblings.map((sibling) => (
            <button
              type="button"
              key={sibling.id}
              className="mk-chipbtn"
              onClick={() => onSelectSibling(sibling)}
            >
              <LetterIcon id={sibling.id} name={sibling.name} size="sm" />
              {sibling.name}
            </button>
          ))}
        </div>
      )}
      {failure && (
        <div className="mk-detail__banner">
          <Banner
            tone="failed"
            title="Update refused"
            detail={failure.reason}
            detailTestId="marketplace-detail-refused"
            wrap
            actions={
              <Button size="sm" tone="ghost" onClick={onDismiss}>
                Dismiss
              </Button>
            }
          />
        </div>
      )}
      {kept && (
        <div className="mk-detail__banner">
          <Banner
            tone="awaiting"
            title="Its data is still here"
            text="Install finds it again."
            detail={`${kept.path} · ${sizeLabel(kept.bytes)}`}
            wrap
            actions={
              <Button size="sm" tone="ghost" className="mk-danger" icon={Trash2} disabledReason={refusals.purge} onClick={onPurge}>
                Purge its data…
              </Button>
            }
          />
        </div>
      )}
      <Tabs
        label="Extension"
        value={tab}
        onChange={setTab}
        items={[
          { value: "readme", label: "Readme" },
          { value: "versions", label: "Versions", count: listing.versions.length },
          { value: "capabilities", label: "Capabilities", count: capabilities.length },
        ]}
      />
      <div className="mk-detail__body">
        {tab === "readme" && <ReadmeTab listing={listing} />}
        {tab === "versions" && (
          <VersionsTab
            listing={listing}
            busy={changing !== null}
            refusal={refusals.update}
            onChoose={onChangeVersion}
          />
        )}
        {tab === "capabilities" && <CapabilitiesList capabilities={capabilities} />}
      </div>
    </div>
  );
}
