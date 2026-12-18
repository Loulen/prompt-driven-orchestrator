import { useId } from "react";
import { CalendarClock, Play, Save } from "lucide-react";
import { Button, Kbd, Tooltip } from "../../../shared/ui/kit";
import { baseName } from "../../../lib/homePath";
import type { NewRunForm } from "../../store/newRun/useNewRunForm";
import { CRON_TIME_ZONE, cronDependsOnZone } from "../../../trigger/model/cronPresets";

/** « +2 repos », the secondaries the Run receives besides its primary; empty without one. */
function moreRepos(secondaries: { path: string }[]): string {
  const n = secondaries.filter((repo) => repo.path.trim() !== "").length;
  return n === 0 ? "" : ` +${n} repo${n === 1 ? "" : "s"}`;
}

/**
 * No branch held (its list has not landed, CORE-515): the Run is cut from the
 * repository's default branch, which the daemon resolves (ADR-0117).
 */
export const DEFAULT_BRANCH = "default branch";

/**
 * Left of the footer: the close warning when attachments would be lost, else
 * what launches, in mono (`4 nodes · claude · shop-api@main +2 repos`, or the cron and
 * the pipeline of a Trigger).
 */
export function NewRunFooterNote({ form }: { form: NewRunForm }) {
  const {
    mode, attachments, closeWarning, attachmentsOverLimit, selectedPipeline, harness,
    instanceDefaultHarness, targetRepo, sourceBranch, resolvedCron, remoteUrl, cloneReused,
    secondaryRepos, noRepoLaunch, agentChoice, agentProfiles, inheritedAgent,
  } = form;
  if (closeWarning && attachments.length > 0) {
    return (
      <span className="ln-note ln-note--await" data-testid="attachments-close-warning">
        {attachments.length} attachment{attachments.length > 1 ? "s" : ""} lost on close
      </span>
    );
  }
  if (mode === "run" && attachmentsOverLimit) {
    return (
      <span className="ln-note ln-note--failed" data-testid="attachments-fix-hint">
        Attachments over the limit
      </span>
    );
  }
  if (remoteUrl && !noRepoLaunch) {
    return (
      <span className="ln-note" data-testid="clone-launch-note">
        {cloneReused ? "Existing clone" : "Clones first"}
      </span>
    );
  }
  const pipeline = selectedPipeline?.name ?? "no pipeline";
  // The schedule names the time zone it is read in, as its row does.
  const schedule = !resolvedCron
    ? "no schedule"
    : cronDependsOnZone(resolvedCron)
      ? `${resolvedCron} ${CRON_TIME_ZONE}`
      : resolvedCron;
  const text =
    mode === "run"
      ? [
          selectedPipeline ? `${selectedPipeline.node_count} node${selectedPipeline.node_count === 1 ? "" : "s"}` : null,
          // CORE-381: the profile the Run launches on when one is named (its own, or
          // the one it inherits from its Projet or the caller's default).
          (agentChoice?.mode === "profile"
            ? agentProfiles.find((profile) => profile.id === agentChoice.profile_id)?.name
            : (!agentChoice || agentChoice.mode === "inherit") && inheritedAgent.tier !== "instance"
              ? inheritedAgent.profileName
              : undefined) ||
            harness ||
            instanceDefaultHarness ||
            "claude",
          noRepoLaunch
            ? "no repository"
            : targetRepo.trim() ? `${baseName(targetRepo.trim())}@${sourceBranch || DEFAULT_BRANCH}${moreRepos(secondaryRepos)}` : null,
        ]
          .filter(Boolean)
          .join(" · ")
      : `${schedule} · ${pipeline}`;
  return (
    <span className="ln-note ln-mono" title={text} data-testid="new-run-summary">
      {text}
    </span>
  );
}

/** Right of the footer: Cancel, and Run / Create / Save, or the clone of a URL. */
export default function NewRunFooter({ form }: { form: NewRunForm }) {
  const {
    mode, editingTriggerId, submitting, attachments, requestClose, handleLaunch, canLaunch,
    launchBlockReason, canCreateTrigger, handleCreateTrigger, clone, cloning, cloneReused, noRepoLaunch,
  } = form;
  // CORE-383: « No repository » chosen, a URL still in the field is not cloned.
  const remoteUrl = !noRepoLaunch && form.remoteUrl;
  const launchReasonId = useId();
  const kbd = <Kbd>Ctrl ↵</Kbd>;
  return (
    <>
      <Button onClick={requestClose} data-testid="new-run-cancel">
        Cancel
      </Button>
      {remoteUrl ? (
        <Button
          tone="primary"
          onClick={() => void clone(mode === "run")}
          disabled={submitting && !cloning}
          pending={cloning && "Cloning…"}
          data-testid="clone-launch-button"
        >
          {mode === "run"
              ? cloneReused
                ? "Launch"
                : "Clone and launch"
              : cloneReused
                ? "Use the clone"
                : "Clone"}
        </Button>
      ) : mode === "run" ? (
        // A disabled button takes no focus nor hover: the reason hangs on a
        // wrapper, focusable only while provisioning blocks the launch.
        <Tooltip label={launchBlockReason ?? "Run"} kbd={launchBlockReason ? undefined : "Ctrl+Enter"} side="top">
          <span tabIndex={launchBlockReason ? 0 : undefined} className="ln-btnwrap" data-testid="launch-button-wrapper">
            <Button
              tone="primary"
              icon={Play}
              onClick={() => void handleLaunch()}
              disabled={!submitting && !canLaunch}
              pending={submitting && (attachments.length > 0 ? "Uploading…" : "Launching…")}
              aria-describedby={launchBlockReason ? launchReasonId : undefined}
              data-testid="launch-button"
            >
              Run
              {kbd}
            </Button>
            {launchBlockReason && (
              <span id={launchReasonId} className="d-sr">
                {launchBlockReason}
              </span>
            )}
          </span>
        </Tooltip>
      ) : (
        <Button
          tone="primary"
          icon={editingTriggerId ? Save : CalendarClock}
          onClick={handleCreateTrigger}
          disabled={!submitting && !canCreateTrigger}
          pending={submitting && (editingTriggerId ? "Saving…" : "Creating…")}
          data-testid={editingTriggerId ? "save-trigger-button" : "create-trigger-button"}
        >
          {editingTriggerId ? "Save" : "Create"}
          {kbd}
        </Button>
      )}
    </>
  );
}
