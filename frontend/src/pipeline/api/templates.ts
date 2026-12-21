/**
 * The Modèle d'interface of a node over HTTP: kept by the daemon beside the
 * pipeline's prompts, named by its content. The upload answers the
 * `interface_template` field the node then carries; the editor writes it into
 * the draft.
 */

import type { InterfaceTemplate } from "../../shared/generated/InterfaceTemplate";
import { ApiError, request } from "../../shared/http/client";
import { saveBlob } from "../../shared/lib/download";

/** The largest template the daemon takes (1 MiB). */
export const MAX_TEMPLATE_BYTES = 1024 * 1024;

/** Why an upload was not taken: the daemon's sentence, or `null` when it was. */
export function templateRefusalOf(error: unknown): string | null {
  if (!(error instanceof ApiError) || error.status !== 422) return null;
  const body = error.body as { message?: unknown } | null;
  return typeof body?.message === "string" ? body.message : error.message;
}

export function uploadInterfaceTemplate(pipelineId: string, file: File): Promise<InterfaceTemplate> {
  return request("POST", `/pipelines/${encodeURIComponent(pipelineId)}/templates`, {
    query: { file: file.name },
    body: file,
    label: "Uploading template",
    quietOn: [422],
  });
}

/** The template as it was uploaded, handed to the browser under its file name. */
export async function downloadInterfaceTemplate(pipelineId: string, template: InterfaceTemplate): Promise<void> {
  const resp = await request<Response>(
    "GET",
    `/pipelines/${encodeURIComponent(pipelineId)}/templates/${encodeURIComponent(template.sha256)}`,
    { responseMode: "raw", label: "Downloading template" },
  );
  if (!resp.ok) throw new ApiError(`Download failed: ${resp.status}`, { status: resp.status });
  saveBlob(await resp.blob(), template.file);
}
