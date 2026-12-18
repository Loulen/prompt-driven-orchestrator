export function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return iso;
  }
}

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const IMAGE_EXTENSIONS = new Set(["png", "jpg", "jpeg", "webp", "gif"]);

export function isImageFile(path: string): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return IMAGE_EXTENSIONS.has(ext);
}

/**
 * CORE-504: the note a provided Runner ships in place of a file too large to
 * cross its link (`walkthrough.gif.not-shipped.md`), the file staying there.
 * The suffix is `NOT_SHIPPED_SUFFIX` of `pdo-runner`'s `domain/seed_batches.rs`.
 */
export function isNotShippedNote(path: string): boolean {
  return path.endsWith(".not-shipped.md");
}

/** #779: the uppercase extension badge of an input-file chip (`MD`, `JSON`, `PARQ`). */
export function fileBadge(name: string): string {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1) return "FILE";
  return name.slice(dot + 1).toUpperCase().slice(0, 4);
}

const TEXT_EXTENSIONS = new Set([
  "md", "markdown", "txt", "csv", "tsv", "json", "yaml", "yml", "toml", "xml", "log",
]);

/** How a `files` port previews one of its files, by extension. */
export function filesPreviewKind(path: string | undefined): "image" | "text" | "none" {
  const ext = path?.split(".").pop()?.toLowerCase() ?? "";
  if (IMAGE_EXTENSIONS.has(ext)) return "image";
  if (TEXT_EXTENSIONS.has(ext)) return "text";
  return "none";
}

/** A time of day to the minute (`11:58`), in the reader's locale; `null` for no or a bad time. */
export function formatClock(iso: string | null | undefined): string | null {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

/**
 * When a port was last written: the newest `modified_at` of its existing
 * files (a multi-file port says when its last file was written); `undefined`
 * when none carries a readable date.
 */
export function newestWritten(
  files: readonly { exists: boolean; modified_at?: string }[],
): string | undefined {
  let newest: string | undefined;
  let newestMs = -Infinity;
  for (const f of files) {
    if (!f.exists || !f.modified_at) continue;
    const ms = Date.parse(f.modified_at);
    if (Number.isNaN(ms) || ms <= newestMs) continue;
    newest = f.modified_at;
    newestMs = ms;
  }
  return newest;
}
