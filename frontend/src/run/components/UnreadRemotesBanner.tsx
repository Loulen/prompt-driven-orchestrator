import type { UnreadRemote } from "../../shared/generated/UnreadRemote";
import { Banner } from "../../shared/ui/kit";

/**
 * The remotes of the Run's repository that could not be read before its cut:
 * its branch comes from another one, so the Run went on without them. git's
 * own words in full on hover.
 */
export default function UnreadRemotesBanner({ unread }: { unread: UnreadRemote[] | undefined }) {
  if (!unread?.length) return null;
  return (
    <div data-testid="run-unread-remotes">
      {unread.map((r) => (
        <div key={r.remote}>
          <Banner tone="skipped" title="Remote not read" text={`${r.remote} (${r.host})`} />
          <div className="ei-idline" title={`${r.url}\n${r.message}`}>
            {r.message}
          </div>
        </div>
      ))}
    </div>
  );
}
