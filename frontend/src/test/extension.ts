import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { UiContribution } from "../shared/generated/UiContribution";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader, type BundleModule } from "../shared/extensions/store";
import type { FakeDaemon } from "./daemon";

/** One contribution: its label, its component and its command are its id, unless told. */
export const at = (location: string, type: string, id: string, more: object = {}) =>
  ({ location, id, label: id, type, [{ action: "command", search: "search" }[type] ?? "component"]: id, ...more }) as unknown as UiContribution;

/** An extension as `GET /ext` lists it. Each action has its command, whose title is the action's; `operation` on an action is its command's. */
export function anExtension(id: string, contributions: UiContribution[] = [], over: object = {}): ExtensionEntry {
  const commands = contributions.flatMap((c) =>
    c.type === "action" ? [{ id: c.command, title: c.label, export: c.command, operation: (c as { operation?: object }).operation }] : [],
  );
  return {
    id,
    name: id[0].toUpperCase() + id.slice(1),
    version: "1.0.0",
    ui: { bundle_url: `/ext/${id}/ui.js`, react_major: hostReactMajor(), ui_module_major: null, contributions, commands, locations: [], ...over },
  } as unknown as ExtensionEntry;
}

/** The daemon lists these extensions, and each bundle is what its extension exports. */
export function serveExtensions(daemon: FakeDaemon, extensions: ExtensionEntry[], bundles: Record<string, BundleModule>) {
  daemon.on("GET /ext", extensions);
  setBundleLoader(async (url) => bundles[url.split("/")[2]] ?? {});
}
