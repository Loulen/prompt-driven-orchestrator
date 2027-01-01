import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import ConfirmDeleteModal from "./ConfirmDeleteModal";
import RowMenu, { RowMenuItem } from "./RowMenu";

afterEach(cleanup);

/** A row as the lists make them: a verb, a dialog, a slow dialog, and a Rename that turns the name into an input. */
function Row({ onRenameBlur = () => {}, rename = "autofocus" }: { onRenameBlur?: () => void; rename?: "autofocus" | "later" }) {
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  return (
    <>
      {renaming ? <input aria-label="Name" autoFocus={rename === "autofocus"} onBlur={onRenameBlur} /> : <span>row</span>}
      <RowMenu label="More actions for row" testId="menu">
        <RowMenuItem
          onClick={() => {
            setRenaming(true);
            // The Runs list focuses its input a task later.
            if (rename === "later") setTimeout(() => screen.getByLabelText("Name").focus(), 0);
          }}
        >
          Rename
        </RowMenuItem>
        <RowMenuItem onClick={() => {}}>Copy</RowMenuItem>
        <RowMenuItem onClick={() => setDeleting(true)}>Delete</RowMenuItem>
        <RowMenuItem onClick={() => void Promise.resolve().then(() => setDeleting(true))}>Delete later</RowMenuItem>
      </RowMenu>
      <ConfirmDeleteModal open={deleting} name="row" onClose={() => setDeleting(false)} onConfirm={() => {}} />
    </>
  );
}

const trigger = () => screen.getByTestId("menu");

/** Opens the menu with the keyboard alone. */
async function openByKeyboard() {
  const user = userEvent.setup();
  trigger().focus();
  await user.keyboard("{Enter}");
  await waitFor(() => expect(screen.getByTestId("menu-content")).toContainElement(document.activeElement as HTMLElement));
  return user;
}

const closed = () => waitFor(() => expect(screen.queryByTestId("menu-content")).toBeNull());

/** Lets what closing the menu still does later (its exit, its focus return) happen. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 50));

describe("RowMenu gives the focus back to its button", () => {
  it("after Escape", async () => {
    render(<Row />);
    const user = await openByKeyboard();
    await user.keyboard("{Escape}");
    await closed();
    expect(trigger()).toHaveFocus();
  });

  it("after an entry that opens nothing, picked by keyboard without opening the menu again", async () => {
    render(<Row />);
    const user = await openByKeyboard();
    screen.getByRole("menuitem", { name: "Copy" }).focus();
    await user.keyboard("{Enter}");
    await closed();
    await settled();
    expect(trigger()).toHaveFocus();
    expect(screen.queryByTestId("menu-content")).toBeNull();
  });

  // The click drops the focus to the page while the menu fades out, which jsdom does not play.
  it("after a click outside", async () => {
    let fadedOut = () => {};
    const finished = new Promise<void>((resolve) => (fadedOut = resolve));
    Element.prototype.getAnimations = () => [{ finished } as unknown as Animation];
    try {
      render(<Row />);
      const user = await openByKeyboard();
      await user.click(document.body);
      await settled();
      expect(document.body).toHaveFocus();
      fadedOut();
      await closed();
      await settled();
      expect(trigger()).toHaveFocus();
    } finally {
      delete (Element.prototype as Partial<Element>).getAnimations;
    }
  });

  it.each(["Delete", "Delete later"])("once the dialog opened by « %s » is cancelled", async (entry) => {
    render(<Row />);
    const user = await openByKeyboard();
    await user.click(screen.getByRole("menuitem", { name: entry }));
    const cancel = await screen.findByRole("button", { name: "Cancel" });
    await closed();
    await settled();
    // The dialog keeps the focus it took.
    expect(screen.getByRole("dialog")).toContainElement(document.activeElement as HTMLElement);
    await user.click(cancel);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(trigger()).toHaveFocus();
  });
});

describe("RowMenu leaves the focus", () => {
  it.each(["autofocus", "later"] as const)("in the input of Rename (%s), which never blurs", async (rename) => {
    const onRenameBlur = vi.fn();
    render(<Row rename={rename} onRenameBlur={onRenameBlur} />);
    const user = await openByKeyboard();
    await user.click(screen.getByRole("menuitem", { name: "Rename" }));
    await closed();
    await settled();
    expect(screen.getByLabelText("Name")).toHaveFocus();
    expect(onRenameBlur).not.toHaveBeenCalled();
  });
});

// CORE-773: what the row does with the keyboard stays off it, the shortcuts pass.
describe("the keys pressed on the « ⋯ » button", () => {
  /** The app's shortcuts listen on `window`. */
  const heard = vi.fn();
  beforeEach(() => {
    heard.mockClear();
    window.addEventListener("keydown", heard);
    return () => window.removeEventListener("keydown", heard);
  });

  it.each(["/", "["])("lets the shortcut %s pass", (key) => {
    render(<Row />);
    fireEvent.keyDown(trigger(), { key });
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it.each(["Enter", " ", "F2", "ArrowLeft", "ArrowRight"])("keeps « %s », a key of the row", (key) => {
    render(<Row />);
    fireEvent.keyDown(trigger(), { key });
    expect(heard).not.toHaveBeenCalled();
  });

  it("keeps every key pressed in the open menu", async () => {
    render(<Row />);
    await openByKeyboard();
    heard.mockClear();
    fireEvent.keyDown(screen.getByTestId("menu-content"), { key: "k", ctrlKey: true });
    fireEvent.keyDown(screen.getByTestId("menu-content"), { key: "/" });
    expect(heard).not.toHaveBeenCalled();
  });
});

it("lets the app's shortcuts through from its button", async () => {
  const onKey = vi.fn();
  window.addEventListener("keydown", onKey);
  render(<Row />);
  trigger().focus();
  await userEvent.setup().keyboard("{Control>}k{/Control}");
  window.removeEventListener("keydown", onKey);
  expect(onKey).toHaveBeenCalledWith(expect.objectContaining({ key: "k", ctrlKey: true }));
});
