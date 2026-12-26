// The bubble every control shares: when it opens, when it must not, and the name it gives a control.
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Bell, Trash2 } from "lucide-react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settle } from "../../../test/daemon";
import OverlayDialog from "../OverlayDialog";
import { Tooltip as NamingTooltip } from "../tooltip";
import { IconButton, Menu, Modal, TextTooltip, Tooltip } from "./index";

/** Each test an hour later: the bubble remembers when the last one closed. */
let clock = Date.parse("2026-12-01T09:00:00Z");
beforeEach(() => {
  clock += 3_600_000;
  vi.useFakeTimers({ now: clock });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const bubble = () => screen.queryByRole("tooltip")?.textContent ?? null;
const button = (name: string) => screen.getByRole("button", { name });
const over = (el: Element) => {
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
};

it("opens 300 ms after the pointer moves on a control, at once on the next one, and leaves with the pointer, a press or Escape", async () => {
  const escapes = vi.fn();
  window.addEventListener("keydown", escapes);
  render(
    <>
      <IconButton icon={Bell} label="Refresh" kbd="R" />
      <IconButton icon={Trash2} label="Delete" description="Removes the file" />
      <IconButton icon={Bell} label="Stop" disabledReason="You can't stop this Run." />
      <Tooltip label="Never" disabled>
        <button type="button">Quiet</button>
      </Tooltip>
      <TextTooltip text={"3 files\nsrc/a.ts\nsrc/b.ts"}>
        <button type="button">Files</button>
      </TextTooltip>
      <TextTooltip text={undefined}>
        <button type="button">Nothing</button>
      </TextTooltip>
    </>,
  );
  const steps: [string, () => unknown, string | null][] = [
    ["a layout brings the control under a still pointer", () => (fireEvent.pointerEnter(button("Refresh")), settle(1000)), null],
    ["the pointer moves on it", () => (fireEvent.pointerMove(button("Refresh")), settle(299)), null],
    ["300 ms later", () => settle(1), "Refresh (R)"],
    ["it leaves", () => fireEvent.pointerLeave(button("Refresh")), null],
    ["the next control, at once", () => (over(button("Delete")), settle(0)), "DeleteRemoves the file"],
    ["a press", () => fireEvent.pointerDown(button("Delete")), null],
    ["the focus of that press", () => (fireEvent.focus(button("Delete")), settle(1000)), null],
    ["the pointer still over it, moving", () => (fireEvent.pointerMove(button("Delete")), settle(1000)), null],
    ["a press on a refused control says why at once", () => fireEvent.pointerDown(button("Stop")), "StopYou can't stop this Run."],
    ["Escape", () => fireEvent.keyDown(document.body, { key: "Escape" }), null],
    ["the keyboard's focus, once the Escape is old", async () => (await settle(1000), fireEvent.focus(button("Refresh")), await settle(299)), null],
    ["300 ms later", () => settle(1), "Refresh (R)"],
    ["the focus leaves", () => fireEvent.blur(button("Refresh")), null],
    ["a tooltip switched off", () => (over(button("Quiet")), settle(1000)), null],
    ["a text of several lines", () => (over(button("Files")), settle(1000)), "3 filessrc/a.ts\nsrc/b.ts"],
    ["no text at all", () => (fireEvent.pointerLeave(button("Files")), over(button("Nothing")), settle(1000)), null],
  ];
  const got: [string, string | null][] = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, bubble()]);
  }
  expect(got).toEqual(steps.map(([name, , said]) => [name, said]));
  // The Escape that closes a bubble closes nothing else.
  expect(escapes).not.toHaveBeenCalled();
  window.removeEventListener("keydown", escapes);
  // The extra line describes the control, for whoever hears it.
  over(button("Delete"));
  await settle(300);
  expect(button("Delete")).toHaveAttribute("aria-describedby", screen.getByRole("tooltip").id);
  expect(screen.getByRole("tooltip").querySelector(".d-tip__desc")!.textContent).toBe("Removes the file");
  // Any other key is for the page, and leaves the bubble.
  expect([fireEvent.keyDown(document.body, { key: "a" }), bubble()]).toEqual([true, "DeleteRemoves the file"]);
  cleanup();

  // Switched off while it shows, as when the menu under it opens.
  const bell = (disabled: boolean) => (
    <Tooltip label="Alerts" disabled={disabled}>
      <button type="button">Bell</button>
    </Tooltip>
  );
  const { rerender } = render(bell(false));
  over(button("Bell"));
  await settle(1000);
  const shown = bubble();
  rerender(bell(true));
  expect([shown, bubble()]).toEqual(["Alerts", null]);
});

it("stays shut on the focus a menu or a dialog gives back, and opens again for the keyboard", async () => {
  function Host({ dialog: Dialog }: { dialog: typeof Modal | typeof OverlayDialog }) {
    const [open, setOpen] = useState(false);
    return (
      <>
        <IconButton icon={Bell} label="New run" onClick={() => setOpen(true)} />
        {open && (
          <Dialog title="New Run" onClose={() => setOpen(false)}>
            <button type="button" onClick={() => setOpen(false)}>
              Launch
            </button>
          </Dialog>
        )}
      </>
    );
  }
  const menu = (
    <Menu
      label="Environment"
      entries={[{ label: "Deploy" }, { label: "Roll back" }]}
      trigger={({ toggle }) => <IconButton icon={Bell} label="New run" onClick={toggle} />}
    />
  );
  const key = (name: string) => () => fireEvent.keyDown(document.activeElement!, { key: name });
  const pick = (name: string) => () => {
    const item = screen.getByRole("menuitem", { name });
    fireEvent.pointerDown(item);
    fireEvent.click(item);
  };
  const enterPicks = () => {
    if (key("Enter")()) fireEvent.click(document.activeElement!);
  };
  const launch = () => fireEvent.click(button("Launch"));
  const closings: [string, React.ReactElement, () => unknown][] = [
    ["a menu, Escape", menu, key("Escape")],
    ["a menu, a pick from the keyboard", menu, enterPicks],
    ["a menu, a pick with the pointer", menu, pick("Deploy")],
    ["a Modal, its button", <Host dialog={Modal} />, launch],
    ["an OverlayDialog, its button", <Host dialog={OverlayDialog} />, launch],
  ];
  for (const [name, host, close] of closings) {
    const { unmount } = render(host);
    const opener = button("New run");
    opener.focus();
    fireEvent.click(opener);
    await settle(1000);
    expect([name, "open", document.activeElement === opener]).toEqual([name, "open", false]);
    close();
    await settle(0);
    expect([name, "given back", document.activeElement === opener]).toEqual([name, "given back", true]);
    await settle(1000);
    expect([name, bubble()]).toEqual([name, null]);
    // Tab away, and back.
    act(() => opener.blur());
    fireEvent.keyDown(document.body, { key: "Tab" });
    act(() => opener.focus());
    await settle(300);
    expect([name, bubble()]).toEqual([name, "New run"]);
    unmount();
    await settle(1000);
  }
});

it("a dialog holds shut the bubble of its opener alone, and none at all when nothing had the focus", async () => {
  const both = (open: boolean) => (
    <>
      <IconButton icon={Bell} label="Opener" />
      <IconButton icon={Bell} label="Other" />
      {open && (
        <Modal title="Changelog" onClose={() => {}}>
          text
        </Modal>
      )}
    </>
  );
  const { rerender } = render(both(false));
  for (const focused of ["Opener", null]) {
    act(() => (focused ? button(focused).focus() : (document.activeElement as HTMLElement).blur()));
    rerender(both(true));
    await settle(1000);
    rerender(both(false));
    act(() => button("Other").focus());
    await settle(300);
    expect([focused, bubble()]).toEqual([focused, "Other"]);
    await settle(1000);
  }
});

it("names a control that shows no text of its own, and only such a control, and says its text on hover", async () => {
  const icon = <svg aria-hidden="true" />;
  const triggers: [string, React.ReactElement, string | null][] = [
    ["an icon button", <button type="button">{icon}</button>, "Undo · Ctrl+Z"],
    ["a disabled one", <button type="button" disabled>{icon}</button>, "Undo · Ctrl+Z"],
    ["an element with a role", <span role="button">{icon}</span>, "Undo · Ctrl+Z"],
    ["a link", <a href="#x">{icon}</a>, "Undo · Ctrl+Z"],
    ["a text button keeps its text", <button type="button">Isolated worktree</button>, null],
    ["a text deep inside", <button type="button"><span>{icon}Save</span></button>, null],
    ["a number", <button type="button">{0}</button>, null],
    ["an aria-label", <button type="button" aria-label="repeated">{icon}</button>, "repeated"],
    ["a title", <button type="button" title="Saved to library">{icon}</button>, null],
    ["an element nobody acts on", <div>{icon}</div>, null],
  ];
  const named = triggers.map(([name, trigger]) => {
    const { container, unmount } = render(<NamingTooltip content="Undo · Ctrl+Z">{trigger}</NamingTooltip>);
    const label = container.querySelector("button, a, div, [role]")!.getAttribute("aria-label");
    unmount();
    return [name, label];
  });
  expect(named).toEqual(triggers.map(([name, , label]) => [name, label]));
  render(<NamingTooltip content="Undo · Ctrl+Z"><button type="button" aria-label="Undo">{icon}</button></NamingTooltip>);
  over(button("Undo"));
  await settle(300);
  expect(bubble()).toBe("Undo · Ctrl+Z");
});
