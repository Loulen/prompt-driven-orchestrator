import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settle } from "../../test/daemon";
import { lazyView, preloadViews } from "./lazyView";

interface Props {
  open?: boolean;
  name: string;
  onClose?: () => void;
}
const Panel = ({ name }: Props) => <p>Panel {name}</p>;
const seen = () => document.body.textContent;

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("loads a view when it first shows, says when its code did not come, and asks again at the next opening", async () => {
  const load = vi.fn(async () => ({ default: Panel }));
  const View = lazyView(load, { fallback: "Loading", header: <b>Tabs </b>, preload: false });
  load.mockRejectedValueOnce(new Error("404"));
  const first = render(<View name="one" />);
  expect(seen()).toBe("Tabs Loading");
  await settle();
  expect(seen()).toBe("Tabs This view could not be loaded. Save or copy what you typed, then reload the page.Reload the page");
  first.unmount();
  const second = render(<View name="two" />);
  expect(seen()).toBe("Tabs Loading");
  await settle();
  expect(seen()).toBe("Panel two");
  second.unmount();
  render(<View name="three" />); // its code is there: at once
  expect([seen(), load.mock.calls.length]).toEqual(["Panel three", 2]);
});

it("opens a window that did not come as a window, which closes and leaves the page as it was", async () => {
  const load = vi.fn(async () => ({ default: Panel }));
  load.mockRejectedValueOnce(new Error("404"));
  const View = lazyView<Props>(load, { shownWhen: (p) => p.open === true, closedBy: (p) => p.onClose!, preload: false });
  function Page() {
    const [open, setOpen] = useState(false);
    return (
      <>
        <input aria-label="Draft" />
        <button onClick={() => setOpen(!open)}>Toggle</button>
        <View open={open} name={open ? "open" : "closed"} onClose={() => setOpen(false)} />
      </>
    );
  }
  render(<Page />);
  await settle();
  expect(load).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Draft"), { target: { value: "typed" } });
  fireEvent.click(screen.getByText("Toggle"));
  await settle();
  expect(screen.getByRole("dialog", { name: "This window could not be loaded" })).toContainElement(screen.getByText("Reload the page"));
  fireEvent.click(screen.getByText("Close"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByLabelText("Draft")).toHaveValue("typed");
  fireEvent.click(screen.getByText("Toggle"));
  await settle();
  expect(screen.getByText("Panel open")).toBeInTheDocument();
  fireEvent.click(screen.getByText("Toggle")); // closed, it stays mounted
  expect(screen.getByText("Panel closed")).toBeInTheDocument();
});

it("loads the other views one by one once the page is idle, but on a link that saves data", async () => {
  const order: string[] = [];
  const view = (name: string, options = {}, fails = false) => lazyView(async () => (order.push(name), fails ? Promise.reject(new Error("404")) : { default: Panel }), options);
  view("first", {}, true); // one that does not come does not stop the others
  view("a page of its own", { preload: false });
  const Shown = view("shown already");
  view("last");
  render(<Shown name="now" />);
  await settle();
  vi.stubGlobal("navigator", { connection: { saveData: true } });
  preloadViews();
  await settle(5_000);
  expect(order).toEqual(["shown already"]);
  vi.unstubAllGlobals();
  preloadViews();
  expect(order).toEqual(["shown already"]);
  await settle(200);
  expect(order).toEqual(["shown already", "first"]);
  await settle(5_000);
  expect(order).toEqual(["shown already", "first", "last"]);
});
