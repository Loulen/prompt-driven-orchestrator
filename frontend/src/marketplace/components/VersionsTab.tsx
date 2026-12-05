import { CircleCheck, CircleX } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import { Chip } from "../../shared/ui/kit";
import { publishedDay } from "../model/listing";

/** Every version a Source publishes, newest first, and whether this instance can install it. */
export default function VersionsTab({ listing }: { listing: ExtensionListing }) {
  return (
    <div className="mk-versions" data-testid="marketplace-versions">
      {listing.versions.map((version) => (
        <div className="mk-versions__row" key={version.version} data-testid={`marketplace-version-${version.version}`}>
          <span className="mk-mono">{version.version}</span>
          {listing.installed?.version === version.version && <Chip tone="done">Installed</Chip>}
          <span className="mk-versions__date">{publishedDay(version.published_at) ?? ""}</span>
          {version.compatible ? (
            <span className="mk-versions__ok">
              <CircleCheck size={13} aria-hidden /> Compatible
            </span>
          ) : (
            <span className="mk-versions__no" title={version.incompatibility?.reason}>
              <CircleX size={13} aria-hidden /> {version.incompatibility?.short ?? "Not compatible"}
              <span className="mk-versions__reason">{version.incompatibility?.reason}</span>
            </span>
          )}
        </div>
      ))}
    </div>
  );
}
