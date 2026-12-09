import { Moon, Play } from "lucide-react";
import type { SetAside } from "../../../shared/generated/SetAside";
import { Button } from "../../../shared/ui/kit";
import { setAsideBanner } from "../../model/setAside";
import { useResumeSetAside } from "../../store/useResumeSetAside";
import { useWaitingLabel } from "../../store/useWaitingLabel";
import NodeBanner from "./NodeBanner";

/** « Resume »: the Reprise of a Run set aside, without an answer. */
export function ResumeSetAsideButton({ runId, testId }: { runId: string; testId: string }) {
  const { resume, pending, refused } = useResumeSetAside(runId);
  return (
    <Button
      size="sm"
      icon={Play}
      onClick={resume}
      pending={pending && "Resuming…"}
      disabledReason={refused}
      title="Resumes it without an answer, to type in its terminal"
      data-testid={testId}
    >
      Resume
    </Button>
  );
}

/** Under the last screen of a node set aside: why it is read only, and Resume. */
export function SetAsideTerminalFooter({ runId, resume }: { runId: string; resume: boolean }) {
  return (
    <div className="ri-term-foot" data-testid="set-aside-terminal-foot">
      <Moon size={13} strokeWidth={1.5} aria-hidden />
      <span className="ri-term-foot__text">
        Read-only: the last screen before it was set aside. Answer below, or resume to type here.
      </span>
      {resume && <ResumeSetAsideButton runId={runId} testId="set-aside-terminal-resume" />}
    </div>
  );
}

/**
 * A node of a Run set aside (ADR-0133): its session stopped and its place
 * given back, with Resume; its Reprise under way; or its wait for a Runner.
 */
export default function SetAsideBanner({ runId, setAside }: { runId: string; setAside: SetAside }) {
  const banner = setAsideBanner(setAside);
  const since = useWaitingLabel(banner.resume ? setAside.since : undefined)?.replace(/^waiting /, "");
  return (
    <NodeBanner
      tone={banner.tone}
      title={banner.title}
      text={banner.text}
      testId="set-aside-banner"
      data={{ "data-phase": setAside.phase }}
      aside={since && <span data-testid="set-aside-banner-since">{since}</span>}
      actions={banner.resume && <ResumeSetAsideButton runId={runId} testId="set-aside-resume" />}
    >
      {setAside.phase === "set_aside" && setAside.refusal && (
        <ul className="ri-banner__list" data-testid="set-aside-refusal">
          <li>Resume refused: {setAside.refusal}</li>
        </ul>
      )}
    </NodeBanner>
  );
}
