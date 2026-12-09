/**
 * How the Marketplace renders an extension's README the way GitHub does: its
 * HTML kept (a README often centres a title, a row of badges, `<picture>`
 * media, a table of features), sanitized with GitHub's allow-list, and its
 * relative links and images resolved against the README's address.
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

/** Where a README's relative URLs lead: they resolve against the address it was read at. */
export type ReadmeBase = { base: string };

const ABSOLUTE = /^(?:[a-z][a-z\d+.-]*:|\/\/)/i;
const RAW_GITHUB = /^https:\/\/raw\.githubusercontent\.com\/([^/]+)\/([^/]+)\/(.+)$/;

/**
 * `href` (a link) or `src` (an image) relative to the README, made absolute
 * against its address; anything else untouched. A link into a README read from
 * GitHub's raw host leads to the file's page on GitHub, not to its bytes.
 */
export function resolveReadmeUrl(url: string, { base }: ReadmeBase, kind: "link" | "media"): string {
  if (!url || ABSOLUTE.test(url) || url.startsWith("#")) return url;
  let resolved: URL;
  try {
    resolved = new URL(url, base);
  } catch {
    return url;
  }
  const raw = kind === "link" ? RAW_GITHUB.exec(resolved.href.replace(/[?#].*$/, "")) : null;
  if (raw) return `https://github.com/${raw[1]}/${raw[2]}/blob/${raw[3]}${resolved.search}${resolved.hash}`;
  return resolved.href;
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
