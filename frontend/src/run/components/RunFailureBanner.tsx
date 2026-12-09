import { useMemo } from "react";
import { RotateCcw } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { runContext } from "../../shared/extensions/context";
import type { RunFailure } from "../../shared/extensions/contract";
import { ExtensionActionButtons } from "../../shared/extensions/ExtensionActions";
import { openNewRunAgain } from "../../shared/extensions/newRun";
import { Banner, Button } from "../../shared/ui/kit";
import { preparationFailureDetail, preparationFailureTitle } from "../model/runPreparation";
import { startAgainPrefill } from "../model/startAgain";

/**
 * Why a Run ended non-green (#503, #752), first in its Info tab: clicking a
 * red dot lands there. A Run whose preparation on its Runner failed
 * (CORE-442, an Échec de préparation) says where, its cause and its remedy
 * apart, and offers « Start again » (New Run, prefilled). On a failed Run,
 * the extensions' actions (`run/failure`, API 0.49) sit before it, each
 * shown for the failure it remedies.
 */
export default function RunFailureBanner({ run }: { run: RunState }) {
  const reason = run.failure_reason;
  const prepared = run.status === "failed" ? run.preparation_failure : undefined;
  const extra = useMemo(() => {
    const failure: RunFailure = {
      reason: reason ?? "",
      phase: prepared?.phase ?? null,
      cause: prepared?.cause ?? null,
      remedy: prepared?.remedy ?? null,
      code: prepared?.code ?? null,
    };
    return { run: runContext(run), failure };
  }, [run, reason, prepared]);
  if (!reason) return null;
  const tone = run.status === "halted" ? "blocked" : run.status === "skipped" ? "skipped" : "failed";
  const title = run.status === "halted" ? "Halted" : run.status === "skipped" ? "Skipped" : "Failed";
  const actions =
    run.status === "failed" ? (
      <>
        <ExtensionActionButtons
          location="run/failure"
          extra={extra}
          className="inline-flex items-center gap-2"
          buttonClassName="d-btn d-btn--sm"
          iconSize={12}
          labelled
        />
        {prepared && (
          <Button
            size="sm"
            tone="primary"
            icon={RotateCcw}
            onClick={() => openNewRunAgain(startAgainPrefill(run), run.pipeline_id)}
            title="Opens New Run with this Run's Projet, repositories, pipeline and prompt"
            data-testid="run-start-again"
          >
            Start again
          </Button>
        )}
      </>
    ) : undefined;
  return (
    <div data-testid="run-failure-reason">
      <Banner
        tone={tone}
        title={prepared ? preparationFailureTitle(prepared) : title}
        wrap={!!prepared}
        detail={prepared ? preparationFailureDetail(prepared) : reason}
        detailTestId="run-failure-reason-text"
        actions={actions}
      />
    </div>
  );
}
