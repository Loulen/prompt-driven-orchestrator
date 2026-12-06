/**
 * What the Sources publish (`/marketplace`) and the install of one version:
 * the same data `pdo ext available` prints.
 */

import type { ExtensionListing } from "../../shared/generated/ExtensionListing";
import type { ExtensionView } from "../../shared/generated/ExtensionView";
import type { InstallRequest } from "../../shared/generated/InstallRequest";
import type { MarketplaceView } from "../../shared/generated/MarketplaceView";
import type { ReadmeView } from "../../shared/generated/ReadmeView";
import type { SwitchRequest } from "../../shared/generated/SwitchRequest";
import { request } from "../../shared/http/client";

export function fetchMarketplace(): Promise<ExtensionListing[]> {
  return request<MarketplaceView>("GET", "/marketplace").then((view) => view.extensions ?? []);
}

/** The README of a listed extension; rejects (404) when it has none. */
export function fetchReadme(source: string, id: string): Promise<ReadmeView> {
  return request<ReadmeView>("GET", "/marketplace/readme", { query: { source, id } });
}

/** Install `version` of `id` from `source`; the Administrator saw its Capabilities and confirmed. */
export function installFromSource(source: string, id: string, version: string): Promise<ExtensionView> {
  const body: InstallRequest = { source, id, version, confirmed: true };
  return request<ExtensionView>("POST", "/marketplace/install", { body, label: "Installing extension" });
}

/**
 * Run `version` of the installed extension `id` (an update, or an older one to
 * roll back): the daemon swaps the process on the same data. `confirmed`: the
 * Administrator saw what the change asks to confirm. Rejects with the reason
 * when the version is refused; the previous one then keeps running.
 */
export function switchVersion(source: string, id: string, version: string, confirmed: boolean): Promise<ExtensionView> {
  const body: SwitchRequest = { source, id, version, confirmed };
  return request<ExtensionView>("POST", "/marketplace/update", { body, label: "Updating extension" });
}
