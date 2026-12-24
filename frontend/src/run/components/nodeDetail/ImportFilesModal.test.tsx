import { act, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";
import { ApiError } from "../../../shared/http/client";

const { importMock, sendMock, settingsMock, clipboardMock } = vi.hoisted(() => ({
  importMock: vi.fn(),
  sendMock: vi.fn(),
  settingsMock: vi.fn(),
  clipboardMock: vi.fn(),
}));

vi.mock("../../api/nodes", () => ({
  importNodeFiles: (...args: unknown[]) => importMock(...args),
}));
vi.mock("../../../session/api/sessions", () => ({
  sendTextToNodeTerminal: (...args: unknown[]) => sendMock(...args),
}));
vi.mock("../../../settings/api/settings", async () => ({
  ...(await vi.importActual<typeof import("../../../settings/api/settings")>(
    "../../../settings/api/settings",
  )),
  fetchSettings: () => settingsMock(),
}));
vi.mock("../../../shared/lib/clipboard", () => ({
  copyToClipboard: (text: string) => clipboardMock(text),
}));

import ImportFilesModal from "./ImportFilesModal";
import { foreground } from "../../../shared/lib/foreground";
import { installAgrandirShortcut } from "../../../shared/lib/agrandirShortcut";
import { pressAgrandir } from "../../../test/agrandir";
import Toaster from "../../../shared/ui/Toaster";
import { resetToasts } from "../../../shared/ui/toast";
import { TAKE_CONTROL_REQUESTED } from "../../../session/model/terminalRole";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../../../test/modalFrame";

const PATH = ".pdo/artifacts/_attachments/grill/contrat.pdf";
const TEXT = `I imported a file for you: \`${PATH}\` (path relative to the worktree root).`;

function pdf(name = "contrat.pdf", bytes = 4) {
  return new File(["x".repeat(bytes)], name, { type: "application/pdf" });
}

function setup(props: Partial<React.ComponentProps<typeof ImportFilesModal>> = {}) {
  const onClose = vi.fn();
  render(
    <ImportFilesModal
      runId="run-1"
      nodeId="grill"
      iter={2}
      session="pdo-run-1-grill-iter-2"
      initialFiles={[pdf()]}
      onClose={onClose}
      {...props}
    />,
  );
  return { onClose };
}

describe("ImportFilesModal", () => {
  beforeEach(() => {
    importMock.mockReset();
    sendMock.mockReset();
    clipboardMock.mockReset().mockResolvedValue(true);
    settingsMock.mockReset().mockResolvedValue({
      max_attachments_mb: { effective: 1, source: "stored", stored: 1, env: null, default: 50 },
      public_url: { effective: "http://localhost:5272", source: "default", stored: null, env: null, default: "http://localhost:5272" },
    });
  });

  it("opens with the dropped PDF pre-filled, imports it, then shows the text with its final path", async () => {
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    setup();
    expect(screen.getByTestId("import-files")).toHaveTextContent("contrat.pdf");
    expect(screen.getByText("Never committed, removed with the Run.")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    expect(importMock).toHaveBeenCalledWith("run-1", "grill", 2, [expect.any(File)]);
    expect(screen.getByTestId("import-text")).toHaveTextContent(TEXT);
  });

  it("several files in one gesture, and a suffixed name is the one shown", async () => {
    const suffixed = ".pdo/artifacts/_attachments/grill/contrat-1.pdf";
    const annexe = ".pdo/artifacts/_attachments/grill/annexe.csv";
    importMock.mockResolvedValue({
      iter: 2,
      files: [
        { name: "contrat-1.pdf", path: suffixed, size: 4 },
        { name: "annexe.csv", path: annexe, size: 2 },
      ],
    });
    setup({ initialFiles: [pdf(), new File(["a,"], "annexe.csv")] });
    expect(screen.getByTestId("import-submit")).toHaveTextContent("Import 2 files");
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    expect(screen.getByTestId("import-done")).toHaveTextContent("2 files imported.");
    const phrases = screen.getAllByTestId("import-phrase").map((p) => p.textContent);
    expect(phrases).toEqual([
      `I imported a file for you: \`${suffixed}\` (path relative to the worktree root).`,
      `I imported a file for you: \`${annexe}\` (path relative to the worktree root).`,
    ]);
  });

  it("keeps a file picked while React is busy: the picker's list is emptied before it renders", () => {
    setup({ initialFiles: [] });
    const input = screen.getByTestId("import-input");
    // As in a browser, `files` is live: emptying the input's value empties it.
    let live: File[] = [];
    Object.defineProperty(input, "files", { configurable: true, get: () => live });
    Object.defineProperty(input, "value", {
      configurable: true,
      get: () => "",
      set: () => live.splice(0),
    });
    // Two picks in one batch: React runs the updater of the second one later.
    act(() => {
      for (const name of ["first.pdf", "second.pdf"]) {
        live = [pdf(name)];
        fireEvent.change(input);
      }
    });
    expect(screen.getByTestId("import-files")).toHaveTextContent("first.pdf");
    expect(screen.getByTestId("import-files")).toHaveTextContent("second.pdf");
    expect(screen.getByTestId("import-submit")).toBeEnabled();
  });

  it("over the instance budget: a clear message and Import stays off", async () => {
    setup({ initialFiles: [pdf("big.pdf", 2 * 1024 * 1024)] });
    await screen.findByTestId("import-over-budget");
    expect(screen.getByTestId("import-over-budget")).toHaveTextContent("max_attachments_mb");
    expect(screen.getByTestId("import-submit")).toBeDisabled();
    expect(importMock).not.toHaveBeenCalled();
  });

  it("a refusal of the daemon is shown in place, nothing imported", async () => {
    importMock.mockRejectedValue(
      new ApiError("node grill iter 2 has no live session; nothing imported", { status: 409 }),
    );
    setup();
    fireEvent.click(screen.getByTestId("import-submit"));
    expect(await screen.findByTestId("import-error")).toHaveTextContent("nothing imported");
    expect(screen.queryByTestId("import-done")).toBeNull();
  });

  it("a blocked node says why and cannot import", () => {
    setup({ blockedReason: "This node has no live session." });
    expect(screen.getByTestId("import-blocked")).toHaveTextContent("no live session");
    expect(screen.getByTestId("import-submit")).toBeDisabled();
  });

  it("Copy copies the text", async () => {
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    setup();
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    fireEvent.click(screen.getByTestId("import-copy"));
    await waitFor(() => expect(clipboardMock).toHaveBeenCalledWith(TEXT));
    expect(sendMock).not.toHaveBeenCalled();
  });

  it("Copy & send to terminal copies, writes the text without submitting it, and closes without confirmation", async () => {
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    sendMock.mockResolvedValue({ ok: true, iter: 2 });
    const { onClose } = setup();
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    const send = screen.getByTestId("import-send");
    expect(send).toHaveAttribute("title", expect.stringContaining("without submitting"));
    fireEvent.click(send);
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(clipboardMock).toHaveBeenCalledWith(TEXT);
    expect(sendMock).toHaveBeenCalledWith("run-1", "grill", 2, TEXT);
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("a failed terminal write keeps the modal open and says the text is in the clipboard", async () => {
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    sendMock.mockRejectedValue(new ApiError("tmux refused the paste", { status: 502 }));
    const { onClose } = setup();
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    fireEvent.click(screen.getByTestId("import-send"));
    const failed = await screen.findByTestId("import-send-failed");
    expect(failed).toHaveTextContent("tmux refused the paste");
    expect(failed).toHaveTextContent("in your clipboard");
    expect(onClose).not.toHaveBeenCalled();
  });

  it("the path wraps after a slash, never in the middle of a name", async () => {
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    setup();
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    const phrase = screen.getByTestId("import-phrase");
    expect(phrase.querySelectorAll("wbr")).toHaveLength(PATH.split("/").length - 1);
    expect(screen.getByTestId("import-text")).not.toHaveClass("break-all");
  });

  it("a send the daemon refuses to a watching browser writes nothing and offers to take control", async () => {
    resetToasts();
    render(<Toaster />);
    importMock.mockResolvedValue({ iter: 2, files: [{ name: "contrat.pdf", path: PATH, size: 4 }] });
    sendMock.mockRejectedValue(
      new ApiError("another poste has the terminal of grill", {
        status: 409,
        body: {
          error: "not_pilot",
          message: "another poste has the terminal of grill",
          pilot: { kind: "identified", namespace: "test", id: "alice" },
        },
      }),
    );
    const { onClose } = setup({ sendBlockedReason: "Another browser has control of the terminal." });
    fireEvent.click(screen.getByTestId("import-submit"));
    await screen.findByTestId("import-done");
    expect(screen.getByTestId("import-send-blocked")).toHaveTextContent("Another browser has control");
    // The daemon decides: the button sends.
    const send = screen.getByTestId("import-send");
    expect(send).toBeEnabled();
    fireEvent.click(send);

    const toast = await screen.findByTestId("toast-warning");
    expect(toast).toHaveTextContent("Not sent to grill");
    expect(toast).toHaveTextContent("alice (test) pilots this terminal");
    expect(screen.queryByTestId("import-send-failed")).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByTestId("import-send")).toBeEnabled();

    const asked: string[] = [];
    const listen = (e: Event) => asked.push((e as CustomEvent<{ session: string }>).detail.session);
    window.addEventListener(TAKE_CONTROL_REQUESTED, listen);
    fireEvent.click(screen.getByTestId("toast-action"));
    window.removeEventListener(TAKE_CONTROL_REQUESTED, listen);
    expect(asked).toEqual(["pdo-run-1-grill-iter-2"]);
    expect(screen.queryByTestId("toast-warning")).toBeNull();
  });

  it("Escape closes the modal", () => {
    const { onClose } = setup();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalled();
  });

  // CORE-544 (from CORE-428): Tab never walks out to the page under it.
  it("keeps Tab inside the window, from its last control and from a focus left on the page", () => {
    setup();
    const dialog = screen.getByTestId("import-files-modal");
    const outside = document.createElement("button");
    document.body.appendChild(outside);
    try {
      outside.focus();
      fireEvent.keyDown(outside, { key: "Tab" });
      expect(dialog.contains(document.activeElement)).toBe(true);
      const shown = [...dialog.querySelectorAll<HTMLElement>("button:not([disabled])")];
      shown[shown.length - 1].focus();
      fireEvent.keyDown(document.activeElement as HTMLElement, { key: "Tab" });
      expect(dialog.contains(document.activeElement)).toBe(true);
    } finally {
      outside.remove();
    }
  });
});

describe("the cadre de modale (CORE-419)", () => {
  forgetModalFrames();

  it("opens at the reading width with the gestures, remembered as the file import", () => {
    settingsMock.mockReset().mockResolvedValue({
      max_attachments_mb: { effective: 1, source: "stored", stored: 1, env: null, default: 50 },
      public_url: { effective: "http://localhost:5272", source: "default", stored: null, env: null, default: "http://localhost:5272" },
    });
    setup();
    const dialog = screen.getByTestId("import-files-modal");
    expectModalFrame(dialog, "l");
    expectRememberedAs(dialog, "import-files");
  });

  // CORE-544: the Agrandir shortcut toggles the frame's Expand, never the terminal under it.
  it("is the Agrandir shortcut's target over the node's terminal: it toggles its Expand", () => {
    const terminal = vi.fn();
    const offTerminal = foreground.register({ kind: "target", layer: "terminal", toggle: terminal });
    const uninstall = installAgrandirShortcut();
    try {
      setup();
      const expand = screen.getByTestId("modal-expand");
      expect(pressAgrandir()).toBe(true);
      expect(expand).toHaveAttribute("aria-pressed", "true");
      pressAgrandir();
      expect(expand).toHaveAttribute("aria-pressed", "false");
      expect(terminal).not.toHaveBeenCalled();
    } finally {
      uninstall();
      offTerminal();
    }
  });
});
