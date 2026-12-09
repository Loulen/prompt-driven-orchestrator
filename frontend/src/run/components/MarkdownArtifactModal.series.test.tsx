import { render, screen, fireEvent, within } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// CORE-422: the series of a markdown document. REAL react-markdown (the `img` /
// `pre` overrides run end to end); mermaid's render hook mocked (jsdom has no
// getBBox): a source holding "invalid" fails, any other renders.

vi.mock("../../shared/ui/useMermaidSvg", () => ({
  useMermaidSvg: (source: string) =>
    source.includes("invalid")
      ? { status: "failed" as const }
      : { status: "ok" as const, svg: `<svg viewBox="0 0 400 300"><title>${source}</title></svg>` },
}));

const fetchArtifactMock = vi.fn();
const fetchNodeIOMock = vi.fn();

vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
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

const fence = (source: string) => "```mermaid\n" + source + "\n```\n";

/** image / mermaid / image (the same) / mermaid (the same) / invalid mermaid / image. */
const DOC = [
  "# Doc",
  "![first](/a.png)",
  fence("graph TD; A-->B"),
  "![again](/a.png)",
  fence("graph TD; A-->B"),
  fence("invalid ::: diagram"),
  "![last](/c.png)",
].join("\n\n");

async function renderDoc(doc = DOC) {
  fetchArtifactMock.mockResolvedValue(doc);
  render(
    <MarkdownArtifactModal
      runId="run-1"
      portName="out"
      source={{ kind: "static", files: [{ path: "artifacts/n/iter-1/out/output.md", exists: true, size: 0, frontmatter: null }] }}
      onClose={() => {}}
    />,
  );
  await screen.findByAltText("last");
}

const counter = () => screen.getByTestId("viewer-counter").textContent;
const viewer = () => within(screen.getByTestId("viewer"));
// The modal frame has its own "Expand": only count the diagrams' toolbars.
const diagramExpands = () =>
  screen
    .getAllByRole("toolbar", { name: "Diagram zoom" })
    .flatMap((bar) => within(bar).queryAllByRole("button", { name: "Expand" }));
const closeViewer = () => fireEvent.keyDown(window, { key: "Escape" });

describe("MarkdownArtifactModal, the series of the document", () => {
  beforeEach(() => {
    fetchArtifactMock.mockReset();
    fetchNodeIOMock.mockReset();
  });

  it("opens a clicked image at its place among the document's valid visuals", async () => {
    await renderDoc();
    fireEvent.click(screen.getByRole("button", { name: "Open last" }));
    // 3 images + 2 valid diagrams: the invalid one is left out.
    expect(counter()).toBe("5 of 5");
    expect(viewer().getByTestId("viewer-image")).toHaveAttribute("src", "/c.png");
  });

  it("keeps identical images apart: each opens at its own position", async () => {
    await renderDoc();
    fireEvent.click(screen.getByRole("button", { name: "Open first" }));
    expect(counter()).toBe("1 of 5");
    closeViewer();
    fireEvent.click(screen.getByRole("button", { name: "Open again" }));
    expect(counter()).toBe("3 of 5");
  });

  it("opens a diagram by Expand at its index, identical diagrams kept apart", async () => {
    await renderDoc();
    const expands = diagramExpands();
    // Two valid diagrams, two Expand; the invalid one is raw code, without.
    expect(expands).toHaveLength(2);
    expect(screen.getByTestId("mermaid-error")).toHaveTextContent("invalid ::: diagram");

    fireEvent.click(expands[0]);
    expect(counter()).toBe("2 of 5");
    expect(viewer().getByTestId("viewer-mermaid-svg").innerHTML).toContain("graph TD; A--&gt;B");
    closeViewer();

    fireEvent.click(diagramExpands()[1]);
    expect(counter()).toBe("4 of 5");
  });

  it("walks the whole series, images and diagrams in the order of the document", async () => {
    await renderDoc();
    fireEvent.click(screen.getByRole("button", { name: "Open first" }));
    const seen: string[] = [];
    for (let i = 0; i < 5; i++) {
      seen.push(viewer().queryByTestId("viewer-image")?.getAttribute("src") ?? "mermaid");
      fireEvent.keyDown(window, { key: "ArrowRight" });
    }
    expect(seen).toEqual(["/a.png", "mermaid", "/a.png", "mermaid", "/c.png"]);
    expect(counter()).toBe("5 of 5");
  });

  it("keeps the modal open when the Visionneuse closes, and gives the focus back to Expand", async () => {
    await renderDoc();
    const expand = diagramExpands()[0];
    expand.focus();
    fireEvent.click(expand);
    closeViewer();
    expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
    expect(screen.getByTestId("artifact-modal")).toBeInTheDocument();
    expect(document.activeElement).toBe(expand);
  });

  it("shows no counter for a document of a single visual", async () => {
    await renderDoc("![last](/c.png)\n");
    fireEvent.click(screen.getByRole("button", { name: "Open last" }));
    expect(screen.queryByTestId("viewer-counter")).not.toBeInTheDocument();
  });
});
