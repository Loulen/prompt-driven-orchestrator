import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// CORE-544: in the artifact modal, the Agrandir shortcut opens the first
// visible mermaid diagram in the Visionneuse (as its Expand does); with none in
// view it toggles the cadre's Expand; with the Visionneuse open it closes it.
// REAL react-markdown; mermaid's render hook mocked (jsdom has no getBBox).

vi.mock("../../shared/ui/useMermaidSvg", () => ({
  useMermaidSvg: (source: string) => ({ status: "ok" as const, svg: `<svg viewBox="0 0 400 300"><title>${source}</title></svg>` }),
}));

const fetchArtifactMock = vi.fn();
vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/nodes", () => ({ fetchNodeIO: vi.fn() }));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import { installAgrandirShortcut } from "../../shared/lib/agrandirShortcut";
import { forgetModalFrames } from "../../test/modalFrame";
import { pressAgrandir } from "../../test/agrandir";

const fence = (source: string) => "```mermaid\n" + source + "\n```\n";
const DOC = ["# Doc", "![first](/a.png)", fence("graph TD; A-->B"), "text", fence("graph TD; C-->D")].join("\n\n");

/** The body shows 0–500 px; the diagrams sit at `tops` (300 px tall each). */
function layout(tops: number[]) {
  const rect = (top: number, height: number) => ({ top, bottom: top + height, left: 0, right: 800, width: 800, height, x: 0, y: top, toJSON: () => ({}) });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.classList.contains("art__body")) return rect(0, 500) as DOMRect;
    const frames = [...document.querySelectorAll('[data-testid="mermaid-zoom"]')];
    const at = frames.indexOf(this);
    return (at >= 0 ? rect(tops[at] ?? -10_000, 300) : rect(0, 0)) as DOMRect;
  });
}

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
  await screen.findByAltText("first");
}

const expand = () => screen.getByTestId("modal-expand");

describe("MarkdownArtifactModal and the Agrandir shortcut", () => {
  forgetModalFrames();
  let uninstall = () => {};
  beforeEach(() => {
    fetchArtifactMock.mockReset();
    uninstall = installAgrandirShortcut();
  });
  afterEach(() => {
    uninstall();
    vi.restoreAllMocks();
  });

  it("opens the first visible diagram in the Visionneuse, then closes it; the modal keeps its size", async () => {
    await renderDoc();
    // The first diagram scrolled above the view, the second showing.
    layout([-400, 200]);
    expect(pressAgrandir()).toBe(true);
    // Image, diagram, diagram: the second diagram is the third visual.
    expect(screen.getByTestId("viewer-counter").textContent).toBe("3 of 3");
    expect(expand()).toHaveAttribute("aria-pressed", "false");
    pressAgrandir();
    expect(screen.queryByTestId("viewer")).toBeNull();
    expect(expand()).toHaveAttribute("aria-pressed", "false");
  });

  it("counts a diagram showing in part", async () => {
    await renderDoc();
    layout([-250, 900]);
    pressAgrandir();
    expect(screen.getByTestId("viewer-counter").textContent).toBe("2 of 3");
  });

  it("toggles the modal's Expand when no diagram is in view", async () => {
    await renderDoc();
    layout([-400, 600]);
    pressAgrandir();
    expect(screen.queryByTestId("viewer")).toBeNull();
    expect(expand()).toHaveAttribute("aria-pressed", "true");
    pressAgrandir();
    expect(expand()).toHaveAttribute("aria-pressed", "false");
  });

  it("toggles the modal's Expand in a document without diagrams", async () => {
    await renderDoc("# Doc\n\n![first](/a.png)");
    layout([]);
    pressAgrandir();
    expect(expand()).toHaveAttribute("aria-pressed", "true");
  });

  it("closes the Visionneuse opened on an image", async () => {
    await renderDoc();
    layout([-400, 600]);
    act(() => screen.getByRole("button", { name: "Open first" }).click());
    expect(screen.getByTestId("viewer")).toBeInTheDocument();
    pressAgrandir();
    expect(screen.queryByTestId("viewer")).toBeNull();
    expect(expand()).toHaveAttribute("aria-pressed", "false");
  });
});
