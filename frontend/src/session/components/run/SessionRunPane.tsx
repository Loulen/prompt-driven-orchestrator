import { ExternalLink } from "lucide-react";
import { followDeepLink, isFollowable } from "../../../shared/extensions/deepLink";
import type { RunState } from "../../../shared/generated/RunState";
import { Button, Chip } from "../../../shared/ui/kit";
import { sessionOfRun } from "../../model/sessionRun";
import LiveArtifacts from "../hosted/LiveArtifacts";
import SessionActions from "../hosted/SessionActions";
import SessionHeader from "../hosted/SessionHeader";
import SessionTabs from "../hosted/SessionTabs";
import SessionWaiting from "../hosted/SessionWaiting";
import SessionRunDetails from "./SessionRunDetails";
import "./sessionRun.css";

/**
 * The right pane of the page of a Run de session: what it is, its Artefacts
 * live and its journal, then the way to what opened it and its end. Archived,
 * the daemon holds no session any more: what its Run says of it is left.
 */
export default function SessionRunPane({ run }: { run: RunState }) {
  const session = sessionOfRun(run.run_id);
  const archived = run.status === "archived";
  const opener = run.session;
  const link = opener?.link && isFollowable(opener.link) ? opener.link : null;
  return (
    <aside className="sr-pane" data-testid="session-run-pane">
      <SessionHeader
        session={session}
        name={run.name || run.pipeline_name}
        actions={archived && <Chip tone="skipped">Archived</Chip>}
      />
      <SessionWaiting session={session} />
      <div className="sr-pane__body">
        {archived ? (
          <SessionRunDetails run={run} />
        ) : (
          <SessionTabs
            session={session}
            details={
              <>
                <SessionRunDetails run={run} />
                <LiveArtifacts session={session} />
              </>
            }
          />
        )}
      </div>
      <div className="sr-pane__foot">
        <SessionActions session={session}>
          {opener && link && (
            <Button icon={ExternalLink} onClick={() => followDeepLink(link)} data-testid="session-open-origin">
              Open the {opener.kind}
            </Button>
          )}
        </SessionActions>
      </div>
    </aside>
  );
}
