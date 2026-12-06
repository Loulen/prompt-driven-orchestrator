/**
 * How the Marketplace renders an extension's README the way GitHub does: its
 * HTML kept (a README often centres a title, a row of badges, `<picture>`
 * media, a table of features), sanitized with GitHub's allow-list, and its
 * relative links and images resolved in the repository at the Release's tag.
 * Without this, react-markdown drops the HTML and a relative link points into
 * PDO itself.
 */
import type { Element, Root } from "hast";
import type { Options as MarkdownOptions } from "react-markdown";
import rehypeRaw from "rehype-raw";
import rehypeSanitize, { defaultSchema, type Options as SanitizeSchema } from "rehype-sanitize";

/** GitHub's allow-list, plus the `<picture>` and `<source>` READMEs use for animated media. */
const SCHEMA: SanitizeSchema = {
  ...defaultSchema,
  tagNames: [...(defaultSchema.tagNames ?? []), "picture", "source"],
  attributes: {
    ...defaultSchema.attributes,
    "*": [...(defaultSchema.attributes?.["*"] ?? []), "align"],
    img: [...(defaultSchema.attributes?.img ?? []), "width", "height", "align"],
    source: ["srcSet", "media", "type"],
  },
};

/** Where a README's relative URLs lead: links to the file on GitHub, media to its raw bytes. */
export type ReadmeBase = { source: string; tag: string; folder: string };

const ABSOLUTE = /^(?:[a-z][a-z\d+.-]*:|\/\/)/i;

/** `href` (a link) or `src` (an image) relative to the README, made absolute; anything else untouched. */
export function resolveReadmeUrl(url: string, base: ReadmeBase, kind: "link" | "media"): string {
  if (!url || ABSOLUTE.test(url) || url.startsWith("#")) return url;
  const root =
    kind === "link"
      ? `https://github.com/${base.source}/blob/${base.tag}/`
      : `https://raw.githubusercontent.com/${base.source}/${base.tag}/`;
  const folder = base.folder ? `${base.folder.replace(/\/+$/, "")}/` : "";
  // From the repository's root, so `../` never climbs above it.
  const resolved = new URL(url.startsWith("/") ? url.slice(1) : folder + url, "https://readme.invalid/");
  return root + resolved.pathname.slice(1) + resolved.search + resolved.hash;
}

function resolveSrcSet(srcSet: unknown, base: ReadmeBase): unknown {
  const entries = Array.isArray(srcSet) ? srcSet.map(String) : typeof srcSet === "string" ? srcSet.split(",") : null;
  if (!entries) return srcSet;
  return entries.map((entry) => {
    const [url, ...descriptor] = entry.trim().split(/\s+/);
    return [resolveReadmeUrl(url, base, "media"), ...descriptor].join(" ");
  });
}

function visit(node: Root | Element, base: ReadmeBase) {
  for (const child of node.children) {
    if (child.type !== "element") continue;
    const p = child.properties;
    if (child.tagName === "a" && typeof p.href === "string") p.href = resolveReadmeUrl(p.href, base, "link");
    if ((child.tagName === "img" || child.tagName === "source") && typeof p.src === "string") {
      p.src = resolveReadmeUrl(p.src, base, "media");
    }
    if (p.srcSet !== undefined) p.srcSet = resolveSrcSet(p.srcSet, base) as typeof p.srcSet;
    visit(child, base);
  }
}

function rehypeResolveReadmeUrls(base: ReadmeBase) {
  return (tree: Root) => visit(tree, base);
}

/** The rehype plugins of a README read at `base`. */
export function readmeRehypePlugins(base: ReadmeBase): NonNullable<MarkdownOptions["rehypePlugins"]> {
  return [rehypeRaw, [rehypeSanitize, SCHEMA], [rehypeResolveReadmeUrls, base]];
}
