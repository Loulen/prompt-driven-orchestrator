/** The keyboard on the « ⋯ » menu of a list row (CORE-773): its keys, and the focus once it closes. */
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import RowMenu, { RowMenuItem } from "./RowMenu";

/** The app's shortcuts listen on `window`. */
const heard = vi.fn((e: KeyboardEvent) => e.key);
beforeEach(() => {
  heard.mockClear();
  window.addEventListener("keydown", heard);
});
afterEach(() => window.removeEventListener("keydown", heard));

const chosen = vi.fn();
function mount() {
  render(
    <RowMenu label="More actions for a" testId="menu">
      <RowMenuItem onClick={chosen}>Copy id</RowMenuItem>
    </RowMenu>,
  );
  return screen.getByRole("button", { name: "More actions for a" });
}

async function openWithKeyboard(button: HTMLElement) {
  act(() => button.focus());
  await userEvent.keyboard("{Enter}");
  const menu = await screen.findByTestId("menu-content");
  await waitFor(() => expect(menu.contains(document.activeElement)).toBe(true));
  return menu;
}

const closed = () => waitFor(() => expect(screen.queryByTestId("menu-content")).toBeNull());

describe("the keys pressed on the « ⋯ » button", () => {
  it.each([{ key: "k", ctrlKey: true }, { key: "/" }, { key: "[" }])("lets the shortcut $key pass", (init) => {
    fireEvent.keyDown(mount(), init);
    expect(heard).toHaveBeenCalledTimes(1);
  });

  it.each(["Enter", " ", "F2", "ArrowLeft", "ArrowRight"])("keeps « %s », a key of the row", (key) => {
    fireEvent.keyDown(mount(), { key });
    expect(heard).not.toHaveBeenCalled();
  });

  it("keeps every key pressed in the open menu", async () => {
    const menu = await openWithKeyboard(mount());
    heard.mockClear();
    fireEvent.keyDown(menu, { key: "k", ctrlKey: true });
    fireEvent.keyDown(menu, { key: "/" });
    expect(heard).not.toHaveBeenCalled();
  });
});

describe("the focus once the menu closes", () => {
  it("goes back to the « ⋯ » button on Escape", async () => {
    const button = mount();
    await openWithKeyboard(button);
    // The hover bar hides once the menu is closed and the focus is off the row
    // (`leftList.css`): the button takes the focus only while the menu is open.
    // jsdom focuses a hidden element, so the test makes the button refuse.
    const focus = button.focus.bind(button);
    vi.spyOn(button, "focus").mockImplementation((options) => {
      if (button.hasAttribute("data-popup-open")) focus(options);
    });
    await userEvent.keyboard("{Escape}");
    await closed();
    expect(button).toHaveFocus();
  });

  it("is left to the entry chosen", async () => {
    const button = mount();
    const focus = vi.spyOn(button, "focus");
    await openWithKeyboard(button);
    focus.mockClear();
    await userEvent.keyboard("{Enter}");
    await closed();
    expect(chosen).toHaveBeenCalledTimes(1);
    expect(focus).not.toHaveBeenCalled();
  });
});
