/** CORE-773: the keys pressed on the controls of an extension's row. */
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { listing } from "../testing";
import ListRow from "./ListRow";

/** The app's shortcuts listen on `window`. */
const heard = vi.fn();
beforeEach(() => {
  heard.mockClear();
  window.addEventListener("keydown", heard);
});
afterEach(() => window.removeEventListener("keydown", heard));

function mount() {
  const on = { onSelect: vi.fn(), onInstall: vi.fn(), onDismiss: vi.fn() };
  render(
    <ListRow
      listing={listing({ id: "demo" })}
      selected={false}
      onUpdate={vi.fn()}
      changing={null}
      failure={{ reason: "1.2.0 was kept" } as React.ComponentProps<typeof ListRow>["failure"]}
      hasSettingsPage={false}
      onOpenSettings={vi.fn()}
      {...on}
    />,
  );
  return on;
}

it.each([
  ["Install", "onInstall"],
  ["Dismiss", "onDismiss"],
] as const)("%s lets the shortcuts pass, and Enter and Space act without selecting the row", async (name, act) => {
  const on = mount();
  const button = screen.getByRole("button", { name });
  fireEvent.keyDown(button, { key: "k", ctrlKey: true });
  expect(heard).toHaveBeenCalledTimes(1);
  button.focus();
  await userEvent.keyboard("{Enter}");
  await userEvent.keyboard(" ");
  expect(on[act]).toHaveBeenCalledTimes(2);
  expect(on.onSelect).not.toHaveBeenCalled();
});
