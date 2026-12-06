import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import MessageBody from "./MessageBody";
import { isRenderable } from "./catalog";
import { InjectedActionsContext } from "./InjectedActions";
import ReplyBox from "../../nodeDetail/conversation/ReplyBox";

const replyToNode = vi.hoisted(() => vi.fn(async () => ({ pilot_elsewhere: false })));
vi.mock("../../../../session/api/sessions", () => ({ replyToNode }));

const SRC = [
  'root = Architecture([{id: "api", title: "Billing API", description: "Public entry point", bullets: ["99.9 %"], badges: ["team-a"], status: "exists", group: "core"}, {id: "db", title: "Ledger DB", status: "new", group: "core"}, {id: "bus", title: "Event bus", status: "external"}], [{from: "api", to: "db", label: "writes"}, {from: "db", to: "bus", label: "emits", kind: "event"}], [{id: "core", title: "Core", count: 2}], "Billing")',
].join("\n");
const msg = "Here is the map\n```openui\n" + SRC + "\n```";

afterEach(() => {
  cleanup();
  replyToNode.mockClear();
});

/** Mode Chat in miniature: the diagram's gesture feeds the Réponse box. */
function Chat({ withBox = true }: { withBox?: boolean }) {
  const [prefill, setPrefill] = useState<{ id: number; text: string } | null>(null);
  return (
    <InjectedActionsContext.Provider value={withBox ? { prefillReply: (text) => setPrefill((p) => ({ id: (p?.id ?? 0) + 1, text })) } : null}>
      <MessageBody text={msg} />
      {withBox && <ReplyBox runId="r" nodeId="n" iter={1} awaiting={false} prefill={prefill} />}
    </InjectedActionsContext.Provider>
  );
}

describe("Architecture block", () => {
  it("is renderable only when complete and well-typed", () => {
    expect(isRenderable(SRC)).toBe(true);
    expect(isRenderable('root = Architecture([{id: "a", title: "A", status: "bogus"}])')).toBe(false);
    expect(isRenderable('root = Architecture([{id: "a"}])')).toBe(false);
    expect(isRenderable('root = Architecture([{id: "a", title: "A"},')).toBe(false);
  });

  it("shows its nodes, group, edge labels and legend in the thread", () => {
    render(<Chat />);
    expect(screen.getByText("Here is the map")).toBeInTheDocument();
    expect(screen.getByTestId("arch-node-api")).toHaveTextContent("Public entry point");
    expect(screen.getByTestId("arch-group-core")).toHaveTextContent("Core");
    expect(screen.getAllByTestId("arch-edge")).toHaveLength(2);
    expect(screen.getByText("writes")).toBeInTheDocument();
    // Labels are drawn after the nodes (later in the DOM), so a node never hides one.
    const label = screen.getAllByTestId("arch-edge-label")[0];
    expect(screen.getByTestId("arch-node-bus").compareDocumentPosition(label) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const legend = screen.getByTestId("arch-legend");
    expect(within(legend).getByText("Event")).toBeInTheDocument();
    expect(within(legend).getByText("to build")).toBeInTheDocument();
  });

  it("opens the detail on a click, and the click prefills the box without sending", async () => {
    render(<Chat />);
    expect(screen.queryByTestId("arch-detail")).toBeNull();
    await userEvent.click(screen.getByTestId("arch-node-api"));
    expect(within(screen.getByTestId("arch-detail")).getByText("99.9 %")).toBeInTheDocument();
    await userEvent.click(screen.getByTestId("arch-ask"));
    const input = screen.getByTestId("reply-input") as HTMLTextAreaElement;
    expect(input.value).toBe("À propos de Billing API : ");
    expect(input).toHaveFocus();
    expect(replyToNode).not.toHaveBeenCalled();
  });

  it("sends the completed text as the Réponse", async () => {
    render(<Chat />);
    await userEvent.click(screen.getByTestId("arch-node-db"));
    await userEvent.click(screen.getByTestId("arch-ask"));
    await userEvent.keyboard("how are writes retried?");
    await userEvent.click(screen.getByTestId("reply-send"));
    expect(replyToNode).toHaveBeenCalledTimes(1);
    expect(replyToNode).toHaveBeenCalledWith("r", "n", 1, "À propos de Ledger DB : how are writes retried?");
  });

  it("asks about a group too, and again about another part", async () => {
    render(<Chat />);
    await userEvent.click(screen.getByTestId("arch-group-core"));
    await userEvent.click(screen.getByTestId("arch-ask"));
    await userEvent.click(screen.getByTestId("arch-node-bus"));
    await userEvent.click(screen.getByTestId("arch-ask"));
    expect((screen.getByTestId("reply-input") as HTMLTextAreaElement).value).toBe("À propos de Core :\nÀ propos de Event bus : ");
  });

  it("hides « Ask about » when there is no Réponse box to fill", async () => {
    render(<Chat withBox={false} />);
    await userEvent.click(screen.getByTestId("arch-node-api"));
    expect(screen.getByTestId("arch-detail")).toBeInTheDocument();
    expect(screen.queryByTestId("arch-ask")).toBeNull();
  });

  it("zooms with the buttons, resets, and goes full screen and back", async () => {
    render(<Chat />);
    const zoom = () => Number(screen.getByTestId("arch-stage").getAttribute("data-zoom"));
    const start = zoom();
    await userEvent.click(screen.getByTestId("arch-zoom-in"));
    expect(zoom()).toBeGreaterThan(start);
    await userEvent.click(screen.getByTestId("arch-zoom-out"));
    await userEvent.click(screen.getByTestId("arch-zoom-out"));
    expect(zoom()).toBeLessThan(start);
    await userEvent.click(screen.getByTestId("arch-reset"));
    expect(zoom()).toBe(start);
    const fig = screen.getByTestId("injected-architecture");
    await userEvent.click(screen.getByTestId("arch-fullscreen"));
    expect(fig).toHaveAttribute("data-full");
    await userEvent.keyboard("{Escape}");
    expect(fig).not.toHaveAttribute("data-full");
  });

  it("zooms with the wheel in full screen only", async () => {
    render(<Chat />);
    const zoom = () => Number(screen.getByTestId("arch-stage").getAttribute("data-zoom"));
    const wheel = () => {
      const ev = new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true });
      screen.getByTestId("arch-viewport").dispatchEvent(ev);
      return ev;
    };
    const start = zoom();
    expect(wheel().defaultPrevented).toBe(false);
    expect(zoom()).toBe(start);
    await userEvent.click(screen.getByTestId("arch-fullscreen"));
    const ev = wheel();
    expect(ev.defaultPrevented).toBe(true);
    expect(await screen.findByTestId("arch-stage")).toBeInTheDocument();
    expect(zoom()).toBeGreaterThan(start);
  });

  it("falls back to text for an invalid diagram and never runs agent HTML", () => {
    const { container } = render(<MessageBody text={'```openui\nroot = Architecture([{id: "a", title: "<img src=x onerror=alert(1)>", status: "nope"}])\n```'} />);
    expect(screen.queryByTestId("injected-architecture")).toBeNull();
    expect(screen.getByTestId("injected-fallback")).toBeInTheDocument();
    expect(container.querySelector("img")).toBeNull();
  });

  it("renders a title written in a node as text, not as markup", () => {
    const { container } = render(<MessageBody text={'```openui\nroot = Architecture([{id: "a", title: "<b>bold</b>"}])\n```'} />);
    expect(screen.getByTestId("arch-node-a")).toHaveTextContent("<b>bold</b>");
    expect(container.querySelector("b")).toBeNull();
  });
});
