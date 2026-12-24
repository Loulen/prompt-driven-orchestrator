/**
 * What a screen shows, one line per block: `[button]`, `{field: value}`, `<icon>`. A state is a
 * mark in front: `off` (disabled), `on` (chosen, pressed, checked), `bad` (invalid). With
 * `titles`, what the hover says follows as `‹…›`; without `sr`, the text only a screen
 * reader gets is left out; with `inert`, the parts one sees and cannot use (a preview) are
 * read too; with `roles`, so is what only a screen reader says of the visible blocks: the name
 * of a button that shows another text (`=name`), the name of a group (`(name)`), `alert!` and
 * `status!`, `open` on what is unfolded. A scenario compares the whole screen at once, so it also sees what should not
 * be there.
 */
const BLOCKS = "ADDRESS ARTICLE DETAILS DIV FOOTER H1 H2 H3 HEADER LABEL LI P SECTION SUMMARY TR UL".split(" ");

export function seen(root: Element, { titles = false, sr = true, inert = false, roles = false } = {}): string[] {
  const marks = (el: Element) => {
    const is = (name: string) => el.getAttribute(name) === "true";
    const off = is("aria-disabled") || (el as HTMLButtonElement).disabled;
    const on = is("aria-pressed") || is("aria-selected") || is("aria-current") || is("aria-checked") || (el as HTMLInputElement).checked;
    return `${off ? "off " : ""}${on ? "on " : ""}${is("aria-invalid") ? "bad " : ""}${roles && is("aria-expanded") ? "open " : ""}`;
  };
  const spoken = (el: Element) => {
    const role = el.getAttribute("role");
    if (!roles || !role) return "";
    const name = el.getAttribute("aria-label");
    return `${role === "alert" || role === "status" ? `${role}! ` : ""}${name ? `(${name}) ` : ""}`;
  };
  /** Two elements side by side read as two words. */
  const children = (el: Element) =>
    [...el.childNodes].map((n) => (n instanceof Element && n.previousSibling instanceof Element ? " " : "") + read(n)).join("");
  const read = (node: Node): string => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? "";
    if (!(node instanceof Element) || (node as HTMLElement).hidden || (!inert && node.hasAttribute("inert")) || (!sr && node.classList.contains("d-sr"))) return "";
    const label = node.getAttribute("aria-label");
    const hover = titles && node.getAttribute("title") ? `‹${node.getAttribute("title")!.replace(/\n/g, "⏎")}›` : "";
    const inside = () => children(node).replace(/\s*\n\s*/g, " ").trim();
    if (node.tagName === "svg") {
      const icon = [...node.classList].find((c) => c.startsWith("lucide-"))?.slice(7) ?? "icon";
      return `<${icon}${label ? `: ${label}` : ""}>`;
    }
    if (node instanceof HTMLInputElement || node instanceof HTMLTextAreaElement) {
      const name = label ?? node.placeholder;
      const value = node.type === "checkbox" ? "" : `: ${node.value.replace(/\n/g, "⏎") || `(${node.placeholder})`}`;
      return `{${marks(node)}${name}${value}}${hover}`;
    }
    if (node instanceof HTMLSelectElement) return `{${marks(node)}${label ?? node.id}: ${[...node.options].map((o) => (o.selected ? `(${o.text})` : `${o.disabled ? "off " : ""}${o.text}`)).join(" | ")}}${hover}`;
    if (node.getAttribute("role") === "separator") return "\n---\n";
    const row = ["option", "menuitem"].includes(node.getAttribute("role") ?? "");
    if (node.tagName === "BUTTON" || row) {
      const text = inside();
      const shown = text.replace(/<[^>]*>/g, "").trim();
      const name = label && !shown ? ` ${label}` : roles && label && label !== shown ? ` =${label}` : "";
      return `[${marks(node)}${text}${name}]${hover}${row ? "\n" : ""}`;
    }
    const content = spoken(node) + children(node);
    return BLOCKS.includes(node.tagName) ? `\n${content}${hover}\n` : content + hover;
  };
  return read(root).split("\n").map((l) => l.replace(/\s+/g, " ").trim()).filter(Boolean);
}
