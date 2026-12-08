/**
 * CORE-488: the Réponse box holds the Run's Brouillon — the same text in every
 * box of the Run (the Mode Chat's line and the Mode Canvas's panel), kept on
 * the device, emptied once sent, kept on a refusal.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const replyToNode = vi.fn();
vi.mock("../../../../session/api/sessions", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  replyToNode: (...args: unknown[]) => replyToNode(...args),
}));

const { default: ReplyBox } = await import("./ReplyBox");
const { notSent, LINE_SEND_HINT } = await import("../../../model/reply");

beforeEach(() => {
  replyToNode.mockReset().mockResolvedValue({ ok: true, iter: 1, resumed: false, pilot_elsewhere: false });
});

const box = (runId: string, testId: string, line = false) => (
  <div data-testid={testId}>
    <ReplyBox runId={runId} nodeId="b" iter={1} awaiting={false} line={line ? { name: "Tester" } : undefined} />
  </div>
);

describe("the Brouillon", () => {
  it("is the same text in the Mode Chat's line and the Mode Canvas's box of a Run, not another Run's", async () => {
    render(
      <>
        {box("r1", "chat", true)}
        {box("r1", "canvas")}
        {box("r2", "other")}
      </>,
    );
    fireEvent.change(within(screen.getByTestId("chat")).getByRole("textbox"), { target: { value: "half a thought" } });
    expect(within(screen.getByTestId("canvas")).getByRole("textbox")).toHaveValue("half a thought");
    expect(within(screen.getByTestId("other")).getByRole("textbox")).toHaveValue("");
    expect(localStorage.getItem("pdo.draft.r1")).toBe("half a thought");
  });

  it("survives the box going away and coming back", () => {
    const { unmount } = render(box("r1", "chat", true));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "kept" } });
    unmount();
    render(box("r1", "chat", true));
    expect(screen.getByRole("textbox")).toHaveValue("kept");
  });

  it("is emptied once sent, from either box", async () => {
    render(
      <>
        {box("r1", "chat", true)}
        {box("r1", "canvas")}
      </>,
    );
    const canvas = within(screen.getByTestId("canvas")).getByRole("textbox");
    fireEvent.change(canvas, { target: { value: "ship it" } });
    fireEvent.click(within(screen.getByTestId("canvas")).getByTestId("reply-send"));
    await waitFor(() => expect(replyToNode).toHaveBeenCalledWith("r1", "b", 1, "ship it"));
    await waitFor(() => expect(within(screen.getByTestId("chat")).getByRole("textbox")).toHaveValue(""));
    expect(localStorage.getItem("pdo.draft.r1")).toBeNull();
  });

  it("is kept on a refusal", async () => {
    replyToNode.mockRejectedValue(new Error("refused"));
    render(box("r1", "chat", true));
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "try again" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(await screen.findByTestId("reply-status")).toHaveTextContent("Not sent: refused. Your text is kept.");
    expect(input).toHaveValue("try again");
    expect(localStorage.getItem("pdo.draft.r1")).toBe("try again");
  });
});

describe("the line's words", () => {
  it("says a refusal keeps the text, and the line break's key beside Send", () => {
    expect(notSent("another poste has the terminal.")).toBe("Not sent: another poste has the terminal. Your text is kept.");
    expect(LINE_SEND_HINT).toBe("New line · Shift+Enter");
  });
});
