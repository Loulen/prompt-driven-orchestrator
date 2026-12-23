/**
 * What a screen shows, one line per block: `[button]`, `{field: value}`, `<icon>`. A state is a
 * mark in front: `off` (disabled), `on` (chosen, pressed, checked), `bad` (invalid). With
 * `titles`, what the hover says follows as `‹…›`. A scenario compares the whole screen at
 * once, so it also sees what should not be there.
 */
const BLOCKS = "ADDRESS ARTICLE DETAILS DIV FOOTER H1 H2 H3 HEADER LABEL LI P SECTION SUMMARY UL".split(" ");

export function seen(root: Element, { titles = false } = {}): string[] {
  const marks = (el: Element) => {
    const is = (name: string) => el.getAttribute(name) === "true";
    const off = is("aria-disabled") || (el as HTMLButtonElement).disabled;
    const on = is("aria-pressed") || is("aria-selected") || is("aria-current") || (el as HTMLInputElement).checked;
    return `${off ? "off " : ""}${on ? "on " : ""}${is("aria-invalid") ? "bad " : ""}`;
  };
  /** Two elements side by side read as two words. */
  const children = (el: Element) =>
    [...el.childNodes].map((n) => (n instanceof Element && n.previousSibling instanceof Element ? " " : "") + read(n)).join("");
  const read = (node: Node): string => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? "";
    if (!(node instanceof Element)) return "";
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
    if (node.getAttribute("role") === "separator") return "\n---\n";
    const row = ["option", "menuitem"].includes(node.getAttribute("role") ?? "");
    if (node.tagName === "BUTTON" || row) {
      const text = inside();
      const name = label && !text.replace(/<[^>]*>/g, "") ? ` ${label}` : "";
      return `[${marks(node)}${text}${name}]${hover}${row ? "\n" : ""}`;
    }
    const content = children(node);
    return BLOCKS.includes(node.tagName) ? `\n${content}${hover}\n` : content + hover;
  };
  return read(root).split("\n").map((l) => l.replace(/\s+/g, " ").trim()).filter(Boolean);
}
