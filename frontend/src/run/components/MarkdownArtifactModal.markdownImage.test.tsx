import { render, screen, fireEvent } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

// This suite deliberately uses the REAL react-markdown (no mock) so the
// `components.img` override that makes embedded images clickable is exercised
// end to end. The sibling MarkdownArtifactModal.test.tsx mocks react-markdown
// and therefore cannot cover this path.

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
import type { FileInfo } from "../api/nodes";

function makeFile(path: string, exists = true): FileInfo {
  return { path, exists, size: 0, frontmatter: null };
}

describe("MarkdownArtifactModal embedded-Visionneuse", () => {
  beforeEach(() => {
    fetchArtifactMock.mockReset();
    fetchNodeIOMock.mockReset();
  });

  it("opens the Visionneuse when an image embedded in markdown is clicked", async () => {
    fetchArtifactMock.mockResolvedValue(
      "# demo\n\n![shot](/runs/run-1/artifact?path=embedded.png)\n",
    );

    render(
      <MarkdownArtifactModal
        runId="run-1"
        portName="out"
        source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/out/output.md")] }}
        onClose={() => {}}
      />,
    );

    // Wait for the async artifact fetch to resolve and the markdown to render.
    const img = await screen.findByAltText("shot");
    expect(img.getAttribute("src")).toBe("/runs/run-1/artifact?path=embedded.png");

    expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
    fireEvent.click(img);

    expect(screen.getByTestId("viewer")).toBeInTheDocument();
    expect(screen.getByTestId("viewer-image").getAttribute("src")).toBe(
      "/runs/run-1/artifact?path=embedded.png",
    );
  });

  it("gives the focus back to the clicked image when the Visionneuse closes", async () => {
    fetchArtifactMock.mockResolvedValue("![shot](/runs/run-1/artifact?path=embedded.png)\n");
    render(
      <MarkdownArtifactModal
        runId="run-1"
        portName="out"
        source={{ kind: "static", files: [makeFile("artifacts/node/iter-1/out/output.md")] }}
        onClose={() => {}}
      />,
    );
    await screen.findByAltText("shot");
    const opener = screen.getByRole("button", { name: "Open shot" });
    opener.focus();
    fireEvent.click(opener);
    expect(screen.getByTestId("viewer")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("viewer")).not.toBeInTheDocument();
    expect(document.activeElement).toBe(opener);
  });
});
