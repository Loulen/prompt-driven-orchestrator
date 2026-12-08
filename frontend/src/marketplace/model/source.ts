/**
 * What a Source d'extensions is, as the Administrator types it and as the
 * screens show it: a GitHub repository (`owner/name`) or the https address of
 * an index. The daemon decides; this mirrors its rules so the form can say
 * which form it recognised while typing.
 */

export type SourceForm = "empty" | "repository" | "address" | "http" | "unknown";

export const NOT_HTTPS = "Only https addresses: the index is read over https.";
export const NOT_A_SOURCE = "Give owner/name for a GitHub repository, or the https address of an index.";

const REPOSITORY = /^[A-Za-z0-9_-]+\/[A-Za-z0-9_.-]+$/;
const GITHUB_URL = /^(?:https:\/\/)?(?:www\.)?github\.com\/([A-Za-z0-9_-]+)\/([A-Za-z0-9_.-]+?)(?:\.git)?\/?$/i;

/** `localhost`, `127.0.0.0/8` or `[::1]`: the daemon's own rule for this machine. */
function isLoopback(host: string): boolean {
  return host === "localhost" || host === "[::1]" || /^127(?:\.\d{1,3}){3}$/.test(host);
}

/** `owner/name` of a GitHub repository `input` names (`https://github.com/owner/name` included), else null. */
export function repositoryOf(input: string): string | null {
  const text = input.trim();
  const url = GITHUB_URL.exec(text);
  if (url) return `${url[1]}/${url[2]}`;
  const bare = text.replace(/\/+$/, "").replace(/\.git$/, "");
  if (REPOSITORY.test(bare) && !bare.endsWith("/.") && !bare.endsWith("/..")) return bare;
  return null;
}

/** Which form `input` is, or why it is none. */
export function sourceForm(input: string): SourceForm {
  const text = input.trim();
  if (!text) return "empty";
  if (repositoryOf(text)) return "repository";
  // GitHub, but not a repository (an owner alone, a page of a repository).
  if (/^(?:https:\/\/)?(?:www\.)?github\.com\//i.test(text)) return "unknown";
  if (/\s/.test(text)) return "unknown";
  if (/^https?:\/\//i.test(text)) {
    try {
      const url = new URL(text);
      if (!url.host || url.username || url.password) return "unknown";
      // http only to this machine (a fake Source in a test or a demo): the traffic never leaves it.
      return url.protocol === "https:" || isLoopback(url.hostname) ? "address" : "http";
    } catch {
      return "unknown";
    }
  }
  return "unknown";
}

/** The sentence that refuses `input`, or null when it is a Source. */
export function sourceRefusal(input: string): string | null {
  const form = sourceForm(input);
  if (form === "http") return NOT_HTTPS;
  return form === "unknown" ? NOT_A_SOURCE : null;
}

/** The canonical string of a valid `input`: `owner/name`, or the address. */
export function canonicalSource(input: string): string {
  return repositoryOf(input) ?? input.trim();
}

/** Whether a stored Source is the address of an index (not a repository). */
export function isAddress(source: string): boolean {
  return /^https?:\/\//i.test(source);
}

/** A Source as the screens show it: an address loses its `https://`. */
export function sourceLabel(source: string): string {
  return source.replace(/^https?:\/\//i, "");
}

/** The host of an address Source (« Also from <host> »); the owner of a repository. */
export function sourceOrigin(source: string): string {
  if (isAddress(source)) {
    try {
      return new URL(source).host;
    } catch {
      return sourceLabel(source);
    }
  }
  return source.split("/")[1] ?? source;
}

/** A Source in the path of the API: ONE segment, so an address with slashes reaches the right route. */
export function sourcePath(source: string): string {
  return encodeURIComponent(source);
}
