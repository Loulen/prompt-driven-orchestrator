import { HardDrive } from "lucide-react";
import { Banner } from "../../shared/ui/kit";
import { DISK_BANNER_TITLE, memberBannerText } from "../model/diskHealth";

/**
 * The Santé du disque's banner for someone who is not an administrator
 * (CORE-396), at the `critical` level: the same banner, in the same place,
 * without a figure nor a Run. It cannot be dismissed.
 */
export default function DiskHealthMemberBanner() {
  return (
    <div data-testid="disk-health-member-banner">
      <Banner tone="failed" icon={HardDrive} title={DISK_BANNER_TITLE} text={memberBannerText()} />
    </div>
  );
}
