/**
 * The extensions of the instance, compiled or installed, and the gestures on
 * them (`/installed-extensions`): list, install from a file on the daemon's
 * machine, restart, remove, purge the data a removed one left.
 */

import type { ContractView } from "../../shared/generated/ContractView";
import type { ExtensionView } from "../../shared/generated/ExtensionView";
import type { KeptData } from "../../shared/generated/KeptData";
import { request } from "../../shared/http/client";

export function fetchInstalledExtensions(): Promise<ExtensionView[]> {
  return request<ExtensionView[]>("GET", "/installed-extensions");
}

/** The Version de contrat of the instance: « Extension API 1.0 ». */
export function fetchExtensionContract(): Promise<ContractView> {
  return request<ContractView>("GET", "/installed-extensions/contract");
}

export function installExtensionFromFile(path: string): Promise<ExtensionView> {
  return request<ExtensionView>("POST", "/installed-extensions", {
    body: { path },
    label: "Installing extension",
  });
}

export function restartExtension(id: string): Promise<ExtensionView> {
  return request<ExtensionView>("POST", `/installed-extensions/${encodeURIComponent(id)}/restart`, {
    label: "Restarting extension",
  });
}

/** Remove an installed extension; `confirmed` once the Administrator saw what removing one that answers authorization or identity changes. */
export function removeExtension(id: string, confirmed = false): Promise<void> {
  return request<void>("DELETE", `/installed-extensions/${encodeURIComponent(id)}`, {
    query: confirmed ? { confirmed: "true" } : undefined,
    label: "Removing extension",
    // `204`: an empty body is not JSON.
    responseMode: "void",
  });
}

/** Delete the data folder of a removed extension; the daemon refuses while it is installed. */
export function purgeExtensionData(id: string): Promise<KeptData> {
  return request<KeptData>("DELETE", `/installed-extensions/${encodeURIComponent(id)}/data`, {
    label: "Purging extension data",
  });
}
