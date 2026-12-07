import type { ExtensionListing } from "../shared/generated/ExtensionListing";
import type { SourceView } from "../shared/generated/SourceView";
import type { VersionView } from "../shared/generated/VersionView";

export function version(over: Partial<VersionView> & { version: string }): VersionView {
  return {
    published_at: "2026-12-03T10:00:00Z",
    contract: "0.52.0",
    compatible: true,
    capabilities: ["add screens", "serve routes"],
    hooks: ["on_event"],
    adds: { screens: [], settings_pages: [], commands: [], web_addresses: [], skills: [] },
    ...over,
  };
}

export function listing(over: Partial<ExtensionListing> & { id: string }): ExtensionListing {
  return {
    name: over.id.slice(0, 1).toUpperCase() + over.id.slice(1),
    description: `The ${over.id} extension.`,
    source: "acme/tools",
    versions: [version({ version: "0.2.0" }), version({ version: "0.1.0" })],
    siblings: [],
    ...over,
  };
}

export function source(over: Partial<SourceView> & { repo: string }): SourceView {
  return { access: "public", extension_count: 1, last_read_at: "2026-12-05T10:00:00Z", default: false, ...over };
}
