import { useState } from "react";
import { Download } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { SettingsIcon } from "../../shared/ui/brand/AccentIcons";
import { Button, Chip, IconButton, Tabs } from "../../shared/ui/kit";
import { newest, newestCompatible, publishedDay, whyNotInstallable } from "../model/listing";
import CapabilitiesList from "./CapabilitiesList";
import LetterIcon from "./LetterIcon";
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
  hasSettingsPage,
  onOpenSettings,
}: {
  listing: ExtensionListing;
  /** The other extensions of the same repository that are listed, to select. */
  siblings: ExtensionListing[];
  onSelectSibling: (listing: ExtensionListing) => void;
  onInstall: () => void;
  installRefusal?: string;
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
  return (
    <div className="mk-detail" data-testid="marketplace-detail">
      <header className="mk-detail__head">
        <LetterIcon id={listing.id} name={listing.name} size="lg" />
        <div className="mk-detail__id">
          <h2 className="mk-detail__name">{listing.name}</h2>
          <p className="mk-detail__desc">{listing.description}</p>
          <div className="mk-detail__meta">
            <span className="mk-mono">{listing.source}</span>
            {shown && <span className="mk-mono">{shown.version}</span>}
            {shown && <span>Extension API {shown.contract}</span>}
            {published && <span>Published {published}</span>}
          </div>
        </div>
        <div className="mk-detail__acts">
          {listing.installed ? (
            <Chip tone="done" mono>
              {`Installed · ${listing.installed.version}`}
            </Chip>
          ) : latest ? (
            <Button tone="primary" icon={Download} disabledReason={installRefusal} onClick={onInstall}>
              {`Install ${latest.version}`}
            </Button>
          ) : (
            <Button tone="primary" icon={Download} disabledReason={blocked?.reason}>
              Install
            </Button>
          )}
          {listing.installed?.update_available && (
            <Chip mono>{`Update available · ${listing.installed.update_available}`}</Chip>
          )}
          {listing.installed && hasSettingsPage && (
            <IconButton icon={SettingsIcon} label={`${listing.name} settings`} onClick={onOpenSettings} />
          )}
        </div>
      </header>
      {siblings.length > 0 && (
        <div className="mk-detail__also" data-testid="marketplace-siblings">
          <span>Also from {listing.source.split("/")[1] ?? listing.source}:</span>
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
        {tab === "versions" && <VersionsTab listing={listing} />}
        {tab === "capabilities" && <CapabilitiesList capabilities={capabilities} />}
      </div>
    </div>
  );
}
