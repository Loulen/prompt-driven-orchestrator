// The windows over the page: how they take and give back the focus, what closes them, and a
// confirmation that waits for its action. `Modal` is a native dialog, `OverlayDialog` a drawn one.
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, later, settle, Status } from "../../../test/daemon";
import { clickBackdrop } from "../../../test/clickBackdrop";
import { seen } from "../../../test/seen";
import { request } from "../../http/client";
import { resetOperations, useOperationsStore } from "../../http/operations";
import ConfirmDeleteModal from "../ConfirmDeleteModal";
import OverlayDialog from "../OverlayDialog";
import { resetToasts, useToasts } from "../toast";
import { useBackdropDismiss } from "./backdropDismiss";
import { keepTabInside } from "./focusTrap";
import { ConfirmDialog, type ConfirmDialogProps, Modal, Select } from "./index";

let daemon: ReturnType<typeof fakeDaemon>;
beforeEach(() => {
  daemon = fakeDaemon();
});
afterEach(() => {
  cleanup();
  resetOperations();
  resetToasts();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const field = (name: string) => screen.getByLabelText(name);
const button = (name: string) => screen.getByRole("button", { name });
const key = (el: Element, name: string, more: object = {}) => fireEvent.keyDown(el, { key: name, ...more });
/** Press, release and click, each on its own element. */
const pointer = (down: Element | null, up: Element, on: Element) => {
  if (down) {
    fireEvent.pointerDown(down);
    fireEvent.mouseDown(down);
  }
  fireEvent.pointerUp(up);
  fireEvent.click(on);
};

it("what closes a window and what sends it: Escape, its cross, a whole click on the backdrop, Ctrl+Enter, and nothing that comes near", () => {
  const log: string[] = [];
  const inside = (
    <>
      <input aria-label="Name" data-autofocus="" />
      <Select label="Branch" value="main" options={[{ value: "main", label: "main" }]} onChange={() => {}} />
    </>
  );
  const on = { onClose: () => log.push("closed"), onSubmit: () => log.push("sent") };
  const list = () => screen.queryByRole("listbox");
  /** The Escape that closes a list inside, then the `cancel` a browser sends the dialog for the same key. */
  const listThenCancel = (dialog: HTMLElement) => {
    fireEvent.click(button("Branch"));
    expect(list()).not.toBeNull();
    key(button("Branch"), "Escape");
    expect(list()).toBeNull();
    fireEvent(dialog, new Event("cancel", { cancelable: true }));
  };
  const gestures: [string, (dialog: HTMLElement, backdrop: HTMLElement) => unknown, string][] = [
    ["Escape in a field", () => key(field("Name"), "Escape"), "closed"],
    ["Escape for a list inside", listThenCancel, ""],
    ["its cross", () => fireEvent.click(button("Close")), "closed"],
    ["a press and a release on the backdrop", (_, back) => pointer(back, back, back), "closed"],
    ["a selection released on the backdrop", (_, back) => pointer(field("Name"), back, back), ""],
    ["a click with no press", (_, back) => fireEvent.click(back), ""],
    ["a press inside, after one on the backdrop that went astray", (_, back) => (fireEvent.pointerDown(back), fireEvent.pointerUp(document.body), pointer(field("Name"), back, back)), ""],
    ["Ctrl+Enter", () => key(field("Name"), "Enter", { ctrlKey: true }), "sent"],
    ["Cmd+Enter", () => key(field("Name"), "Enter", { metaKey: true }), "sent"],
    ["Ctrl+Shift+Enter, which expands", () => key(field("Name"), "Enter", { ctrlKey: true, shiftKey: true }), ""],
    ["Enter alone", () => key(field("Name"), "Enter"), ""],
    ["Ctrl+V, to paste", () => key(field("Name"), "v", { ctrlKey: true }), ""],
  ];
  const run = (more: typeof gestures = []) => {
    const dialog = screen.getByRole("dialog", { name: "New Run" });
    const backdrop = dialog.tagName === "DIALOG" ? dialog : dialog.parentElement!;
    return [...gestures, ...more].map(([name, gesture]) => {
      log.length = 0;
      gesture(dialog, backdrop);
      vi.runAllTimers();
      return [name, log.join()];
    });
  };
  const cancel: typeof gestures = [
    // The browser never closes it by itself: what the event would do is refused.
    ["the back gesture of a phone", (dialog) => fireEvent(dialog, new Event("cancel", { cancelable: true })) && log.push("closed by the browser"), "closed"],
    ["a press on the backdrop released inside", (_, back) => pointer(back, field("Name"), back), ""],
    // The browser aims the key at the page behind, and still tells the dialog.
    ["Escape with the keyboard on the page behind", (dialog) => (key(document.body, "Escape"), fireEvent(dialog, new Event("cancel", { cancelable: true }))), "closed"],
  ];
  const lines = (all: typeof gestures, but: Record<string, string> = {}) => all.map(([name, , what]) => [name, but[name] ?? what]);

  render(<Modal title="New Run" {...on}>{inside}</Modal>);
  expect(document.activeElement).toBe(field("Name"));
  expect(run(cancel)).toEqual(lines([...gestures, ...cancel]));
  cleanup();

  // The drawn window closes on the press itself.
  render(<OverlayDialog title="New Run" {...on}>{inside}</OverlayDialog>);
  expect(screen.getByRole("dialog").querySelector(":scope > .d-frame > .d-frame__head")).not.toBeNull();
  expect(document.activeElement).toBe(field("Name"));
  expect(run()).toEqual(lines(gestures));
  // The Escape that closes it stops there: the page that holds it stays.
  const heard: string[] = [];
  const listen = (event: KeyboardEvent) => void heard.push(event.key);
  window.addEventListener("keydown", listen);
  key(field("Name"), "a");
  key(field("Name"), "Escape");
  window.removeEventListener("keydown", listen);
  expect(heard).toEqual(["a"]);
  cleanup();

  // At work, its cross says why; a window that must be answered has no cross. Both still send.
  const deaf = Object.fromEntries([...gestures, ...cancel].filter(([, , what]) => what === "closed").map(([name]) => [name, ""]));
  render(<Modal title="New Run" locked="Wait for the outcome" {...on}>{inside}</Modal>);
  expect(button("Close")).toHaveAttribute("aria-disabled", "true");
  expect(run(cancel)).toEqual(lines([...gestures, ...cancel], deaf));
  cleanup();
  render(<Modal title={<b>New Run</b>} titleText="New Run" dismissable={false} {...on}>{inside}</Modal>);
  expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  gestures.splice(2, 1);
  expect(run(cancel)).toEqual(lines([...gestures, ...cancel], deaf));
});

it("a window drawn inside something clickable keeps its clicks to itself, those inside it and those that close it", () => {
  const row = vi.fn();
  const close = vi.fn();
  function Drawn() {
    return (
      <div data-testid="backdrop" {...useBackdropDismiss(close, true, { stopPropagation: true })}>
        <p>text</p>
      </div>
    );
  }
  // Without a word on it, it closes too.
  const Plain = () => <div data-testid="plain" {...useBackdropDismiss(close)} />;
  render(
    <div onClick={row}>
      <Drawn />
      <Plain />
    </div>,
  );
  fireEvent.click(screen.getByText("text"));
  expect([close.mock.calls.length, row.mock.calls.length]).toEqual([0, 0]);
  clickBackdrop(screen.getByTestId("backdrop"));
  expect([close.mock.calls.length, row.mock.calls.length]).toEqual([1, 0]);
  clickBackdrop(screen.getByTestId("plain"));
  expect(close).toHaveBeenCalledTimes(2);
});

it("a window puts the focus where there is something to do, and takes it back when that goes away, not when the user moved it", async () => {
  type Fields = { name?: "on" | "off"; other?: boolean; more?: boolean };
  const Form = ({ name, other, more }: Fields) => (
    <OverlayDialog title="New Run" onClose={() => {}}>
      {more && <p>loaded</p>}
      {name && <input aria-label="Name" data-autofocus="" disabled={name === "off"} />}
      {other && <input aria-label="Other" />}
    </OverlayDialog>
  );
  const where = () => document.activeElement?.getAttribute("aria-label");
  const steps: [string, Fields, string][] = [
    ["opens on the field to fill", { name: "on", other: true }, "Name"],
    ["the field is switched off", { name: "off", other: true }, "Other"],
    ["it is back, the user is elsewhere", { name: "on", other: true, more: true }, "Other"],
    ["the field the user was in goes away", { name: "on", more: true }, "Name"],
    ["nothing is left", {}, "New Run"],
  ];
  const { rerender } = render(<Form {...steps[0][1]} />);
  const got = [];
  for (const [name, fields] of steps) {
    rerender(<Form {...fields} />);
    await settle();
    got.push([name, where()]);
  }
  expect(got).toEqual(steps.map(([name, , at]) => [name, at]));
  cleanup();
  render(<Form name="off" other />);
  expect(where()).toBe("Other");
  cleanup();
  render(<Modal title="Token" onClose={() => {}}>text</Modal>);
  expect(where()).toBe("Token");
});

it("Tab goes round inside a window, brings a lost focus back in, and is left alone in a list drawn outside of it", () => {
  // jsdom lays nothing out: here every element is drawn, but the one marked `hidden`.
  const drawn = vi.fn(function (this: HTMLElement) {
    return this.hidden ? null : this.parentElement;
  });
  Object.defineProperty(HTMLElement.prototype, "offsetParent", { configurable: true, get: drawn });
  try {
    render(
      <>
        <button type="button">Page</button>
        <div className="d-pop">
          <button type="button">In a list</button>
        </div>
        <OverlayDialog title="New Run" onClose={() => {}} actions={<><button type="button">Run</button><button type="button" hidden>Hidden</button></>}>
          <input aria-label="Name" />
          <button type="button" disabled>
            Off
          </button>
        </OverlayDialog>
      </>,
    );
    const dialog = screen.getByRole("dialog");
    const at = () => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent;
    const from = (el: HTMLElement, shiftKey = false) => {
      act(() => el.focus());
      const left = key(dialog, "Tab", { shiftKey });
      return left ? "the browser's own" : at();
    };
    const first = dialog.querySelector<HTMLElement>("button")!;
    expect({
      "the last one": from(button("Run")),
      "the first one": from(first),
      "the first one, back": from(first, true),
      "the window itself, back": from(dialog, true),
      "one in the middle": from(field("Name")),
      "one in the middle, back": from(field("Name"), true),
      "the page": from(button("Page")),
      "the page, back": from(button("Page"), true),
      "a list": from(button("In a list")),
    }).toEqual({
      "the last one": first.getAttribute("aria-label"),
      "the first one": "the browser's own",
      "the first one, back": "Run",
      "the window itself, back": "Run",
      "one in the middle": "the browser's own",
      "one in the middle, back": "the browser's own",
      "the page": first.getAttribute("aria-label"),
      "the page, back": "Run",
      "a list": "the browser's own",
    });
    // Between two controls, it says so to its caller too.
    act(() => field("Name").focus());
    const said = [keepTabInside(new KeyboardEvent("keydown", { key: "Tab" }), dialog)];
    act(() => button("Run").focus());
    said.push(keepTabInside(new KeyboardEvent("keydown", { key: "Tab" }), dialog));
    expect(said).toEqual([false, true]);
    // Any other key is not its business, wherever the focus is.
    act(() => button("Page").focus());
    expect([keepTabInside(new KeyboardEvent("keydown", { key: "a" }), dialog), at()]).toEqual([false, "Page"]);
    // Nor is a Tab from a list drawn over it: the list hears it, and closes.
    act(() => button("In a list").focus());
    expect(keepTabInside(new KeyboardEvent("keydown", { key: "Tab" }), dialog)).toBe(false);
  } finally {
    delete (HTMLElement.prototype as { offsetParent?: unknown }).offsetParent;
  }
});

/** A confirmation on the page; its `onClose` takes it away, as every host does. */
function Asked(props: Partial<ConfirmDialogProps>) {
  const [open, setOpen] = useState(true);
  if (!open) return <p>closed</p>;
  return (
    <ConfirmDialog
      title="Archive this run?"
      consequence="Removes its worktrees"
      target="20261120-111128-abc1234"
      actionLabel="Archive"
      pendingLabel="Archiving…"
      danger
      onConfirm={() => {}}
      {...props}
      onClose={() => (props.onClose?.(), setOpen(false))}
    />
  );
}
const archive = () => request("POST", "/runs/r1/commands", { label: "Archiving run", responseMode: "void", body: {} });
const working = () => useOperationsStore.getState().operations.map((o) => o.label);
const toasts = () => useToasts.getState().toasts.map(({ kind, title, message }) => ({ kind, title, message }));
/** The confirmation under its title bar. */
const says = () => ["body", "foot"].flatMap((part) => seen(screen.getByRole("dialog").querySelector(`:scope > .d-frame > .d-frame__${part}`)!));

it("a confirmation waits for its action, locked, keeps a refusal on screen, and closes when it is done", async () => {
  const refusal = later(new Status(409, { error: "2 child runs are still live" }));
  daemon.on("POST /runs/r1/commands", refusal.answer);
  const onClose = vi.fn();
  render(
    <Asked onConfirm={archive} onClose={onClose}>
      <input type="checkbox" aria-label="Also the copy" />
    </Asked>,
  );
  const dialog = screen.getByRole("dialog", { name: "Archive this run?" });
  expect(document.activeElement).toBe(button("Archive"));
  expect(says()).toEqual(["Removes its worktrees", "20261120-111128-abc1234 {Also the copy}", "[Cancel] [Archive]"]);
  expect(dialog.querySelector("code")!.textContent).toBe("20261120-111128-abc1234");
  fireEvent.click(button("Archive"));
  expect([says(), working()]).toEqual([["Removes its worktrees", "20261120-111128-abc1234 {Also the copy}", "[off Cancel] [off <loader-circle>Archiving…]"], ["Archiving run"]]);
  expect(field("Also the copy")).toBeDisabled();
  // Nothing closes it, nothing sends it twice.
  key(dialog, "Escape");
  clickBackdrop(dialog);
  for (const name of ["Cancel", "Close", "Archiving…"]) fireEvent.click(button(name));
  key(screen.getByText("Removes its worktrees"), "Enter");
  key(dialog, "Enter", { ctrlKey: true });
  await settle(3000);
  expect([onClose.mock.calls.length, daemon.asked(/commands/).length]).toEqual([0, 1]);

  refusal.release();
  await settle();
  // Said in the window, so not in a toast as well.
  expect([says(), working(), toasts()]).toEqual([
    [
      "<circle-x> Archiving failed 2 child runs are still live",
      "Removes its worktrees",
      "20261120-111128-abc1234 {Also the copy}",
      "[Cancel] [Retry]",
    ],
    [],
    [],
  ]);
  expect(within(dialog).getByRole("alert")).toHaveTextContent("Archiving failed");
  expect(field("Also the copy")).toBeEnabled();
  daemon.on("POST /runs/r1/commands", {});
  fireEvent.click(button("Retry"));
  await settle();
  expect([onClose.mock.calls.length, daemon.asked(/commands/).length, screen.queryByRole("dialog"), toasts()]).toEqual([1, 2, null, []]);
});

it("a confirmation says a failure in the daemon's words, short beside its title, long under it", async () => {
  const long = "worktree is locked by another git process, started at 14:05 on this machine";
  const failures: [string, unknown, string[]][] = [
    ["the daemon's sentence", new Error("2 runs use this pipeline"), ["text", "2 runs use this pipeline"]],
    ["a long one", new Error(long), ["detail", long]],
    ["a status alone, not the client's sentence", new Error("DELETE /triggers/t1 failed: 502"), ["text", "502"]],
    ["the same after a label", new Error("Archiving run failed: 503"), ["text", "503"]],
    ["a sentence after the client's", new Error("POST /runs failed: no disk left"), ["text", "no disk left"]],
    ["the daemon's own « failed: »", new Error("git worktree remove failed: it is locked"), ["text", "git worktree remove failed: it is locked"]],
    ["a text", "refused", ["text", "refused"]],
    ["nothing to read", { code: 1 }, ["text", "The action did not go through."]],
  ];
  const got = [];
  for (const [name, error] of failures) {
    const { unmount } = render(<Asked onConfirm={() => Promise.reject(error)} />);
    fireEvent.click(button("Archive"));
    await settle();
    const alert = screen.getByRole("alert");
    got.push([name, [alert.dataset.detail ? "detail" : "text", [...alert.querySelectorAll(":scope > span")].map((s) => s.textContent).join()]]);
    // A failure lets go of the window.
    key(screen.getByRole("dialog"), "Escape");
    expect(screen.getByText("closed")).toBeInTheDocument();
    unmount();
  }
  expect(got).toEqual(failures.map(([name, , said]) => [name, said]));
  // In its caller's words when it has some.
  render(<Asked failedTitle="Still there" retryLabel="Try again" cancelLabel="Keep it" pendingLabel={undefined} onConfirm={() => Promise.reject(new Error("no"))} />);
  fireEvent.click(button("Archive"));
  expect(says().at(-1)).toBe("[off Keep it] [off <loader-circle>Archive…]");
  await settle();
  expect(says()).toEqual(["<circle-x> Still there no", "Removes its worktrees", "20261120-111128-abc1234", "[Keep it] [Try again]"]);
});

it("a confirmation goes by Enter from a field but not from a text, once it may be given; its caller closes what hands back nothing", async () => {
  const onConfirm = vi.fn();
  const fields = (
    <>
      <input aria-label="Run id" />
      <textarea aria-label="Why" />
    </>
  );
  const { rerender } = render(<Asked onConfirm={onConfirm} confirmDisabled>{fields}</Asked>);
  const all = () => {
    onConfirm.mockClear();
    const tried: Record<string, () => unknown> = {
      click: () => fireEvent.click(button("Archive")),
      "Enter in a field": () => key(field("Run id"), "Enter"),
      "Enter in a text": () => key(field("Why"), "Enter"),
      "Ctrl+Enter in a text": () => key(field("Why"), "Enter", { ctrlKey: true }),
    };
    return Object.fromEntries(Object.entries(tried).map(([name, gesture]) => (onConfirm.mockClear(), gesture(), [name, onConfirm.mock.calls.length])));
  };
  expect(all()).toEqual({ click: 0, "Enter in a field": 0, "Enter in a text": 0, "Ctrl+Enter in a text": 0 });
  rerender(<Asked onConfirm={onConfirm}>{fields}</Asked>);
  expect(all()).toEqual({ click: 1, "Enter in a field": 1, "Enter in a text": 0, "Ctrl+Enter in a text": 1 });
  // Neither closed nor locked.
  expect([says().at(-1), button("Archive").dataset.pending]).toEqual(["[Cancel] [Archive]", undefined]);
  fireEvent.click(button("Cancel"));
  expect(screen.getByText("closed")).toBeInTheDocument();
});

it("a confirmation that closes at once leaves its action to the page, and tells a failure once, in a toast", async () => {
  const boom = () => {
    throw new Error("boom");
  };
  const failed = (message: string) => [{ kind: "error", title: "Archiving failed", message }];
  const ends: [string, () => unknown, unknown[]][] = [
    ["done", () => Promise.resolve(), []],
    ["an action of its own", () => Promise.reject(new Error("worktree is locked")), failed("worktree is locked")],
    ["nothing handed back", () => undefined, []],
    ["it throws", boom, []],
  ];
  // React hands a handler's error to the window: it is the test's here.
  const swallow = (e: ErrorEvent) => e.preventDefault();
  window.addEventListener("error", swallow);
  for (const [name, outcome, told] of ends) {
    const onConfirm = vi.fn(outcome as () => Promise<unknown>);
    const { unmount } = render(<Asked closeOnConfirm onConfirm={onConfirm} />);
    const confirm = button("Archive");
    act(() => {
      confirm.click();
      confirm.click();
    });
    expect([name, onConfirm.mock.calls.length, screen.queryByRole("dialog")]).toEqual([name, 1, null]);
    await settle();
    expect([name, toasts()]).toEqual([name, told]);
    resetToasts();
    unmount();
  }
  window.removeEventListener("error", swallow);

  // The daemon's refusal: its own toast, and no second one.
  const refusal = later(new Status(409, { error: "2 child runs are still live" }));
  daemon.on("POST /runs/r1/commands", refusal.answer);
  render(<Asked closeOnConfirm onConfirm={archive} />);
  fireEvent.click(button("Archive"));
  expect([screen.queryByRole("dialog"), working()]).toEqual([null, ["Archiving run"]]);
  refusal.release();
  await settle();
  expect([working(), toasts()]).toEqual([[], [{ kind: "error", title: "Archiving run failed", message: "2 child runs are still live" }]]);
});

it("deleting: the thing by its name, what goes with it, and the copy only when it is ticked", async () => {
  const onConfirm = vi.fn();
  const onClose = vi.fn();
  const base = { open: true, name: "my-pipeline", onConfirm, onClose };
  const { rerender } = render(<ConfirmDeleteModal {...base} open={false} />);
  expect(screen.queryByRole("dialog")).toBeNull();
  rerender(<ConfirmDeleteModal {...base} />);
  expect([screen.getByRole("dialog").getAttribute("aria-label"), says()]).toEqual(["Delete this pipeline?", ["Removes its YAML and prompts", "my-pipeline", "[Cancel] [Delete]"]]);
  expect(seen(screen.getByRole("dialog").querySelector("header")!)).toEqual(["Delete this pipeline?", "[100%] [<maximize2> Expand] [<x> Close]"]);
  rerender(<ConfirmDeleteModal {...base} kind="library" detail="Custom warning text." cascadeLabel="Also remove the Library copy" />);
  expect([screen.getByRole("dialog").getAttribute("aria-label"), says()]).toEqual(["Delete this library?", ["Custom warning text.", "my-pipeline", "{}Also remove the Library copy", "[Cancel] [Delete]"]]);
  fireEvent.click(button("Delete"));
  fireEvent.click(screen.getByLabelText("Also remove the Library copy"));
  key(screen.getByText("my-pipeline"), "Enter");
  expect([onConfirm.mock.calls, onClose.mock.calls]).toEqual([[[false], [true]], []]);
  onConfirm.mockReturnValue(Promise.reject(new Error("2 runs use this pipeline")));
  fireEvent.click(button("Delete"));
  expect(button("Deleting…")).toHaveAttribute("aria-busy", "true");
  await settle();
  expect(screen.getByRole("alert")).toHaveTextContent("Deleting failed2 runs use this pipeline");
  fireEvent.click(button("Cancel"));
  expect(onClose).toHaveBeenCalledOnce();
});
