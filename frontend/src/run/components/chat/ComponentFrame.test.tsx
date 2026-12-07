/**
 * CORE-484: the one frame of a component in the thread, at a phone's width:
 * one line of header (the file and the time in the caption's tooltip, Expand
 * as an icon), the diagram's tools left to Expand.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import MessageBody from "./injected/MessageBody";
import ComponentFrame from "./ComponentFrame";

globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

const ARCH =
  "```openui\n" +
  'root = Architecture([{id: "api", title: "Billing API", status: "exists"}, {id: "db", title: "Ledger DB", status: "new"}], [{from: "api", to: "db"}], [], "Billing")' +
  "\n```";

let width = 0;
const atWidth = (w: number) => {
  window.innerWidth = w;
};
beforeEach(() => {
  width = window.innerWidth;
});
afterEach(() => {
  cleanup();
  window.innerWidth = width;
  vi.restoreAllMocks();
});

describe("ComponentFrame", () => {
  it("writes Expand, the file and the time on a wide screen", () => {
    atWidth(1280);
    render(<ComponentFrame kind="Table" title="Checkout steps" file="live/steps.md" live time="12:47" onExpand={() => {}} testId="f" />);
    expect(screen.getByTestId("chat-live-expand")).toHaveTextContent("Expand");
    expect(screen.getByTestId("f")).toHaveTextContent("live/steps.md");
    expect(screen.getByTestId("f")).toHaveTextContent("12:47");
  });

  it("keeps one line at a phone's width: Expand an icon, the file and the time in the caption's tooltip", async () => {
    atWidth(390);
    const expand = vi.fn();
    render(<ComponentFrame kind="Table" title="Checkout steps" file="live/steps.md" live time="12:47" onExpand={expand} testId="f" />);
    const button = screen.getByRole("button", { name: "Expand" });
    expect(button).not.toHaveTextContent("Expand");
    const frame = screen.getByTestId("f");
    expect(frame).not.toHaveTextContent("live/steps.md");
    expect(frame).not.toHaveTextContent("12:47");
    expect(within(frame).getByTestId("chat-frame-title")).toHaveAttribute("title", "Checkout steps · live/steps.md · 12:47");
    expect(within(frame).getByTestId("chat-live-mark")).toBeInTheDocument();
    await userEvent.click(button);
    expect(expand).toHaveBeenCalledTimes(1);
  });

  it("leaves the diagram's tools to Expand at a phone's width, where they show in the panel", async () => {
    atWidth(390);
    render(<MessageBody text={ARCH} bubbles />);
    const frame = screen.getByTestId("chat-component");
    expect(within(frame).queryByTestId("arch-zoom-in")).toBeNull();
    expect(within(frame).queryByTestId("arch-fullscreen")).toBeNull();
    await userEvent.click(within(frame).getByRole("button", { name: "Expand" }));
    const tools = await screen.findByTestId("chat-expanded-tools");
    expect(within(tools).getByTestId("arch-fullscreen")).toBeInTheDocument();
  });

  it("fits the diagram to the panel's width when enlarged at a phone's width: nothing cut, zooming in is the tools'", async () => {
    atWidth(390);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(300);
    // A fan-out: neither direction fits 300 px at a readable scale.
    const fan =
      "```openui\n" +
      'root = Architecture([{id: "api", title: "API", status: "exists"}, {id: "db", title: "DB"}, {id: "bus", title: "Bus"}, {id: "mail", title: "Mailer"}], [{from: "api", to: "db"}, {from: "api", to: "bus"}, {from: "api", to: "mail"}], [], "Fan")' +
      "\n```";
    render(<MessageBody text={fan} bubbles />);
    await userEvent.click(within(screen.getByTestId("chat-component")).getByRole("button", { name: "Expand" }));
    const panel = screen.getByRole("dialog");
    const sizer = within(panel).getByTestId("arch-stage").parentElement as HTMLElement;
    expect(parseFloat(sizer.style.width)).toBeLessThanOrEqual(300);
  });

  it("keeps the diagram's tools in the frame's header on a wide screen", () => {
    atWidth(1280);
    render(<MessageBody text={ARCH} bubbles />);
    expect(within(screen.getByTestId("chat-frame-tools")).getByTestId("arch-fullscreen")).toBeInTheDocument();
  });
});
