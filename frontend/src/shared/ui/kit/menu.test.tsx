/**
 * The submenus of the kit's Menu: pointing at an entry opens its submenu, a
 * click or a tap keeps it open, Enter and Space toggle it.
 */
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Button } from "./controls";
import { Menu } from "./menu";

const row = (name: string) => screen.getByRole("menuitem", { name });
const submenu = (name: string) => screen.queryByRole("menu", { name });

function expectOpen(name: string) {
  expect(row(name)).toHaveAttribute("aria-expanded", "true");
  expect(submenu(name)).toBeInTheDocument();
}

function expectClosed(name: string) {
  expect(row(name)).toHaveAttribute("aria-expanded", "false");
  expect(submenu(name)).toBeNull();
}

async function openMenu() {
  const user = userEvent.setup();
  const onLeaf = vi.fn();
  render(
    <Menu
      label="Actions"
      trigger={({ toggle }) => <Button onClick={toggle}>More</Button>}
      entries={[
        {
          label: "Alpha",
          submenu: [
            { label: "Leaf", onSelect: onLeaf },
            { label: "Nested", submenu: [{ label: "Deep" }] },
          ],
        },
        { label: "Beta", submenu: [{ label: "Beta leaf" }] },
        { label: "Plain" },
      ]}
    />,
  );
  await user.click(screen.getByRole("button", { name: "More" }));
  await waitFor(() => expect(row("Alpha")).toHaveFocus());
  return { user, onLeaf };
}

describe("Menu, an entry with a submenu", () => {
  it("stays open on a click after the hover that opened it, however many", async () => {
    const { user } = await openMenu();
    await user.hover(row("Alpha"));
    expectOpen("Alpha");
    await user.click(row("Alpha"));
    expectOpen("Alpha");
    await user.click(row("Alpha"));
    expectOpen("Alpha");
  });

  it("stays open on a click at the second level too", async () => {
    const { user } = await openMenu();
    await user.hover(row("Alpha"));
    await user.hover(row("Nested"));
    expectOpen("Nested");
    await user.click(row("Nested"));
    expectOpen("Alpha");
    expectOpen("Nested");
  });

  it("opens on a mouse click that no hover preceded", async () => {
    await openMenu();
    fireEvent.click(row("Alpha"), { detail: 1 });
    expectOpen("Alpha");
  });

  it("opens on a tap and stays open once the finger is up", async () => {
    const { user } = await openMenu();
    await user.pointer({ keys: "[TouchA>]", target: row("Alpha") });
    expectOpen("Alpha");
    await user.pointer({ keys: "[/TouchA]", target: row("Alpha") });
    expectOpen("Alpha");
  });

  it("closes when the pointer goes to another entry, even after a click", async () => {
    const { user } = await openMenu();
    await user.hover(row("Alpha"));
    await user.click(row("Alpha"));
    await user.hover(row("Beta"));
    expectClosed("Alpha");
    expectOpen("Beta");
    await user.hover(row("Plain"));
    expectClosed("Beta");
  });

  it("closes alone on Escape, with the whole menu on a click outside", async () => {
    const { user } = await openMenu();
    await user.hover(row("Alpha"));
    await user.click(row("Alpha"));
    expectOpen("Alpha");
    await user.keyboard("{Escape}");
    expectClosed("Alpha");
    expect(submenu("Actions")).toBeInTheDocument();
    await user.hover(row("Beta"));
    await user.click(row("Beta"));
    expectOpen("Beta");
    await user.click(document.body);
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it.each([
    ["Enter", "{Enter}"],
    ["Space", " "],
  ])("toggles on %s and keeps the focus on the entry", async (_name, key) => {
    const { user } = await openMenu();
    await user.keyboard(key);
    expectOpen("Alpha");
    expect(row("Alpha")).toHaveFocus();
    await user.keyboard(key);
    expectClosed("Alpha");
    expect(row("Alpha")).toHaveFocus();
  });

  it("opens and enters on ArrowRight, closes and returns on ArrowLeft", async () => {
    const { user } = await openMenu();
    await user.keyboard("{ArrowRight}");
    await waitFor(() => expect(row("Leaf")).toHaveFocus());
    await user.keyboard("{ArrowLeft}");
    expectClosed("Alpha");
    expect(row("Alpha")).toHaveFocus();
  });

  it("picks an entry of the submenu once and closes the menu", async () => {
    const { user, onLeaf } = await openMenu();
    await user.hover(row("Alpha"));
    await user.click(row("Alpha"));
    await user.click(row("Leaf"));
    expect(onLeaf).toHaveBeenCalledOnce();
    expect(screen.queryByRole("menu")).toBeNull();
  });
});
