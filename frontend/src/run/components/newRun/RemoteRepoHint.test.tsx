import { useRef } from "react";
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

const cloned = { ...clone, cloneTarget: { ...clone.cloneTarget, cloned: true } } as RepoClone;
const running = {
  ...clone,
  cloning: true,
  cloneJob: { id: "c1", path: "/home/bob/pdo/repos/shop-web", state: "running", progress: null },
} as unknown as RepoClone;

const onSubmit = vi.fn();

function Form({ clone }: { clone: RepoClone }) {
  const repo = useRef<HTMLInputElement>(null);
  return (
    <OverlayDialog title="New Run" onClose={vi.fn()} onSubmit={onSubmit}>
      <input type="checkbox" aria-label="Auto" />
      <input ref={repo} aria-label="Repo" />
      <RemoteRepoHint clone={clone} home="/home/bob" repoField={repo} />
      <textarea aria-label="Prompt" />
    </OverlayDialog>
  );
}

/** The form of New Run, « Clone into » being edited; `become` gives it what PDO now knows of the clone. */
function edit() {
  const { rerender } = render(<Form clone={clone} />);
  fireEvent.click(screen.getByTestId("remote-repo-change"));
  const folder = screen.getByTestId("remote-repo-path");
  expect(folder).toHaveFocus();
  return { folder, become: (next: RepoClone) => act(async () => rerender(<Form clone={next} />)) };
}

describe("RemoteRepoHint in New Run: the focus after « Clone into » (CORE-705)", () => {
  afterEach(() => {
    vi.useRealTimers();
    onSubmit.mockClear();
  });

  it("goes to the control the user leaves for, not to the first of the form", async () => {
    // Only the test runs the timers: none can fire while the focus is on the page.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const { folder } = edit();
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
    const { folder } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key }));
    expect(screen.queryByTestId("remote-repo-path")).toBeNull();
    expect(screen.getByTestId("remote-repo-change")).toHaveFocus();
  });

  it.each(["Enter", "Escape"])("goes to the Repo field on %s, « change » gone with a repository already cloned", async (key) => {
    const { folder, become } = edit();
    await become(cloned);
    expect(folder).toHaveFocus();
    await act(async () => void fireEvent.keyDown(folder, { key }));
    expect(screen.getByTestId("remote-repo-hint")).toHaveTextContent("Already cloned");
    expect(screen.getByLabelText("Repo")).toHaveFocus();
  });

  it("goes to the Repo field when « change » goes with the focus on it", async () => {
    const { folder, become } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key: "Escape" }));
    expect(screen.getByTestId("remote-repo-change")).toHaveFocus();
    await become(cloned);
    expect(screen.queryByTestId("remote-repo-change")).toBeNull();
    expect(screen.getByLabelText("Repo")).toHaveFocus();
  });

  it("stays on the control the user went to when « change » goes", async () => {
    const { folder, become } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key: "Escape" }));
    act(() => screen.getByLabelText("Prompt").focus());
    await become(cloned);
    expect(screen.getByLabelText("Prompt")).toHaveFocus();
  });

  it.each([{ ctrlKey: true }, { metaKey: true }])("submits the form on Enter with %o, then goes to the Repo field as the clone starts", async (mod) => {
    const { folder, become } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key: "Enter", ...mod }));
    expect(onSubmit).toHaveBeenCalledTimes(1);
    await become(running);
    expect(screen.getByTestId("remote-repo-progress")).toBeInTheDocument();
    expect(screen.getByLabelText("Repo")).toHaveFocus();
  });

  it("takes no focus back when the clone launched on Ctrl+Enter ends without a clone", async () => {
    const { folder, become } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key: "Enter", ctrlKey: true }));
    await become(running);
    act(() => screen.getByLabelText("Prompt").focus());
    await become({ ...clone, cloneError: "No repository answers" } as RepoClone);
    expect(screen.queryByTestId("remote-repo-path")).toBeNull();
    expect(screen.getByLabelText("Prompt")).toHaveFocus();
  });

  it.each(["Enter", "Escape"])("%s alone submits nothing", async (key) => {
    const { folder } = edit();
    await act(async () => void fireEvent.keyDown(folder, { key }));
    expect(onSubmit).not.toHaveBeenCalled();
  });
});
