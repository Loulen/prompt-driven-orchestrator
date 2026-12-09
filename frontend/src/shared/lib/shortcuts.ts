/**
 * The Registre des raccourcis (CONTEXT.md › *Raccourcis clavier et surfaces
 * agrandies*): every keyboard shortcut of the interface, declared once, with
 * the one guard « the user is typing ». A handler asks `matches`, a button's
 * tooltip asks `shortcutKbd` (through the `kbd` prop of the kit), so the key
 * and its hint cannot drift apart. It is born with Agrandir alone; the older
 * shortcuts join it with their customisation (CORE-278).
 */

/** A chord: one key and its modifiers. Alt is never part of one (AltGr). */
export interface Chord {
  /** `KeyboardEvent.key`, compared without its case. */
  key: string;
  /** Ctrl, or ⌘ on a Mac: either one, the other way round too. */
  modOrMeta: boolean;
  shift: boolean;
  /** Whether it still fires while the user types (a field, a terminal). */
  whileTyping: boolean;
}

export const SHORTCUTS = {
  /** Agrandir (ADR draft-le-raccourci-agrandir-vise-le-premier-plan): enlarge
   *  or collapse the surface in the foreground, anywhere, xterm included. */
  agrandir: { key: "Enter", modOrMeta: true, shift: true, whileTyping: true },
} as const satisfies Record<string, Chord>;

export type ShortcutId = keyof typeof SHORTCUTS;

export type Platform = "mac" | "other";

type ChordEvent = Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey" | "isComposing" | "target">;

/** Does this keystroke press the shortcut `id`? */
export function matches(id: ShortcutId, event: ChordEvent): boolean {
  const chord: Chord = SHORTCUTS[id];
  if (event.isComposing || event.altKey) return false;
  if ((event.key ?? "").toLowerCase() !== chord.key.toLowerCase()) return false;
  if ((event.ctrlKey || event.metaKey) !== chord.modOrMeta) return false;
  if (event.shiftKey !== chord.shift) return false;
  return chord.whileTyping || !isTyping(event.target);
}

/** How the keys are drawn: symbols on a Mac, spelled out elsewhere. */
const KEY_NAMES: Record<string, { mac: string; other: string }> = {
  enter: { mac: "↩", other: "Enter" },
};

/** The shortcut's hint, as a tooltip ends with it: « ⌘⇧↩ », « Ctrl+Shift+Enter ». */
export function label(id: ShortcutId, platform: Platform): string {
  const chord: Chord = SHORTCUTS[id];
  const name = KEY_NAMES[chord.key.toLowerCase()];
  const keyName = name ? name[platform] : chord.key.length === 1 ? chord.key.toUpperCase() : chord.key;
  if (platform === "mac") return `${chord.modOrMeta ? "⌘" : ""}${chord.shift ? "⇧" : ""}${keyName}`;
  return [chord.modOrMeta && "Ctrl", chord.shift && "Shift", keyName].filter(Boolean).join("+");
}

export function platformOf(nav: Pick<Navigator, "platform" | "userAgent">): Platform {
  return /Mac|iPhone|iPad|iPod/.test(nav.platform ?? "") || /Mac OS X/.test(nav.userAgent ?? "") ? "mac" : "other";
}

/** The shortcut's hint on this machine, for a button's `kbd`. */
export function shortcutKbd(id: ShortcutId): string {
  return label(id, typeof navigator === "undefined" ? "other" : platformOf(navigator));
}

/** Input types that are buttons or pickers: nothing is typed into them. */
const NON_TEXT_INPUTS = new Set(["button", "submit", "reset", "checkbox", "radio", "file", "range", "color", "image"]);

/**
 * The one guard « the user is typing »: a text field, a text area, a select,
 * an editable zone, or the xterm terminal (its helper textarea and its screen).
 */
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  if (target.closest(".xterm")) return true;
  if (target instanceof HTMLInputElement) return !NON_TEXT_INPUTS.has(target.type);
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  // `isContentEditable` resolves inheritance; jsdom lacks it, hence the attribute.
  if (target instanceof HTMLElement && target.isContentEditable) return true;
  const editable = target.closest("[contenteditable]");
  return editable !== null && editable.getAttribute("contenteditable") !== "false";
}
