import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { InterfaceTemplate } from "../../../shared/generated/InterfaceTemplate";
import {
  MAX_TEMPLATE_BYTES,
  downloadInterfaceTemplate,
  templateRefusalOf,
  uploadInterfaceTemplate,
} from "../../api/templates";

/** `49 KB`: a template's size as its chip shows it. */
export function templateSize(bytes: number): string {
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/**
 * The Modèle d'interface of an interactive node and its Consigne du modèle
 * (« Template usage prompt »): the upload, its refusal, the field. `onChange`
 * writes the node's `interface_template` (`undefined`: removed).
 */
export function useInterfaceTemplate({
  pipelineId,
  template,
  onChange,
}: {
  pipelineId: string;
  template: InterfaceTemplate | null | undefined;
  onChange: (next: InterfaceTemplate | undefined) => void;
}) {
  const { t } = useTranslation("pipeline");
  const [pending, setPending] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);

  async function take(file: File) {
    setRefusal(null);
    if (file.size > MAX_TEMPLATE_BYTES) {
      const size = Math.ceil(file.size / 1024);
      setRefusal(t("nodeInspector.template.tooLarge", { file: file.name, size }));
      return;
    }
    setPending(true);
    try {
      const uploaded = await uploadInterfaceTemplate(pipelineId, file);
      // A replacement keeps the Consigne du modèle the author wrote.
      onChange(template?.prompt ? { ...uploaded, prompt: template.prompt } : uploaded);
    } catch (error) {
      const reason = templateRefusalOf(error);
      if (reason !== null) setRefusal(reason);
    } finally {
      setPending(false);
    }
  }

  return {
    template: template ?? null,
    pending,
    refusal,
    dismiss: () => setRefusal(null),
    /** Take a picked file: checked for size, uploaded, written into the node. */
    take,
    download: () => (template ? downloadInterfaceTemplate(pipelineId, template) : Promise.resolve()),
    remove: () => onChange(undefined),
    setPrompt: (prompt: string | undefined) => {
      if (!template) return;
      const file = { file: template.file, sha256: template.sha256, size: template.size };
      onChange(prompt ? { ...file, prompt } : file);
    },
  };
}

export type InterfaceTemplateState = ReturnType<typeof useInterfaceTemplate>;
