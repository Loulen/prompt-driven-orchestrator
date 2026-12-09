/**
 * What a live artifact is to the Mode Chat (CORE-490, ADR draft « Les
 * composants injectés sont décrits en OpenUI Lang »): a component, which the
 * thread shows at its write, or anything else, which only the Files list. A
 * component is a markdown live artifact holding at least one `openui` block
 * the catalogue renders; its kind is the block's when the block is alone in
 * its file, none when text or other blocks surround it.
 */
import type { PortType } from "../../../../shared/generated/PortType";
import { stripFrontmatter } from "../../../model/frontmatter";
import { splitInjectedBlocks } from "../../../model/injectedBlocks";
import { blockHead, isRenderable, type BlockHead } from "./catalog";

export type LiveClass =
  | { component: false }
  | {
      component: true;
      /** The block alone in its file, else `null` (text or other blocks around it). */
      only: string | null;
      /** The kind and caption of that block, else `null`. */
      head: BlockHead | null;
    };

const NOT_A_COMPONENT: LiveClass = { component: false };

/**
 * The class of a live artifact of type `portType` whose file reads `text`;
 * `null` while a markdown file is not read yet (`text` null): it cannot be told yet.
 */
export function classifyLive(portType: PortType, text: string | null): LiveClass | null {
  if (portType !== "markdown") return NOT_A_COMPONENT;
  if (text === null) return null;
  const segments = splitInjectedBlocks(stripFrontmatter(text));
  if (!segments.some((s) => s.kind === "block" && isRenderable(s.source))) return NOT_A_COMPONENT;
  const only = segments.length === 1 && segments[0].kind === "block" ? segments[0].source : null;
  return { component: true, only, head: only ? blockHead(only) : null };
}

/** How the Files name a live artifact's type: `component · table`, `component`, or its port type. */
export function liveTypeLabel(portType: PortType, cls: LiveClass | null): string {
  if (!cls?.component) return portType;
  return cls.head ? `component · ${cls.head.kind.toLowerCase()}` : "component";
}
