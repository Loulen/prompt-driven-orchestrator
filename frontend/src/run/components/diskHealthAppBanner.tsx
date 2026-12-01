import type { ReactNode } from "react";
import type { DiskHealth } from "../../shared/generated/DiskHealth";
import { seesTheFigures } from "../model/diskHealth";
import DiskHealthBanner from "./DiskHealthBanner";
import DiskHealthMemberBanner from "./DiskHealthMemberBanner";

/**
 * The core's application banner of the Santé du disque (CORE-396): at
 * `critical` only, the administrator's (figures and Runs) or the member's
 * (neither), as the daemon's answer tells; `null` otherwise.
 */
export function diskHealthAppBanner(health: DiskHealth | null): ReactNode {
  if (health?.level !== "critical") return null;
  return seesTheFigures(health) ? <DiskHealthBanner health={health} /> : <DiskHealthMemberBanner />;
}
