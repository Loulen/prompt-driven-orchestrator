/** The Sources d'extensions (`/extension-sources`): list, add, remove, replace the token, read again. */

import type { AddSourceRequest } from "../../shared/generated/AddSourceRequest";
import type { ReplaceTokenRequest } from "../../shared/generated/ReplaceTokenRequest";
import type { SourceView } from "../../shared/generated/SourceView";
import { request } from "../../shared/http/client";

export function fetchSources(): Promise<SourceView[]> {
  return request<SourceView[]>("GET", "/extension-sources");
}

export function addSource(repo: string, token?: string): Promise<SourceView> {
  const body: AddSourceRequest = token ? { repo, token } : { repo };
  return request<SourceView>("POST", "/extension-sources", { body, label: "Adding Source" });
}

export function removeSource(repo: string): Promise<void> {
  return request<void>("DELETE", `/extension-sources/${repo}`, { label: "Removing Source", responseMode: "void" });
}

export function replaceSourceToken(repo: string, token: string): Promise<SourceView> {
  const body: ReplaceTokenRequest = { token };
  return request<SourceView>("PUT", `/extension-sources/${repo}/token`, { body, label: "Replacing token" });
}

export function refreshSource(repo: string): Promise<SourceView> {
  return request<SourceView>("POST", `/extension-sources/${repo}/refresh`, { label: "Reading Source" });
}

export function refreshSources(): Promise<SourceView[]> {
  return request<SourceView[]>("POST", "/extension-sources/refresh", { label: "Reading Sources" });
}
