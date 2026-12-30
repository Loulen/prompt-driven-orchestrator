import { Banner, Button } from "../../../shared/ui/kit";
import { formatFireTs } from "../../model/outcome";
import { useTriggerFires } from "../../store/useTriggerFires";

/** The lead an older fire record kept before its reason: the title already says refused. */
const REFUSED_LEAD = /^the Run is refused:\s*/i;

/**
 * The Trigger's last fire was refused (API 0.46: no Runner can carry its Run):
 * when, and the reason with its remedy, in red at the top of its detail.
 * Mounted only while its `last_outcome` is `refused`.
 */
export default function LastFireRefused({
  triggerId,
  refreshKey,
  onEdit,
  whyNotEdit,
}: {
  triggerId: string;
  refreshKey?: number;
  /** Opens the Trigger's form, where most refusals are corrected. */
  onEdit?: () => void;
  /** Why the caller may not edit it. */
  whyNotEdit?: string;
}) {
  const { fires } = useTriggerFires(triggerId, [], refreshKey);
  const last = fires[0];
  if (last?.outcome !== "refused") return null;
  const at = formatFireTs(last.ts);
  const reason = last.reason?.replace(REFUSED_LEAD, "") || undefined;
  return (
    <div className="tg-detail__refused" data-testid="trigger-last-fire-refused">
      <Banner
        tone="failed"
        wrap
        title={at ? `Last fire refused · ${at}` : "Last fire refused"}
        text={reason}
        actions={
          onEdit && (
            <Button size="sm" onClick={onEdit} disabledReason={whyNotEdit} data-testid="trigger-refused-edit">
              Edit the Trigger
            </Button>
          )
        }
      />
    </div>
  );
}
