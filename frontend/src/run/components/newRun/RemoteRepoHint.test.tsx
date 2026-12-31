import { afterEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import OverlayDialog from "../../../shared/ui/OverlayDialog";
import type { RepoClone } from "../../store/newRun/useRepoClone";
import RemoteRepoHint from "./RemoteRepoHint";

const clone = {
  cloneTarget: { name: "shop-web", path: "/home/bob/pdo/repos/shop-web", cloned: false },
  clonePath: null,
  setClonePath: vi.fn(),
  cloneJob: null,
  cloneError: null,
  cloning: false,
  cancelClone: vi.fn(),
} as unknown as RepoClone;

/** The form of New Run, « Clone into » being edited. */
function edit() {
  render(
    <OverlayDialog title="New Run" onClose={vi.fn()}>
      <input type="checkbox" aria-label="Auto" />
      <RemoteRepoHint clone={clone} home="/home/bob" />
      <textarea aria-label="Prompt" />
    </OverlayDialog>,
  );
  fireEvent.click(screen.getByTestId("remote-repo-change"));
  const folder = screen.getByTestId("remote-repo-path");
  expect(folder).toHaveFocus();
  return folder;
}

describe("RemoteRepoHint in New Run: the focus after « Clone into » (CORE-705)", () => {
  afterEach(() => void vi.useRealTimers());

  it("goes to the control the user leaves for, not to the first of the form", async () => {
    // Only the test runs the timers: none can fire while the focus is on the page.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const folder = edit();
    // A browser leaves the focus on the page between the blur and the next
    // focus, and runs the microtasks then: jsdom's own Tab does neither.
    await act(async () => folder.blur());
    expect(document.body).toHaveFocus();
    act(() => screen.getByLabelText("Prompt").focus());
    await act(async () => void vi.runAllTimers());
    expect(screen.queryByTestId("remote-repo-path")).toBeNull();
    expect(screen.getByLabelText("Prompt")).toHaveFocus();
  });

  it.each(["Enter", "Escape"])("goes back to « change » on %s", async (key) => {
    const folder = edit();
    await act(async () => void fireEvent.keyDown(folder, { key }));
    expect(screen.queryByTestId("remote-repo-path")).toBeNull();
    expect(screen.getByTestId("remote-repo-change")).toHaveFocus();
  });
});
