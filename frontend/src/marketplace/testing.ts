import { brandName } from "../shared/ui/brand/brand";
import type { ExtensionListing } from "../shared/generated/ExtensionListing";
import type { SourceView } from "../shared/generated/SourceView";
import type { PowerLine } from "../shared/generated/PowerLine";
import type { Powers } from "../shared/generated/Powers";
import type { VersionView } from "../shared/generated/VersionView";

/** What the core writes for these lines, with its fixed warning. */
export function powers(lines: PowerLine[]): Powers {
  return {
    lines,
    warning: {
      title: `Runs with ${brandName()}'s rights, unconfined`,
      text: `It can read and change everything ${brandName()} can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.`,
    },
  };
}

export function version(over: Partial<VersionView> & { version: string }): VersionView {
  return {
    published_at: "2026-12-03T10:00:00Z",
    contract: "0.52.0",
    compatible: true,
    powers: powers([
      { group: "does", label: "Is told of everything that happens: Runs, Nodes, edits", origin: "on_event" },
      { group: "adds", label: "Adds a screen to the top bar", origin: "screen" },
    ]),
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
