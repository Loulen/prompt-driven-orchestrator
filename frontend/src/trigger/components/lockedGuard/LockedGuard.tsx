import { FlaskConical, Lock } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button, TextInput } from "../../../shared/ui/kit";
import { withCode } from "../../../shared/ui/withCode";
import CheckFromPipeline from "./CheckFromPipeline";

/**
 * A guard the caller may not write (ACD-717), in a Trigger's detail and in
 * its form: the command readable under a lock, Test greyed, and a line that
 * says why and what to do instead. `command` is the saved guard, blank for
 * none.
 */
export default function LockedGuard({ command, refusal, small }: { command: string; refusal: string; small?: boolean }) {
  const { t } = useTranslation("trigger");
  return (
    <div className="tg-locked" data-testid="guard-locked">
      <div className="tg-locked__line">
        <span className="tg-locked__field">
          <TextInput
            mono
            readOnly
            className="tg-locked__input"
            aria-label={t("guard.command")}
            placeholder={t("guard.none")}
            title={command || undefined}
            value={command}
            data-testid="guard-command-locked"
          />
          <Lock size={12} strokeWidth={1.5} aria-hidden className="tg-locked__ic" />
        </span>
        <Button size={small ? "sm" : "md"} icon={FlaskConical} disabledReason={refusal} data-testid="guard-test-button">
          {t("guard.test")}
        </Button>
      </div>
      <p className="tg-locked__why" data-testid="guard-locked-reason">
        {refusal} {withCode(t("guard.instead"))} <CheckFromPipeline command={command} />
      </p>
    </div>
  );
}
