/**
 * The Pipeline's own confirmations on the cadre de modale (CORE-419): compact
 * width, the gestures, a memory per kind; Escape, the backdrop and their
 * buttons as before.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import FinishEditingConfirmModal from "./FinishEditingConfirmModal";
import LaunchDraftModal from "./LaunchDraftModal";
import NewPipelineModal from "./NewPipelineModal";
import OverwriteDefaultPipelineModal from "./OverwriteDefaultPipelineModal";
import type { OpenPipeline } from "../store/editState";
import { clickBackdrop } from "../../test/clickBackdrop";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../../test/modalFrame";

vi.mock("../../run/api/runPipeline", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../run/api/runPipeline")>()),
  fetchRunPipelineOverwritePreview: vi.fn(() => new Promise(() => {})),
}));

forgetModalFrames();

describe("Finish editing with unsaved changes", () => {
  it("keeps its compact width, with the gestures and its own memory", () => {
    render(<FinishEditingConfirmModal onCancel={vi.fn()} onDiscard={vi.fn()} onSave={vi.fn()} />);
    const dialog = screen.getByTestId("finish-editing-modal");
    // Three buttons in its footer: the compact `m`, not the 380 px of `s`.
    expectModalFrame(dialog, "m");
    expectRememberedAs(dialog, "finish-editing-confirm");
  });

  it("keeps editing on Escape, the backdrop and its ✕; its three ways out unchanged", () => {
    const onCancel = vi.fn();
    const onDiscard = vi.fn();
    const onSave = vi.fn();
    render(<FinishEditingConfirmModal onCancel={onCancel} onDiscard={onDiscard} onSave={onSave} />);
    fireEvent.keyDown(document, { key: "Escape" });
    clickBackdrop(screen.getByTestId("finish-editing-backdrop"));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onCancel).toHaveBeenCalledTimes(3);
    fireEvent.click(screen.getByTestId("finish-editing-discard"));
    fireEvent.click(screen.getByTestId("finish-editing-save"));
    expect(onDiscard).toHaveBeenCalledOnce();
    expect(onSave).toHaveBeenCalledOnce();
  });

  it("does not close on a resize released over the backdrop", () => {
    const onCancel = vi.fn();
    render(<FinishEditingConfirmModal onCancel={onCancel} onDiscard={vi.fn()} onSave={vi.fn()} />);
    const grip = screen.getByTestId("finish-editing-modal").querySelector<HTMLElement>('[data-grip="e"]')!;
    const backdrop = screen.getByTestId("finish-editing-backdrop");
    fireEvent.pointerDown(grip, { clientX: 500, clientY: 300 });
    fireEvent.pointerUp(backdrop);
    fireEvent.click(backdrop);
    expect(onCancel).not.toHaveBeenCalled();
  });
});

describe("Launch with a draft", () => {
  it("keeps its compact width, with the gestures; Escape cancels", () => {
    const onCancel = vi.fn();
    render(
      <LaunchDraftModal
        draft={{ tabId: "t", pipelineName: "simple", changes: 2, next: 3, last: { number: 2, title: "v2" } }}
        onChoose={vi.fn()}
        onCancel={onCancel}
      />,
    );
    const dialog = screen.getByRole("dialog", { name: "Run simple" });
    expectModalFrame(dialog, "m");
    expectRememberedAs(dialog, "launch-draft");
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe("Escape in the Zoom de modale's popover", () => {
  it("closes the popover alone, the dialog stays open", () => {
    const onCancel = vi.fn();
    render(
      <LaunchDraftModal
        draft={{ tabId: "t", pipelineName: "simple", changes: 2, next: 3, last: { number: 2, title: "v2" } }}
        onChoose={vi.fn()}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByTestId("modal-zoom"));
    const panel = document.querySelector<HTMLElement>(".d-pop")!;
    expect(panel).not.toBeNull();
    fireEvent.keyDown(panel, { key: "Escape" });
    expect(onCancel).not.toHaveBeenCalled();
    expect(document.querySelector(".d-pop")).toBeNull();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe("New pipeline", () => {
  it("keeps its compact width, with the gestures", () => {
    render(<NewPipelineModal onClose={vi.fn()} />);
    const dialog = screen.getByTestId("new-pipeline-dialog");
    expectModalFrame(dialog, "s");
    expectRememberedAs(dialog, "new-pipeline");
    expect(screen.getByTestId("new-pipeline-name")).toHaveFocus();
  });
});

describe("Overwrite the default pipeline", () => {
  it("keeps its compact width, with the gestures", () => {
    const tab = {
      id: "run:r1",
      scope: "run",
      pipeline: { name: "simple" },
      prompts: {},
      diagnostics: [],
      dirty: false,
      externalDirty: false,
      runId: "r1",
    } as unknown as OpenPipeline & { runId: string };
    render(<OverwriteDefaultPipelineModal tab={tab} onClose={vi.fn()} />);
    const dialog = screen.getByTestId("overwrite-default-modal");
    expectModalFrame(dialog, "m");
    expectRememberedAs(dialog, "overwrite-default-pipeline");
  });
});
