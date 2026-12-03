/**
 * CORE-418: the artifact modal wears the cadre de modale (CORE-273): it opens
 * at the reading width, resizes, expands, zooms its body only, and keeps its
 * size, agrandie and zoom per browser under its own key, across iterations,
 * files and reopenings. Its own behaviours stay (Escape, ✕, the backdrop).
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fetchArtifactMock = vi.fn();
const fetchNodeIOMock = vi.fn();

vi.mock("../api/artifacts", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  fetchArtifact: (...args: unknown[]) => fetchArtifactMock(...args),
}));
vi.mock("../api/nodes", () => ({
  fetchNodeIO: (...args: unknown[]) => fetchNodeIOMock(...args),
}));
vi.mock("react-markdown", () => ({
  default: ({ children }: { children: string }) => <div>{children}</div>,
}));
vi.mock("remark-gfm", () => ({ default: () => null }));

import MarkdownArtifactModal from "./MarkdownArtifactModal";
import { clickBackdrop } from "../../test/clickBackdrop";
import { MODAL_FRAME_STORAGE_PREFIX, resetModalFrameMemory } from "../../shared/ui/kit/modalFrameMemory";
import type { FileInfo } from "../api/nodes";

const file = (path: string): FileInfo => ({ path, exists: true, size: 0, frontmatter: null });

function openStatic(onClose = vi.fn()) {
  const view = render(
    <MarkdownArtifactModal runId="run-1" portName="out" source={{ kind: "static", files: [file("/a/out.md")] }} onClose={onClose} />,
  );
  return { ...view, modal: screen.getByTestId("artifact-modal"), onClose };
}

const body = (modal: HTMLElement) => modal.querySelector<HTMLElement>(".art__body")!;
const zoomOf = (modal: HTMLElement) => body(modal).style.getPropertyValue("zoom") || "1";

beforeEach(() => {
  fetchArtifactMock.mockReset();
  fetchNodeIOMock.mockReset();
  fetchArtifactMock.mockResolvedValue("# Hello");
});
afterEach(() => {
  localStorage.clear();
  resetModalFrameMemory();
});

describe("the artifact modal in the cadre de modale", () => {
  it("opens at the reading width with the grips, Expand and the Zoom de modale", async () => {
    const { modal } = openStatic();
    expect(modal).toHaveClass("art", "d-framed", "d-framed--l");
    expect(modal.style.width).toBe("");
    expect(modal.querySelectorAll("[data-grip]")).toHaveLength(8);
    expect(screen.getByTestId("modal-expand")).toBeInTheDocument();
    expect(screen.getByTestId("modal-zoom")).toBeInTheDocument();
    // The order of the title bar: own tools · Zoom de modale · Expand · separator · ✕.
    const head = modal.querySelector(".art__head")!;
    const expand = screen.getByTestId("modal-expand");
    const close = screen.getByTestId("artifact-close");
    expect(head.contains(expand)).toBe(true);
    expect(expand.compareDocumentPosition(close) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await screen.findByText("# Hello");
  });

  it("lets the text follow the modal: no 76ch reading cap, no fixed 900/680 px", () => {
    const css = readFileSync(join(import.meta.dirname, "artifacts/artifact.css"), "utf8");
    expect(css).not.toMatch(/max-width:\s*76ch/);
    expect(css).not.toMatch(/width:\s*900px/);
  });

  it("zooms the body only, not the title bar nor the footer", async () => {
    const { modal } = openStatic();
    await screen.findByText("# Hello");
    fireEvent.keyDown(body(modal), { key: "=", ctrlKey: true });
    fireEvent.keyDown(body(modal), { key: "=", ctrlKey: true });
    fireEvent.keyDown(body(modal), { key: "=", ctrlKey: true });
    expect(zoomOf(modal)).toBe("1.3");
    expect(modal.querySelector<HTMLElement>(".art__head")!.style.getPropertyValue("zoom")).toBe("");
    expect(modal.querySelector<HTMLElement>(".art__foot")!.style.getPropertyValue("zoom")).toBe("");
  });

  it("takes the focus on opening, so Ctrl+= reaches it, and gives it back on close", async () => {
    const opener = document.createElement("button");
    document.body.appendChild(opener);
    opener.focus();
    const { modal, unmount } = openStatic();
    expect(modal).toHaveFocus();
    await screen.findByText("# Hello");
    unmount();
    expect(opener).toHaveFocus();
    opener.remove();
  });

  it("takes the focus back when a pager arrow clicked to the first or last iteration turns disabled", async () => {
    fetchNodeIOMock.mockImplementation((_run: string, _node: string, iter: number) =>
      Promise.resolve({ inputs: [], outputs: [{ port: "out", files: [file(`/a/iter-${iter}/out.md`)] }] }),
    );
    const iterations = [1, 2].map((iter) => ({ iter, status: "completed" as const, started_at: null, completed_at: null }));
    const source = { kind: "iter-nav" as const, nodeId: "n1", portKind: "output" as const, iterations, initialIter: 2 };
    const user = userEvent.setup();
    render(<MarkdownArtifactModal runId="run-1" portName="out" source={source} onClose={vi.fn()} />);
    const modal = screen.getByTestId("artifact-modal");
    await screen.findByText("# Hello");
    const prev = screen.getByTestId("iter-prev");
    await user.click(prev);
    await waitFor(() => expect(prev).toBeDisabled());
    expect(modal).toHaveFocus();
    // The Zoom de modale's shortcut still reaches it.
    fireEvent.keyDown(document.activeElement!, { key: "=", ctrlKey: true });
    expect(zoomOf(modal)).toBe("1.1");

    // A browser that already dropped the focus to <body>: the modal takes it back too.
    const next = screen.getByTestId("iter-next");
    next.focus();
    await user.click(next);
    await waitFor(() => expect(next).toBeDisabled());
    expect(modal).toHaveFocus();
    modal.blur();
    expect(document.activeElement).toBe(document.body);
    await user.click(screen.getByTestId("iter-prev"));
    await waitFor(() => expect(fetchNodeIOMock).toHaveBeenLastCalledWith("run-1", "n1", 1));
    expect(modal).toHaveFocus();
  });

  it("toggles agrandie by double-clicking the title bar, not its buttons", async () => {
    const { modal } = openStatic();
    await screen.findByText("# Hello");
    fireEvent.doubleClick(screen.getByTestId("artifact-close"));
    expect(modal).not.toHaveAttribute("data-maximised");
    fireEvent.doubleClick(modal.querySelector(".art__head")!);
    expect(modal).toHaveAttribute("data-maximised");
    expect(screen.getByTestId("modal-expand")).toHaveAttribute("aria-pressed", "true");
    expect(modal.querySelectorAll("[data-grip]")).toHaveLength(0);
  });

  it("keeps the zoom and agrandie across iterations, and reopens with them", async () => {
    fetchNodeIOMock.mockImplementation((_run: string, _node: string, iter: number) =>
      Promise.resolve({ inputs: [], outputs: [{ port: "out", files: [file(`/a/iter-${iter}/out.md`)] }] }),
    );
    const iterations = [1, 2].map((iter) => ({ iter, status: "completed" as const, started_at: null, completed_at: null }));
    const source = { kind: "iter-nav" as const, nodeId: "n1", portKind: "output" as const, iterations, initialIter: 2 };
    const user = userEvent.setup();
    const first = render(<MarkdownArtifactModal runId="run-1" portName="out" source={source} onClose={vi.fn()} />);
    let modal = screen.getByTestId("artifact-modal");
    await screen.findByText("# Hello");
    await user.click(screen.getByTestId("modal-expand"));
    fireEvent.keyDown(body(modal), { key: "=", ctrlKey: true });
    expect(zoomOf(modal)).toBe("1.1");
    await user.click(screen.getByTestId("iter-prev"));
    await waitFor(() => expect(fetchNodeIOMock).toHaveBeenLastCalledWith("run-1", "n1", 1));
    expect(zoomOf(modal)).toBe("1.1");
    expect(modal).toHaveAttribute("data-maximised");
    first.unmount();

    // Another output of another node: same kind of modal, same state.
    render(
      <MarkdownArtifactModal runId="run-2" portName="report" source={{ kind: "static", files: [file("/b/report.md")] }} onClose={vi.fn()} />,
    );
    modal = screen.getByTestId("artifact-modal");
    expect(zoomOf(modal)).toBe("1.1");
    expect(modal).toHaveAttribute("data-maximised");
    expect(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}artifact`)).not.toBeNull();
    await act(async () => {});
  });

  it("keeps « What's new » in a memory of its own, at its compact reading width", async () => {
    const { modal, unmount } = openStatic();
    await screen.findByText("# Hello");
    fireEvent.keyDown(body(modal), { key: "=", ctrlKey: true });
    unmount();
    render(
      <MarkdownArtifactModal
        runId=""
        portName="What's new"
        size="m"
        testId="changelog-modal"
        frameKey="whats-new"
        source={{ kind: "inline", content: "notes" }}
        onClose={vi.fn()}
      />,
    );
    const changelog = screen.getByTestId("changelog-modal");
    expect(changelog).toHaveClass("art--m", "d-framed");
    expect(zoomOf(changelog)).toBe("1");
    expect(screen.getByTestId("modal-expand")).toBeInTheDocument();
  });

  it("leaves the arrow keys of a control in it (the zoom popover's steps) to that control", async () => {
    fetchNodeIOMock.mockImplementation((_run: string, _node: string, iter: number) =>
      Promise.resolve({ inputs: [], outputs: [{ port: "out", files: [file(`/a/iter-${iter}/out.md`)] }] }),
    );
    const iterations = [1, 2].map((iter) => ({ iter, status: "completed" as const, started_at: null, completed_at: null }));
    render(
      <MarkdownArtifactModal
        runId="run-1"
        portName="out"
        source={{ kind: "iter-nav", nodeId: "n1", portKind: "output", iterations, initialIter: 1 }}
        onClose={vi.fn()}
      />,
    );
    await screen.findByText("# Hello");
    const radio = document.createElement("button");
    radio.setAttribute("role", "radio");
    screen.getByTestId("artifact-modal").appendChild(radio);
    fireEvent.keyDown(radio, { key: "ArrowRight" });
    expect(fetchNodeIOMock).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(window, { key: "ArrowRight" });
    await waitFor(() => expect(fetchNodeIOMock).toHaveBeenLastCalledWith("run-1", "n1", 2));
    radio.remove();
  });

  it("still closes on Escape, ✕ and a click on the backdrop, not on a resize released over it", async () => {
    const { modal, onClose } = openStatic();
    await screen.findByText("# Hello");
    const scrim = modal.parentElement!;
    // A resize pressed on a grip and released over the backdrop does not close.
    const grip = modal.querySelector<HTMLElement>('[data-grip="e"]')!;
    fireEvent.pointerDown(grip, { clientX: 700, clientY: 300 });
    fireEvent.pointerUp(scrim, { clientX: 1000, clientY: 300 });
    fireEvent.click(scrim);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.pointerUp(grip, { clientX: 1000, clientY: 300 });
    clickBackdrop(scrim);
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByTestId("artifact-close"));
    expect(onClose).toHaveBeenCalledTimes(2);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(3);
  });
});
