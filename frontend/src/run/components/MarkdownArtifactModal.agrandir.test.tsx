// CORE-426: the artefact modal is an enlargeable surface of the modal layer:
// its header button or the Agrandir shortcut enlarges it over the node's
// terminal, and the image lightbox it opens is the foreground in turn.
import { render, screen, fireEvent, act } from "@testing-library/react";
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
vi.mock("react-markdown", () => ({
  default: ({ children }: { children: string }) => <div>{children}</div>,
}));
vi.mock("remark-gfm", () => ({ default: () => null }));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import type { FileInfo } from "../api/nodes";
import type { IterationInfo } from "../../shared/generated/IterationInfo";
import { installAgrandirShortcut } from "../../shared/lib/agrandirShortcut";
import { foreground } from "../../shared/lib/foreground";
import { clickBackdrop } from "../../test/clickBackdrop";

const AGRANDIR = { key: "Enter", ctrlKey: true, shiftKey: true };

function makeFile(path: string): FileInfo {
  return { path, exists: true, size: 0, frontmatter: null };
}

const pressAgrandir = () => fireEvent.keyDown(document.body, AGRANDIR);
const modal = () => screen.getByTestId("artifact-modal");
const isEnlarged = () => modal().classList.contains("art--enlarged");

describe("MarkdownArtifactModal: Agrandir", () => {
  let terminal = vi.fn();
  let cleanup = () => {};
  beforeEach(() => {
    fetchArtifactMock.mockReset().mockResolvedValue("# Hello");
    fetchNodeIOMock.mockReset();
    // The node's terminal, displayed under the modal.
    terminal = vi.fn();
    const off = foreground.register({ kind: "target", layer: "terminal", toggle: terminal });
    const uninstall = installAgrandirShortcut();
    cleanup = () => {
      uninstall();
      off();
    };
  });
  afterEach(() => cleanup());

  const files = (n: number) => Array.from({ length: n }, (_, i) => makeFile(`/out/${i}.md`));

  it("opens at its normal size; the shortcut enlarges it, then brings it back, the terminal untouched", () => {
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />);
    expect(isEnlarged()).toBe(false);
    pressAgrandir();
    expect(isEnlarged()).toBe(true);
    expect(screen.getByTestId("artifact-scrim").classList.contains("art-scrim--enlarged")).toBe(true);
    pressAgrandir();
    expect(isEnlarged()).toBe(false);
    expect(terminal).not.toHaveBeenCalled();
  });

  it("has an Expand / Collapse button in its header, the shortcut in its tooltip", () => {
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />);
    const button = screen.getByTestId("artifact-expand");
    expect(button).toHaveAccessibleName("Expand");
    fireEvent.click(button);
    expect(isEnlarged()).toBe(true);
    expect(screen.getByTestId("artifact-expand")).toHaveAccessibleName("Collapse");
    fireEvent.click(screen.getByTestId("artifact-expand"));
    expect(isEnlarged()).toBe(false);
  });

  it("ends its tooltip with the Agrandir shortcut, in both states", async () => {
    const user = userEvent.setup();
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />);
    await user.hover(screen.getByTestId("artifact-expand"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("Expand (Ctrl+Shift+Enter)");
    await user.unhover(screen.getByTestId("artifact-expand"));
    pressAgrandir();
    await user.hover(screen.getByTestId("artifact-expand"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("Collapse (Ctrl+Shift+Enter)");
  });

  it("sits after Copy and before Close in the header", () => {
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />);
    const ids = Array.from(modal().querySelectorAll("header [data-testid]")).map((el) => el.getAttribute("data-testid"));
    const at = (id: string) => ids.indexOf(id);
    expect(at("artifact-copy")).toBeLessThan(at("artifact-expand"));
    expect(at("artifact-download")).toBeLessThan(at("artifact-expand"));
    expect(at("artifact-expand")).toBeLessThan(at("artifact-close"));
  });

  it("stays enlarged across ← → between files; ← → still page", () => {
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(2) }} onClose={() => {}} />);
    pressAgrandir();
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(screen.getByTestId("file-nav")).toHaveTextContent("file 2 of 2");
    expect(isEnlarged()).toBe(true);
  });

  it("Escape and the backdrop still close it when enlarged", () => {
    const onClose = vi.fn();
    render(<MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={onClose} />);
    pressAgrandir();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(1);
    clickBackdrop(screen.getByTestId("artifact-scrim"));
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("reopens at its normal size", () => {
    const ui = () => <MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />;
    const { unmount } = render(ui());
    pressAgrandir();
    unmount();
    render(ui());
    expect(isEnlarged()).toBe(false);
  });

  it("closed, it no longer hides the terminal from the shortcut", () => {
    const { unmount } = render(
      <MarkdownArtifactModal runId="r" portName="out" source={{ kind: "static", files: files(1) }} onClose={() => {}} />,
    );
    unmount();
    pressAgrandir();
    expect(terminal).toHaveBeenCalledTimes(1);
  });

  it("stays enlarged across iterations", async () => {
    fetchNodeIOMock.mockImplementation(async (_run: string, _node: string, iter: number) => ({
      inputs: [],
      outputs: [{ port: "out", repeated: false, files: [makeFile(`/iter-${iter}/out.md`)] }],
    }));
    const iterations: IterationInfo[] = [1, 2].map((iter) => ({ iter, status: "completed", started_at: null, completed_at: null }));
    render(
      <MarkdownArtifactModal
        runId="r"
        portName="out"
        source={{ kind: "iter-nav", nodeId: "n", portKind: "output", iterations, initialIter: 1 }}
        onClose={() => {}}
      />,
    );
    await act(async () => {});
    pressAgrandir();
    fireEvent.click(screen.getByTestId("iter-next"));
    await act(async () => {});
    expect(screen.getByTestId("iter-nav")).toHaveTextContent("iter 2 of 2");
    expect(isEnlarged()).toBe(true);
  });

  it("an image open in the lightbox is the foreground: the shortcut closes it, the enlarged modal stays at its size", async () => {
    render(
      <MarkdownArtifactModal
        runId="r"
        portName="shot"
        portType="image"
        source={{ kind: "static", files: [makeFile("/out/a.png")] }}
        onClose={() => {}}
      />,
    );
    await act(async () => {});
    pressAgrandir();
    fireEvent.click(screen.getByTestId("image-viewer-img"));
    expect(screen.getByTestId("image-lightbox")).toBeInTheDocument();
    pressAgrandir();
    expect(screen.queryByTestId("image-lightbox")).not.toBeInTheDocument();
    expect(modal()).toBeInTheDocument();
    expect(isEnlarged()).toBe(true);
    expect(terminal).not.toHaveBeenCalled();
  });
});
