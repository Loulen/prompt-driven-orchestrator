import { render, screen, act, fireEvent, within } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { useRef } from "react";

// #369 (residual flicker, after #532): a poll-driven parent re-render must NOT
// remount the mermaid diagram. NodeDetailPanel polls node I/O and re-renders the
// modal on every tick (passing a brand-new `onClose` each time). Before the fix,
// MarkdownArtifactModal rebuilt its `components` / `remarkPlugins` INLINE on every
// render, so react-markdown saw a fresh `components.pre` identity and remounted the
// routed <MermaidDiagram>. A freshly mounted diagram starts at `svg === null`,
// flashing its empty `aria-busy` frame before re-rendering the SVG — that blank
// frame IS the reported blink.
//
// This suite uses the REAL react-markdown (so the `components.pre` routing runs end
// to end) and the real <ZoomableMermaid>, but mocks its render hook to a mount counter. jsdom cannot execute
// mermaid's render path, so counting the mock's mounts is the deterministic,
// white-box measurement of the bug the reproduce doc (section B) prescribes.

let mountCount = 0;
vi.mock("../../shared/ui/useMermaidSvg", () => {
  // The render hook of the routed <ZoomableMermaid>: counts the mounts of the
  // component calling it and answers a rendered diagram at once.
  function useMermaidSvg(source: string) {
    const mounted = useRef(false);
    if (!mounted.current) {
      mounted.current = true;
      mountCount++;
    }
    return { status: "ok" as const, svg: `<svg viewBox="0 0 800 600"><title>${source}</title></svg>` };
  }
  return { useMermaidSvg };
});

const fetchArtifactMock = vi.fn();
const fetchNodeIOMock = vi.fn();

vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
  artifactUrl: (runId: string, path: string) =>
    `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
}));
// The agentic profiles' API answers with the mock of `../../settings/api/settings` too.
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
// The run context's API answers with the mock of `../../settings/api/settings`.
vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/nodes", () => ({
  fetchNodeIO: (...args: unknown[]) => fetchNodeIOMock(...args),
}));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import type { ArtifactSource } from "./MarkdownArtifactModal";
import type { FileInfo } from "../api/nodes";

function makeFile(path: string, exists = true): FileInfo {
  return { path, exists, size: 0, frontmatter: null };
}

const SOURCE: ArtifactSource = {
  kind: "static",
  files: [makeFile("artifacts/node/iter-1/out/output.md")],
};

afterEach(() => vi.restoreAllMocks());

describe("MarkdownArtifactModal mermaid remount (#369)", () => {
  beforeEach(() => {
    mountCount = 0;
    fetchArtifactMock.mockReset();
    fetchNodeIOMock.mockReset();
    fetchArtifactMock.mockResolvedValue(
      "# Diagram\n\n```mermaid\nflowchart TD\n  A --> B\n```\n",
    );
  });

  it("mounts the diagram once and keeps it mounted across poll-driven re-renders", async () => {
    const { rerender } = render(
      <MarkdownArtifactModal
        runId="run-1"
        portName="out"
        source={SOURCE}
        onClose={() => {}}
      />,
    );

    // The fenced block is routed to the zoomable diagram once the artifact resolves.
    await screen.findByTestId("mermaid-diagram");
    expect(mountCount).toBe(1);

    // Simulate several poll ticks: NodeDetailPanel re-renders the modal with a
    // fresh `onClose` (`() => setModal(null)`) on every tick.
    for (let i = 0; i < 5; i++) {
      rerender(
        <MarkdownArtifactModal
          runId="run-1"
          portName="out"
          source={SOURCE}
          onClose={() => {}}
        />,
      );
      await act(async () => {});
    }

    // The diagram was never unmounted+remounted → no blank frame → no flicker.
    expect(mountCount).toBe(1);
    expect(screen.getByTestId("mermaid-diagram")).toBeInTheDocument();
  });

  it("keeps the person's zoom across poll-driven re-renders", async () => {
    // A 600 × 400 stage (jsdom lays nothing out).
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(600);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
    const modal = () => (
      <MarkdownArtifactModal runId="run-1" portName="out" source={SOURCE} onClose={() => {}} />
    );
    const { rerender } = render(modal());
    const diagram = await screen.findByTestId("mermaid-diagram");
    // The zoom bar of the block, its buttons named.
    expect(screen.getByRole("toolbar", { name: "Diagram zoom" })).toBeInTheDocument();
    const fitted = diagram.style.transform;

    await act(async () => {
      // The diagram's own zoom, not the modal's (its frame has one too).
      const bar = within(screen.getByRole("toolbar", { name: "Diagram zoom" }));
      fireEvent.click(bar.getByRole("button", { name: "Zoom in" }));
    });
    const zoomed = diagram.style.transform;
    expect(zoomed).not.toBe(fitted);

    for (let i = 0; i < 5; i++) {
      rerender(modal());
      await act(async () => {});
    }
    expect(screen.getByTestId("mermaid-diagram")).toBe(diagram);
    expect(diagram.style.transform).toBe(zoomed);
    expect(mountCount).toBe(1);
  });
});
