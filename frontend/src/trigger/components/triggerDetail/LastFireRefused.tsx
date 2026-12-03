import { Banner } from "../../../shared/ui/kit";
import { formatFireTs } from "../../model/outcome";
import { useTriggerFires } from "../../store/useTriggerFires";

/**
 * The Trigger's last fire was refused (API 0.46: no Runner can carry its Run):
 * when, and the reason with its remedy, in red at the top of its detail.
 * Mounted only while its `last_outcome` is `refused`.
 */
export default function LastFireRefused({ triggerId, refreshKey }: { triggerId: string; refreshKey?: number }) {
  const { fires } = useTriggerFires(triggerId, refreshKey);
  const last = fires[0];
  if (last?.outcome !== "refused") return null;
  const at = formatFireTs(last.ts);
  return (
    <div className="tg-detail__refused" data-testid="trigger-last-fire-refused">
      <Banner tone="failed" wrap title={at ? `Last fire refused · ${at}` : "Last fire refused"} text={last.reason ?? undefined} />
    </div>
  );
}
