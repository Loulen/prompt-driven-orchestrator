import { LayoutTemplate } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "../../../shared/ui/kit";
import { openStarterSetup } from "../../store/starterSetup";
import "./starterSetup.css";

/**
 * The second door into « Set up starter pipelines » (CORE-522): a ghost button
 * under « New pipeline » in the empty Pipelines list, a deliberate exception
 * to `ListEmpty`'s one button.
 */
export default function StarterSetupButton() {
  const { t } = useTranslation("pipeline");
  return (
    <div className="ss-door">
      <Button size="sm" tone="ghost" icon={LayoutTemplate} onClick={openStarterSetup} data-testid="pipelines-empty-starter-setup">
        {t("starterSetup.open")}
      </Button>
    </div>
  );
}
