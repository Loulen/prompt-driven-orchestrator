import { Copy } from "lucide-react";
import { useTranslation } from "react-i18next";
import { copyToClipboard } from "../../../shared/lib/clipboard";
import { Button, Popover } from "../../../shared/ui/kit";
import { toast } from "../../../shared/ui/toast";
import { guardScript } from "../../model/guardScript";

/**
 * « See how »: the same check made by a Script node at the start of the
 * pipeline, for who may not write a guard. The script runs the guard's
 * `command`, or an example without one.
 */
export default function CheckFromPipeline({ command }: { command: string }) {
  const { t } = useTranslation("trigger");
  const guarded = command.trim() !== "";
  const script = guardScript(command);
  const copy = async (close: () => void) => {
    if (await copyToClipboard(script)) {
      toast(t("guard.fromPipeline.copied"), "success");
      close();
    } else {
      toast(t("guard.fromPipeline.copyFailed"), "error");
    }
  };
  return (
    <Popover
      label={t("guard.fromPipeline.title")}
      align="end"
      className="tg-how"
      trigger={({ open, toggle }) => (
        <button
          type="button"
          className="ln-link"
          aria-expanded={open}
          aria-haspopup="dialog"
          onClick={toggle}
          data-testid="guard-see-how"
        >
          {t("guard.seeHow")}
        </button>
      )}
    >
      {(close) => (
        <div className="tg-how__body" data-testid="guard-from-pipeline">
          <h3 className="tg-how__title">{t("guard.fromPipeline.title")}</h3>
          <ol className="tg-how__steps">
            <li>{t("guard.fromPipeline.addNode")}</li>
            <li>{t(guarded ? "guard.fromPipeline.paste" : "guard.fromPipeline.pasteExample")}</li>
            <li>{t(guarded ? "guard.fromPipeline.askRemoval" : "guard.fromPipeline.thenFires")}</li>
          </ol>
          <pre className="tg-pre tg-how__script" data-testid="guard-script">
            {script}
          </pre>
          <div className="tg-how__foot">
            <Button tone="primary" size="sm" icon={Copy} onClick={() => void copy(close)} data-testid="guard-copy-script">
              {t("guard.fromPipeline.copy")}
            </Button>
          </div>
        </div>
      )}
    </Popover>
  );
}
