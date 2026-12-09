/**
 * The lazy import of mermaid (code-split out of the initial bundle), on its
 * own so a test can stand in for it: under vitest, two diagrams importing
 * `mermaid` at once may get the real module past a `vi.mock("mermaid")`.
 */
export async function loadMermaid() {
  return (await import("mermaid")).default;
}
