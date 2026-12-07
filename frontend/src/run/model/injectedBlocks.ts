/**
 * Injected components (CONTEXT.md « Composant injecté », CORE-466): an agent
 * writes a fenced block tagged `openui` in its message; this file only splits
 * the message into its text and its blocks. Whether a block is renderable is
 * the catalogue's word (`components/chat/injected/catalog.tsx`).
 */

export type MessageSegment =
  | { kind: "text"; text: string }
  | { kind: "block"; source: string };

const BLOCK = /^```openui[ \t]*\r?\n([\s\S]*?)\r?\n?```[ \t]*$/gm;

/**
 * The message cut into text and `openui` blocks, in order. A fence never
 * closed (a message still streaming) stays text; so does any other fence.
 */
export function splitInjectedBlocks(text: string): MessageSegment[] {
  const out: MessageSegment[] = [];
  let at = 0;
  for (const m of text.matchAll(BLOCK)) {
    const start = m.index ?? 0;
    if (start > at) out.push({ kind: "text", text: text.slice(at, start) });
    out.push({ kind: "block", source: m[1] });
    at = start + m[0].length;
  }
  if (at < text.length) out.push({ kind: "text", text: text.slice(at) });
  return out.filter((s) => s.kind === "block" || s.text.trim() !== "");
}

/** The block as the agent wrote it, for the text a refused block degrades to. */
export function blockAsText(source: string): string {
  return "```openui\n" + source + "\n```";
}

/** Whether `text` holds at least one `openui` block (an artifact worth the catalogue). */
export function hasInjectedBlock(text: string): boolean {
  return splitInjectedBlocks(text).some((s) => s.kind === "block");
}

/** A part of an agent message in the thread: its text in a bubble, or a component in its own frame. */
export type ThreadPart =
  | { kind: "text"; segments: MessageSegment[] }
  | { kind: "component"; source: string };

/**
 * The message as the thread lays it out (CORE-482): each renderable block
 * leaves the bubble for a frame of its own, at its place; the text around it,
 * and any block PDO cannot render (shown as text), stay together in bubbles,
 * in the order the agent wrote them.
 */
export function threadParts(segments: readonly MessageSegment[], renderable: (source: string) => boolean): ThreadPart[] {
  const parts: ThreadPart[] = [];
  for (const s of segments) {
    if (s.kind === "block" && renderable(s.source)) {
      parts.push({ kind: "component", source: s.source });
      continue;
    }
    const last = parts[parts.length - 1];
    if (last?.kind === "text") last.segments.push(s);
    else parts.push({ kind: "text", segments: [s] });
  }
  return parts;
}
