/**
 * MT-15: over a template a Pipeline link opened from a screen of the app, the
 * editor's toolbar leads with « Back to <screen> », which goes back one entry
 * in the history; absent over any other tab.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./RunToolbarActions", () => ({ default: () => null }));

const { default: EditToolbar } = await import("./EditToolbar");
const { useEditStore } = await import("../store/editStore");
const { resetPipelineReturn, usePipelineLinkReturn } = await import("../../shared/extensions/pipelineLinkReturn");

function renderToolbar() {
  return render(
    <EditToolbar
      onAddNode={vi.fn()}
      onAddNote={vi.fn()}
      onAddNodeFromYaml={vi.fn()}
      libraryEntries={[]}
      onLibraryDelete={vi.fn()}
      onToggleInfo={vi.fn()}
      run={null}
    />,
  );
}

beforeEach(() => {
  resetPipelineReturn();
  useEditStore.setState({ activeTabId: "delivery" });
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("EditToolbar's way back from a Pipeline link", () => {
  it("leads the bar with « Back to Trust » and goes back one entry", () => {
    usePipelineLinkReturn.setState({ back: { tabId: "delivery", label: "Trust" } });
    const back = vi.spyOn(window.history, "back").mockImplementation(() => {});
    renderToolbar();
    const button = screen.getByTestId("pipeline-link-back");
    expect(button).toHaveTextContent("Back to Trust");
    expect(screen.getByTestId("edit-toolbar").firstElementChild).toBe(button);
    fireEvent.click(button);
    expect(back).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });

  it("is absent over another tab, and without a link followed", () => {
    usePipelineLinkReturn.setState({ back: { tabId: "other", label: "Trust" } });
    renderToolbar();
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });
});
