/**
 * ADR-0064: the banner of a parent node that waits on its child runs leads to
 * the Orchestration tab; once a child failed, it says so and leads to it.
 */
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import AwaitingBanner from "./AwaitingBanner";

const waiting = { cause: "children_pending", since: "2026-09-12T10:00:00Z" } as const;

describe("AwaitingBanner on children_pending", () => {
  it("says the node waits on its child runs and opens the Orchestration tab", () => {
    const onOpenOrchestration = vi.fn();
    render(<AwaitingBanner awaiting={waiting} terminalLive onOpenOrchestration={onOpenOrchestration} />);
    expect(screen.getByTestId("awaiting-banner")).toHaveAttribute("data-cause", "children_pending");
    expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("Waiting on child runs");
    expect(screen.getByTestId("awaiting-banner-message")).toHaveTextContent("completes once every child run ends");
    fireEvent.click(screen.getByRole("button", { name: "Open Orchestration" }));
    expect(onOpenOrchestration).toHaveBeenCalledTimes(1);
  });

  it("offers no Open Orchestration without a tab to open", () => {
    render(<AwaitingBanner awaiting={waiting} terminalLive />);
    expect(screen.queryByTestId("awaiting-open-orchestration")).toBeNull();
  });

  it("turns failed with a failed child, Open leading to it", () => {
    const onOpenChildRun = vi.fn();
    render(
      <AwaitingBanner
        awaiting={waiting}
        terminalLive
        failedChildren={2}
        failedChildId="child-ko"
        onOpenChildRun={onOpenChildRun}
        onOpenOrchestration={() => {}}
      />,
    );
    expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("2 child runs failed");
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.queryByTestId("awaiting-open-orchestration")).toBeNull();
    fireEvent.click(screen.getByTestId("awaiting-open-failed-child"));
    expect(onOpenChildRun).toHaveBeenCalledWith("child-ko");
  });
});

describe("AwaitingBanner on harness_dialog (CORE-400)", () => {
  const dialog = {
    cause: "harness_dialog",
    message: "Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal",
    since: "2026-12-01T10:00:00Z",
    dialog: {
      id: "managed_settings",
      title: "Claude Code is asking you",
      hint: "The node resumes as soon as you answer. 2 exits Claude Code: the node then fails.",
      summary: "Claude Code asks to trust your organization's managed settings",
    },
  } as const;

  it("names who asks and what to answer where, the consequences in the tooltip, no action", () => {
    render(<AwaitingBanner awaiting={dialog} terminalLive />);
    const banner = screen.getByTestId("awaiting-banner");
    expect(banner).toHaveAttribute("data-cause", "harness_dialog");
    expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("Claude Code is asking you");
    const text = screen.getByTestId("awaiting-banner-message");
    expect(text).toHaveTextContent(
      "Trust your organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal",
    );
    expect(text.getAttribute("title")).toContain(
      "The node resumes as soon as you answer. 2 exits Claude Code: the node then fails.",
    );
    expect(screen.getByTestId("awaiting-banner-since")).toBeInTheDocument();
    expect(banner.querySelector("button")).toBeNull();
  });

  it("puts what to answer whole under the fact, a declared question keeps one line", () => {
    const line = () => screen.getByTestId("awaiting-banner-message").closest(".d-banner");
    const { unmount } = render(<AwaitingBanner awaiting={dialog} terminalLive />);
    expect(line()).toHaveAttribute("data-wrap", "true");
    unmount();
    render(<AwaitingBanner awaiting={{ cause: "declared", message: "Which one?", since: "2026-12-01T10:00:00Z" }} terminalLive />);
    expect(line()).not.toHaveAttribute("data-wrap");
  });

  it("says the snapshot and the spectator as a declared wait does", () => {
    const { unmount } = render(<AwaitingBanner awaiting={dialog} terminalLive={false} />);
    expect(screen.getByTestId("awaiting-banner-hint")).toHaveTextContent(
      "This pane is a snapshot: reopen the session to reply.",
    );
    unmount();
    render(<AwaitingBanner awaiting={dialog} terminalLive terminalSpectating />);
    expect(screen.getByTestId("awaiting-banner-hint")).toHaveTextContent(
      "Another browser has control of the terminal: take control to reply, then press Enter.",
    );
  });
});

describe("AwaitingBanner on secret_requested", () => {
  it("names the secret and points at the card", () => {
    const awaiting = { cause: "secret_requested", message: "secret DEMO", secret: "DEMO", since: "2026-12-24T10:00:00Z" };
    render(<AwaitingBanner awaiting={awaiting} terminalLive />);
    expect(screen.getByTestId("awaiting-banner")).toHaveAttribute("data-cause", "secret_requested");
    expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("Secret requested");
    expect(screen.getByTestId("awaiting-banner-message")).toHaveTextContent("DEMO · enter it in the card below");
  });
});

describe("AwaitingBanner on turn_ended", () => {
  it("says the agent finished its turn, with no detail text and where to answer in the tooltip", () => {
    render(<AwaitingBanner awaiting={{ cause: "turn_ended", since: "2026-11-30T10:00:00Z" }} terminalLive />);
    const banner = screen.getByTestId("awaiting-banner");
    expect(banner).toHaveAttribute("data-cause", "turn_ended");
    expect(screen.getByTestId("awaiting-banner-title")).toHaveTextContent("The agent finished its turn and waits for you");
    expect(screen.queryByTestId("awaiting-banner-message")).toBeNull();
    expect(screen.getByTestId("awaiting-banner-hint")).toHaveTextContent("Read its message above the reply box and answer there.");
  });
});

describe("AwaitingBanner with a page of the node (CORE-628)", () => {
  const since = "2026-12-21T10:00:00Z";
  const page = <button type="button" data-testid="awaiting-open-page">Open grilling</button>;

  it("leads to the page on a question, a turn's end and an approval", () => {
    for (const cause of ["declared", "turn_ended", "completion_not_released"] as const) {
      const { unmount } = render(<AwaitingBanner awaiting={{ cause, since }} terminalLive pageAction={page} onShowApprove={() => {}} />);
      expect(screen.getByTestId("awaiting-open-page")).toHaveTextContent("Open grilling");
      unmount();
    }
  });

  it("does not on a harness's dialog nor on a child run's wait", () => {
    for (const cause of ["harness_dialog", "child_awaiting", "children_pending"] as const) {
      const { unmount } = render(<AwaitingBanner awaiting={{ cause, since }} terminalLive pageAction={page} />);
      expect(screen.queryByTestId("awaiting-open-page")).toBeNull();
      unmount();
    }
  });

  it("is unchanged without a page", () => {
    render(<AwaitingBanner awaiting={{ cause: "declared", message: "Which one?", since }} terminalLive />);
    expect(screen.getByTestId("awaiting-banner").querySelector("button")).toBeNull();
  });
});

describe("AwaitingBanner for an item of a collection (CORE-676)", () => {
  const since = "2026-12-31T10:00:00Z";
  const title = () => screen.getByTestId("awaiting-banner-title").textContent;

  it("names the item that asks and counts the others that wait", () => {
    const awaiting = { cause: "declared", message: "Which colour?", since, item: 1 };
    const { rerender } = render(<AwaitingBanner awaiting={awaiting} terminalLive />);
    expect(title()).toBe("Item 1 asks");
    expect(screen.getByTestId("awaiting-banner-message")).toHaveTextContent("Which colour?");
    expect(screen.queryByTestId("awaiting-banner-others")).toBeNull();

    rerender(<AwaitingBanner awaiting={{ ...awaiting, others_waiting: 1 }} terminalLive />);
    expect(screen.getByTestId("awaiting-banner-others")).toHaveTextContent("1 more item waits");
    rerender(<AwaitingBanner awaiting={{ ...awaiting, others_waiting: 2 }} terminalLive />);
    expect(screen.getByTestId("awaiting-banner-others")).toHaveTextContent("2 more items wait");
  });

  it("names the item before the words of any other cause", () => {
    const dialog = { id: "folder_trust", title: "Claude Code is asking you", hint: "h", summary: "s" };
    const { rerender } = render(<AwaitingBanner awaiting={{ cause: "harness_dialog", since, item: 2, dialog }} terminalLive />);
    expect(title()).toBe("Item 2 · Claude Code is asking you");
    rerender(<AwaitingBanner awaiting={{ cause: "declared", since, item: 3 }} terminalLive />);
    expect(title()).toBe("Item 3 awaits you");
  });
});
