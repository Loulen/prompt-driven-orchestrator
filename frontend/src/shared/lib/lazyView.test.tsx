import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { lazyView, preloadViews } from "./lazyView";

interface Props {
  open?: boolean;
  name: string;
}
const Panel = ({ name }: Props) => <p>Panel {name}</p>;
const Second = () => <p>Second</p>;

afterEach(() => vi.unstubAllGlobals());

describe("lazyView", () => {
  it("draws the fallback while the code loads, then the view, and at once the next time", async () => {
    const load = vi.fn(async () => ({ default: Panel }));
    const View = lazyView(load, { fallback: <p>Loading</p> });
    const first = render(<View name="one" />);
    expect(screen.getByText("Loading")).toBeInTheDocument();
    expect(await screen.findByText("Panel one")).toBeInTheDocument();
    first.unmount();
    render(<View name="two" />);
    expect(screen.getByText("Panel two")).toBeInTheDocument();
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("asks for nothing until it is first shown, then stays mounted", async () => {
    const load = vi.fn(async () => ({ default: Panel }));
    const View = lazyView(load, { shownWhen: (p: Props) => p.open === true });
    const { rerender } = render(<View open={false} name="one" />);
    expect(load).not.toHaveBeenCalled();
    rerender(<View open name="one" />);
    expect(await screen.findByText("Panel one")).toBeInTheDocument();
    rerender(<View open={false} name="two" />);
    expect(screen.getByText("Panel two")).toBeInTheDocument();
  });

  it("offers to reload when the code did not come, and asks again at the next opening", async () => {
    const load = vi.fn(async () => ({ default: Panel }));
    load.mockRejectedValueOnce(new Error("404"));
    const View = lazyView(load);
    const first = render(<View name="one" />);
    expect(await screen.findByRole("button", { name: "Reload the page" })).toBeInTheDocument();
    first.unmount();
    render(<View name="one" />);
    expect(await screen.findByText("Panel one")).toBeInTheDocument();
  });

  it("keeps its header while the code loads and when it did not come", async () => {
    const load = vi.fn(async () => ({ default: Panel }));
    load.mockRejectedValueOnce(new Error("404"));
    const View = lazyView(load, { header: <p>Tabs</p> });
    const first = render(<View name="one" />);
    expect(screen.getByText("Tabs")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Reload the page" })).toBeInTheDocument();
    expect(screen.getByText("Tabs")).toBeInTheDocument();
    first.unmount();
    render(<View name="one" />);
    expect(await screen.findByText("Panel one")).toBeInTheDocument();
    expect(screen.queryByText("Tabs")).toBeNull();
  });

  it("says in a window that a window did not come: it closes, the page keeps what is typed, the next opening asks again", async () => {
    const load = vi.fn(async () => ({ default: Panel }));
    load.mockRejectedValueOnce(new Error("404"));
    type Window = Props & { onClose: () => void };
    const View = lazyView<Window>(load, { shownWhen: (p) => p.open === true, closedBy: (p) => p.onClose });
    function Page() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <input aria-label="Draft" />
          <button onClick={() => setOpen(true)}>Open</button>
          <View open={open} name="one" onClose={() => setOpen(false)} />
        </>
      );
    }
    render(<Page />);
    fireEvent.change(screen.getByLabelText("Draft"), { target: { value: "typed" } });
    fireEvent.click(screen.getByText("Open"));
    expect(await screen.findByRole("button", { name: "Reload the page" })).toBeInTheDocument();
    fireEvent.click(screen.getByText("Close"));
    expect(screen.queryByTestId("view-load-failed")).toBeNull();
    expect(screen.getByLabelText("Draft")).toHaveValue("typed");
    fireEvent.click(screen.getByText("Open"));
    expect(await screen.findByText("Panel one")).toBeInTheDocument();
  });

  it("preloads nothing on a link that saves data", async () => {
    vi.stubGlobal("navigator", { connection: { saveData: true } });
    const load = vi.fn(async () => ({ default: Panel }));
    lazyView(load);
    preloadViews();
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(load).not.toHaveBeenCalled();
  });

  it("loads every view once idle, one after the other, but those that opted out", async () => {
    const order: string[] = [];
    lazyView(async () => (order.push("first"), { default: Panel }));
    lazyView(async () => (order.push("never"), { default: Second }), { preload: false });
    lazyView(async () => (order.push("second"), { default: Second }));
    preloadViews();
    expect(order).toEqual([]);
    await waitFor(() => expect(order).toEqual(["first", "second"]));
  });
});
