import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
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
      <input aria-label="Search" />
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

describe("RowMenu leaves the focus where the user put it", () => {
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

  it("in a field clicked while the menu is open", async () => {
    render(<Row />);
    const user = await openByKeyboard();
    await user.click(screen.getByLabelText("Search"));
    await closed();
    await settled();
    expect(screen.getByLabelText("Search")).toHaveFocus();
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
