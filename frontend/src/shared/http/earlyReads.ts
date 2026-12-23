/**
 * The reads `index.html` starts before the code of the page is there (who the
 * UI is, the list of Runs): the first screen waits for both, and on a distant
 * instance each used to wait for the code, then for the other.
 */
interface EarlyReads {
  at: number;
  byPath: Record<string, Promise<Response> | undefined>;
}

declare global {
  interface Window {
    __earlyReads?: EarlyReads;
  }
}

/** Past this age an answer is asked again: the page took long to start. */
const FRESH_MS = 10_000;

/** The answer already asked for `path`, once; `null`: ask for it. */
export function takeEarlyRead(path: string): Promise<Response> | null {
  const early = window.__earlyReads;
  const read = early?.byPath[path];
  if (!early || !read) return null;
  delete early.byPath[path];
  return Date.now() - early.at < FRESH_MS ? read : null;
}
