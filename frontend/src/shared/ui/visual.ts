/** A Visuel (CONTEXT.md): an image by its URL, or a mermaid diagram by its source. */
export type Visual = { kind: "image"; src: string; alt?: string } | { kind: "mermaid"; source: string };

/** The series of images `srcs`, as visuals. */
export const imageVisuals = (srcs: string[]): Visual[] => srcs.map((src) => ({ kind: "image", src }));
