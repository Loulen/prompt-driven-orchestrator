import { CircleCheck, CircleX } from "lucide-react";
import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { VersionView } from "../../shared/generated/VersionView";
import { Button, Chip, TextTooltip } from "../../shared/ui/kit";
import { isRollBack, publishedDay } from "../model/listing";

/**
 * Every version a Source publishes, newest first: its date, whether it is on
 * disk, why it cannot run here, and for an installed extension the gesture
 * that makes it the one that runs (« Update to this », « Roll back to this »).
 */
export default function VersionsTab({
  listing,
  busy,
  refusal,
  onChoose,
}: {
  listing: ExtensionListing;
  /** A change of version is going on: the gestures wait. */
  busy: boolean;
  /** Why the caller may not change the version, when they may not. */
  refusal?: string;
  onChoose: (version: string) => void;
}) {
  const current = listing.installed?.version;
  return (
    <div className="mk-versions" data-testid="marketplace-versions">
      {listing.versions.map((version) => (
        <div className="mk-versions__row" key={version.version} data-testid={`marketplace-version-${version.version}`}>
          <span className="mk-mono">{version.version}</span>
          <span className="mk-versions__date">{publishedDay(version.published_at) ?? ""}</span>
          {version.on_disk && <Chip title="This version is on disk: choosing it needs no download">On disk</Chip>}
          {!version.compatible && (
            <TextTooltip text={version.incompatibility?.reason ?? "Not compatible"}>
              <span className="mk-versions__no">
                <CircleX size={13} aria-hidden /> {version.incompatibility?.short ?? "Not compatible"}
              </span>
            </TextTooltip>
          )}
          <span className="mk-versions__act">
            {current !== undefined && <Action version={version} current={current} busy={busy} refusal={refusal} onChoose={onChoose} />}
            {current === undefined && version.compatible && (
              <span className="mk-versions__ok">
                <CircleCheck size={13} aria-hidden /> Compatible
              </span>
            )}
          </span>
        </div>
      ))}
    </div>
  );
}

function Action({
  version,
  current,
  busy,
  refusal,
  onChoose,
}: {
  version: VersionView;
  current: string;
  busy: boolean;
  refusal?: string;
  onChoose: (version: string) => void;
}) {
  if (version.version === current) {
    return (
      <Chip tone="done" icon={CircleCheck}>
        Current
      </Chip>
    );
  }
  const label = isRollBack(current, version.version) ? "Roll back to this" : "Update to this";
  const why = !version.compatible ? (version.incompatibility?.reason ?? "Not compatible") : refusal;
  return (
    <Button
      size="sm"
      tone="ghost"
      disabledReason={why}
      pending={busy ? "Changing…" : false}
      onClick={() => onChoose(version.version)}
    >
      {label}
    </Button>
  );
}
