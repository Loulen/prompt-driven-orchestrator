import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { SecretRequest } from "../../../../shared/generated/SecretRequest";
import { ApiError } from "../../../../shared/http/client";
import { NOTHING_REFUSED } from "../../../model/runGestures";
import { useGestureRightsStore } from "../../../store/gestureRightsStore";
import SecretRequestCard from "./SecretRequestCard";

const { giveSecret, refuseSecret } = vi.hoisted(() => ({ giveSecret: vi.fn(), refuseSecret: vi.fn() }));
vi.mock("../../../api/secrets", () => ({ giveSecret, refuseSecret }));

/** A dummy value, shown nowhere. */
const VALUE = "blue-horse-42";
const node = { node_id: "tests", status: "awaiting_user", iter: 1 } as const;

function card(over: Partial<SecretRequest> = {}) {
  const request: SecretRequest = {
    name: "DEMO",
    node_id: "tests",
    iter: 1,
    requested_at: "2026-12-24T10:00:00Z",
    state: "open",
    ...over,
  };
  return render(<SecretRequestCard runId="run-1" node={node} request={request} />);
}

describe("SecretRequestCard", () => {
  beforeEach(() => {
    giveSecret.mockReset().mockResolvedValue({ ok: true });
    refuseSecret.mockReset().mockResolvedValue({ ok: true });
    useGestureRightsStore.setState({ rights: NOTHING_REFUSED });
  });

  it("names the secret over a masked field, and gives nothing while it is empty", async () => {
    card();
    expect(screen.getByText("Secret requested")).toBeInTheDocument();
    expect(screen.getByText("DEMO")).toBeInTheDocument();
    const field = screen.getByLabelText("Value of DEMO");
    expect(field).toHaveAttribute("type", "password");
    const give = screen.getByTestId("secret-give");
    expect(give).toHaveAttribute("aria-disabled", "true");
    await userEvent.type(field, "   {Enter}");
    await userEvent.click(give);
    expect(giveSecret).not.toHaveBeenCalled();
  });

  it("gives the value once, then holds it no more", async () => {
    const { container } = card();
    const field = screen.getByTestId("secret-value");
    await userEvent.type(field, VALUE);
    expect(container.textContent).not.toContain(VALUE);
    await userEvent.click(screen.getByTestId("secret-give"));
    expect(giveSecret).toHaveBeenCalledExactlyOnceWith("run-1", "DEMO", VALUE);
    await waitFor(() => expect(field).toHaveValue(""));
    expect(field).toBeDisabled();
    expect(screen.getByTestId("secret-refuse")).toHaveAttribute("aria-disabled", "true");
  });

  it("says why it was not kept, the value still in the field", async () => {
    giveSecret.mockRejectedValue(new ApiError("bad", { status: 400, body: { error: "invalid_secret", message: "the secret is too short" } }));
    card();
    await userEvent.type(screen.getByTestId("secret-value"), "abc{Enter}");
    expect(await screen.findByTestId("secret-error")).toHaveTextContent("the secret is too short");
    expect(screen.getByTestId("secret-value")).toHaveValue("abc");
  });

  // Under the Terminal, in a short window, the card scrolls: said below its fold, the reason went unread.
  it("brings why it was not kept to the screen, each time", async () => {
    const shown: Element[] = [];
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = function (this: Element, options) {
      expect(options).toEqual({ block: "nearest", inline: "nearest" });
      shown.push(this);
    };
    try {
      giveSecret.mockRejectedValue(new Error("the secret is too short"));
      refuseSecret.mockRejectedValue(new Error("the secret is too short"));
      card();
      await userEvent.type(screen.getByTestId("secret-value"), "abc");
      expect(shown).toEqual([]);
      await userEvent.click(screen.getByTestId("secret-give"));
      expect(shown).toEqual([await screen.findByTestId("secret-error")]);
      await userEvent.click(screen.getByTestId("secret-refuse"));
      await waitFor(() => expect(shown).toHaveLength(2));
      expect(shown[1]).toBe(screen.getByTestId("secret-error"));
    } finally {
      // jsdom ships no `scrollIntoView`: putting `undefined` back would leave an own property.
      if (original) Element.prototype.scrollIntoView = original;
      else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    }
  });

  it("keeps a pasted key of several lines whole", async () => {
    card();
    const field = screen.getByTestId("secret-value");
    fireEvent.paste(field, { clipboardData: { getData: () => "line one\nline two\n" } });
    expect(field).toHaveAttribute("placeholder", "2 lines pasted");
    await userEvent.click(screen.getByTestId("secret-give"));
    expect(giveSecret).toHaveBeenCalledWith("run-1", "DEMO", "line one\nline two");
  });

  it("refuses the request", async () => {
    card();
    await userEvent.click(screen.getByTestId("secret-refuse"));
    expect(refuseSecret).toHaveBeenCalledWith("run-1", "tests", "DEMO");
    expect(giveSecret).not.toHaveBeenCalled();
  });

  it("shows the request alone to someone who cannot answer the node", () => {
    useGestureRightsStore.setState({ rights: { refused: new Map([["run-1/tests send_text", "Not yours"]]) } });
    card();
    expect(screen.getByText("DEMO")).toBeInTheDocument();
    // Its own class: under the Terminal it comes before the explanation, which scrolls.
    expect(screen.getByTestId("secret-reader")).toHaveClass("ri-secret__reader");
    for (const gesture of ["secret-value", "secret-give", "secret-refuse"]) expect(screen.queryByTestId(gesture)).toBeNull();
  });

  it("says who gave it, refused it, or that nobody did", () => {
    const settled = { settled_at: "2026-12-24T10:01:00Z", settled_by: { kind: "local_operator" } as const };
    const { unmount } = card({ state: "given", ...settled });
    expect(screen.getByTestId("secret-card")).toHaveTextContent(/^DEMO given by Local operator · \d\d:\d\d.* · for this Run only$/);
    unmount();
    const refused = card({ state: "refused", ...settled });
    expect(screen.getByTestId("secret-card")).toHaveTextContent("DEMO refused by Local operator · the agent continues without it");
    refused.unmount();
    card({ state: "unanswered" });
    expect(screen.getByTestId("secret-card")).toHaveTextContent("DEMO not given · the agent continues without it");
    expect(screen.queryByTestId("secret-value")).toBeNull();
  });
});
