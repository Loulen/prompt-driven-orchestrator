/**
 * The extensions of the instance, compiled or installed, and the gestures on
 * them (`/installed-extensions`): list, install from a file on the daemon's
 * machine, restart, remove.
 */

import type { ExtensionView } from "../../shared/generated/ExtensionView";
import { request } from "../../shared/http/client";

export function fetchInstalledExtensions(): Promise<ExtensionView[]> {
  return request<ExtensionView[]>("GET", "/installed-extensions");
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

export function removeExtension(id: string): Promise<void> {
  return request<void>("DELETE", `/installed-extensions/${encodeURIComponent(id)}`, {
    label: "Removing extension",
    // `204`: an empty body is not JSON.
    responseMode: "void",
  });
}
