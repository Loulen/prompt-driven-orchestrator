// CORE-427: a diagram of the artefact modal opens large; the Agrandir shortcut
// opens the first visible diagram before it enlarges the modal.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fetchArtifactMock = vi.fn();
const fetchNodeIOMock = vi.fn();

vi.mock("../../settings/api/settings", () => ({
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
  artifactUrl: (runId: string, path: string) => `/runs/${runId}/artifact?path=${encodeURIComponent(path)}`,
}));
vi.mock("../../settings/api/agentProfiles", async () => await import("../../settings/api/settings"));
vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  ...(await import("../../settings/api/settings")),
}));
vi.mock("../api/nodes", () => ({
  fetchNodeIO: (...args: unknown[]) => fetchNodeIOMock(...args),
}));
// jsdom cannot lay out mermaid's SVG: the diagram is drawn as its source.
vi.mock("../../shared/ui/mermaidLoader", () => ({
  loadMermaid: async () => ({
    initialize: () => {},
    parse: async () => ({ diagramType: "flowchart" }),
    render: async (id: string, source: string) => ({
      svg: `<svg id="${id}" viewBox="0 0 10 10"><style>#${id} .node{}</style><text>${source}</text></svg>`,
    }),
  }),
}));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import { installAgrandirShortcut } from "../../shared/lib/agrandirShortcut";
import { foreground } from "../../shared/lib/foreground";
import { clickBackdrop } from "../../test/clickBackdrop";

const AGRANDIR = { key: "Enter", ctrlKey: true, shiftKey: true };
const pressAgrandir = () => fireEvent.keyDown(document.body, AGRANDIR);

// The layout jsdom lacks: the body shows 0..500 px; the n-th diagram sits at
// 100 + 400 n, 300 px high, moved up by the body's scroll.
const VIEW = 500;
function fakeLayout() {
  const original = HTMLElement.prototype.getBoundingClientRect;
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    const box = (top: number, height: number) => ({ top, bottom: top + height, left: 0, right: 0, width: 0, height, x: 0, y: top, toJSON: () => ({}) });
    if (this.classList.contains("art__body")) return box(0, VIEW);
    if (this.classList.contains("mermaid-frame")) {
      const body = this.closest(".art__body") as HTMLElement;
      const n = Array.from(body.querySelectorAll(".mermaid-frame")).indexOf(this);
      return box(100 + 400 * n - body.scrollTop, 300);
    }
    return original.call(this);
  };
  return () => {
    HTMLElement.prototype.getBoundingClientRect = original;
  };
}

const TWO_DIAGRAMS = "# Out\n\n```mermaid\ngraph LR; A-->B\n```\n\ntext\n\n```mermaid\ngraph LR; C-->D\n```\n";

async function renderModal(content = TWO_DIAGRAMS, onClose = vi.fn()) {
  fetchArtifactMock.mockResolvedValue(content);
  render(
    <MarkdownArtifactModal
      runId="r"
      portName="out"
      source={{ kind: "static", files: [{ path: "/a/out/output.md", exists: true, size: 0, frontmatter: null }] }}
      onClose={onClose}
    />,
  );
  const diagrams = (content.match(/```mermaid/g) ?? []).length;
  await waitFor(() => expect(screen.getAllByTestId("mermaid-expand")).toHaveLength(diagrams), { timeout: 5000 });
  // Registered in the modal: the first one, visible, is the target.
  await waitFor(() => expect(frames()[0]).toHaveAttribute("data-target"));
  return onClose;
}

const modal = () => screen.getByTestId("artifact-modal");
const isEnlarged = () => modal().classList.contains("art--enlarged");
const body = () => modal().querySelector(".art__body") as HTMLElement;
const frames = () => Array.from(modal().querySelectorAll(".mermaid-frame"));
const overlay = () => screen.queryByTestId("diagram-overlay");
const scrollBody = (top: number) => {
  body().scrollTop = top;
  fireEvent.scroll(body());
};

describe("MarkdownArtifactModal: diagrams opened large", () => {
  let terminal = vi.fn();
  let cleanup = () => {};
  beforeEach(() => {
    fetchArtifactMock.mockReset();
    fetchNodeIOMock.mockReset();
    terminal = vi.fn();
    const off = foreground.register({ kind: "target", layer: "terminal", toggle: terminal });
    const uninstall = installAgrandirShortcut();
    const unlayout = fakeLayout();
    cleanup = () => {
      unlayout();
      uninstall();
      off();
    };
  });
  afterEach(() => cleanup());

  it("aims the shortcut at the first visible diagram: it opens large, then closes, the modal at its size", async () => {
    await renderModal();
    pressAgrandir();
    expect(overlay()).toBeInTheDocument();
    expect(within(overlay()!).getByTestId("diagram-large")).toHaveTextContent("A-->B");
    expect(isEnlarged()).toBe(false);
    pressAgrandir();
    expect(overlay()).not.toBeInTheDocument();
    expect(isEnlarged()).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });

  it("follows the scroll: the highest diagram still visible is the one opened", async () => {
    await renderModal();
    scrollBody(450);
    pressAgrandir();
    expect(within(overlay()!).getByTestId("diagram-large")).toHaveTextContent("C-->D");
  });

  it("enlarges the modal when every diagram is scrolled out of view", async () => {
    await renderModal();
    scrollBody(2000);
    pressAgrandir();
    expect(overlay()).not.toBeInTheDocument();
    expect(isEnlarged()).toBe(true);
  });

  it("enlarged, the modal still lets the shortcut open its first visible diagram, and stays enlarged under it", async () => {
    await renderModal();
    fireEvent.click(screen.getByTestId("artifact-expand"));
    expect(isEnlarged()).toBe(true);
    pressAgrandir();
    expect(overlay()).toBeInTheDocument();
    pressAgrandir();
    expect(overlay()).not.toBeInTheDocument();
    expect(isEnlarged()).toBe(true);
  });

  it("keeps the targeted diagram's button shown, the key in its tooltip only", async () => {
    const user = userEvent.setup();
    await renderModal();
    const [first, second] = frames();
    expect(first).toHaveAttribute("data-target");
    expect(second).not.toHaveAttribute("data-target");

    const [targeted, other] = screen.getAllByTestId("mermaid-expand");
    await user.hover(targeted);
    expect((await screen.findByRole("tooltip")).textContent).toBe("Expand diagram (Ctrl+Shift+Enter)");
    await user.unhover(targeted);
    await user.hover(other);
    expect((await screen.findByRole("tooltip")).textContent).toBe("Expand diagram");
    await user.unhover(other);

    scrollBody(450);
    expect(frames()[0]).not.toHaveAttribute("data-target");
    expect(frames()[1]).toHaveAttribute("data-target");
  });

  it("reads the target again when an image loads and moves the diagrams", async () => {
    await renderModal();
    // The layout moves without a scroll event: an image above has loaded.
    body().scrollTop = 2000;
    fireEvent.load(body().querySelector("h1")!);
    expect(frames()[0]).not.toHaveAttribute("data-target");
    expect(frames()[1]).not.toHaveAttribute("data-target");
  });

  it("the modal's Expand button, while a diagram is visible, does not show the key and says where it goes", async () => {
    const user = userEvent.setup();
    await renderModal();
    await user.hover(screen.getByTestId("artifact-expand"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("ExpandCtrl+Shift+Enter expands the diagram on screen");
    await user.unhover(screen.getByTestId("artifact-expand"));

    scrollBody(2000);
    await user.hover(screen.getByTestId("artifact-expand"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("Expand (Ctrl+Shift+Enter)");
  });

  it("the button opens its own diagram; Escape closes it alone, the modal stays open where it was", async () => {
    const onClose = await renderModal();
    scrollBody(120);
    fireEvent.click(screen.getAllByTestId("mermaid-expand")[1]);
    expect(within(overlay()!).getByTestId("diagram-large")).toHaveTextContent("C-->D");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(overlay()).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
    expect(body().scrollTop).toBe(120);
    // The next Escape is the modal's.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("a click on the backdrop or on Close closes the diagram, not the modal", async () => {
    const onClose = await renderModal();
    fireEvent.click(screen.getAllByTestId("mermaid-expand")[0]);
    clickBackdrop(screen.getByTestId("diagram-scrim"));
    expect(overlay()).not.toBeInTheDocument();
    fireEvent.click(screen.getAllByTestId("mermaid-expand")[0]);
    fireEvent.click(screen.getByTestId("diagram-close"));
    expect(overlay()).not.toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("titles the overlay with the port and the file, and gives the SVG its own id", async () => {
    await renderModal();
    pressAgrandir();
    const shown = overlay()!;
    expect(shown.querySelector(".art__head")).toHaveTextContent("Diagramout · output.md");
    const small = frames()[0].querySelector("svg")!;
    const large = within(shown).getByTestId("diagram-large").querySelector("svg")!;
    expect(large.id).toBe(`${small.id}-large`);
    expect(large.innerHTML).toContain(`#${small.id}-large .node`);
  });

  it("an artefact without diagram: the shortcut enlarges the modal", async () => {
    fetchArtifactMock.mockResolvedValue("# No diagram");
    render(
      <MarkdownArtifactModal
        runId="r"
        portName="out"
        source={{ kind: "static", files: [{ path: "/a/out/output.md", exists: true, size: 0, frontmatter: null }] }}
        onClose={() => {}}
      />,
    );
    await act(async () => {});
    pressAgrandir();
    expect(isEnlarged()).toBe(true);
    expect(overlay()).not.toBeInTheDocument();
  });
});
