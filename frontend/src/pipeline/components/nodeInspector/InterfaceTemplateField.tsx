import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { MoreHorizontal, PanelsTopLeft, TriangleAlert, Upload } from "lucide-react";
import { Button, Menu } from "../../../shared/ui/kit";
import ExpectedContentField from "../ExpectedContentField";
import { FrozenMark } from "../InspectorPrimitives";
import { templateSize, type InterfaceTemplateState } from "./interfaceTemplate";

/**
 * On the « Interactive » row: the « Template » button, or the template's chip
 * and its menu (Replace, Download, Remove). Frozen (a Run): the chip and a lock.
 */
export function TemplateControl({
  state,
  readOnly,
  frozen,
}: {
  state: InterfaceTemplateState;
  readOnly?: boolean;
  frozen?: boolean;
}) {
  const { t } = useTranslation("pipeline");
  const { template } = state;
  const input = useRef<HTMLInputElement>(null);
  const pick = () => input.current?.click();
  const fileInput = (
    <input
      ref={input}
      type="file"
      accept=".html,.htm,text/html"
      hidden
      data-testid="node-template-file"
      onChange={(event) => {
        const file = event.target.files?.[0];
        event.target.value = "";
        if (file) void state.take(file);
      }}
    />
  );
  if (!template) {
    return (
      <span className="ei-tpl">
        {fileInput}
        <Button
          size="sm"
          icon={Upload}
          title={t("nodeInspector.template.buttonHelp")}
          disabled={readOnly || frozen}
          pending={state.pending ? t("nodeInspector.template.uploading") : false}
          onClick={pick}
          data-testid="node-template-button"
        >
          {t("nodeInspector.template.button")}
        </Button>
      </span>
    );
  }
  const size = templateSize(template.size);
  return (
    <span className="ei-tpl">
      {fileInput}
      <span
        className="d-chip ei-tpl__chip"
        title={t("nodeInspector.template.chipTitle", { file: template.file, size })}
        data-testid="node-template-chip"
      >
        <PanelsTopLeft size={11} strokeWidth={1.75} aria-hidden />
        <span className="d-chip__t">{template.file}</span>
        <span className="d-meta">{size}</span>
      </span>
      {frozen ? (
        <FrozenMark title={t("nodeInspector.template.frozen")} testid="node-template-frozen" />
      ) : (
        !readOnly && (
          <Menu
            label={t("nodeInspector.template.menu")}
            align="end"
            trigger={({ open, toggle }) => (
              <button
                type="button"
                className="d-icon"
                aria-label={t("nodeInspector.template.menu")}
                title={t("nodeInspector.template.menu")}
                aria-expanded={open}
                onClick={toggle}
                data-testid="node-template-menu"
              >
                <MoreHorizontal size={14} strokeWidth={1.5} aria-hidden />
              </button>
            )}
            entries={[
              { label: t("nodeInspector.template.replace"), onSelect: pick },
              { label: t("nodeInspector.template.download"), onSelect: () => void state.download() },
              { kind: "separator" as const },
              { label: t("nodeInspector.template.remove"), danger: true, onSelect: state.remove },
            ]}
          />
        )
      )}
    </span>
  );
}

/** Under the « Interactive » row: the refusal of an upload, then the
 *  « Template usage prompt » once the node carries a template. */
export function TemplateRows({
  state,
  readOnly,
}: {
  state: InterfaceTemplateState;
  readOnly?: boolean;
}) {
  const { t } = useTranslation("pipeline");
  return (
    <>
      {state.refusal && (
        <div className="ei-note ei-tpl__refusal" role="alert" data-testid="node-template-refusal">
          <TriangleAlert size={11} strokeWidth={1.75} aria-hidden />
          <span>
            {t("nodeInspector.template.refused", { reason: state.refusal })}{" "}
            <button type="button" onClick={state.dismiss}>
              {t("nodeInspector.template.dismiss")}
            </button>
          </span>
        </div>
      )}
      {state.template && (
        <div className="ei-tpl__usage">
          <ExpectedContentField
            value={state.template.prompt}
            onChange={state.setPrompt}
            label={t("nodeInspector.template.usagePrompt.label")}
            help={t("nodeInspector.template.usagePrompt.help")}
            icon={PanelsTopLeft}
            readOnly={readOnly}
            testid="node-template-usage-prompt"
          />
        </div>
      )}
    </>
  );
}
