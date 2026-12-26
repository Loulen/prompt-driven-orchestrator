import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settle } from "../../test/daemon";
import { seen } from "../../test/seen";
import { toast as kitToast } from "./kit";
import Toaster from "./Toaster";
import { resetToasts, showToast } from "./toast";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  resetToasts();
  vi.useRealTimers();
});

it("each kind of message has its icon, its colour and its voice, the whole text on hover, and the action it offers runs once", () => {
  const undo = vi.fn();
  const { container } = render(<Toaster />);
  act(() => {
    kitToast("Deployed staging", "success", { title: "Done", actionLabel: "Undo", onAction: undo });
    kitToast("Copied");
    kitToast("Low on disk", "warning", { actionLabel: "Open" });
    showToast({ kind: "error", title: "Not resumed", message: "cause", detail: "cause: and why, at length" });
    showToast({ kind: "info", title: "Update", message: <b>ready</b> });
  });
  expect(seen(container, { titles: true })).toEqual([
    "<circle-check> Done: Deployed staging‹Done: Deployed staging› [Undo] [<x> Dismiss]‹Dismiss›",
    "<info> Copied‹Copied› [<x> Dismiss]‹Dismiss›",
    "<triangle-alert> Low on disk‹Low on disk› [<x> Dismiss]‹Dismiss›",
    "<circle-alert> Not resumed: cause‹Not resumed: cause: and why, at length› [<x> Dismiss]‹Dismiss›",
    "<info> Update: ready‹Update› [<x> Dismiss]‹Dismiss›",
  ]);
  expect([...container.querySelectorAll("[data-st]")].map((t) => [t.getAttribute("data-testid"), t.getAttribute("role"), t.getAttribute("data-st")])).toEqual([
    ["toast-success", "status", "done"],
    ["toast-info", "status", "running"],
    ["toast-warning", "alert", "await"],
    ["toast-error", "alert", "failed"],
    ["toast-info", "status", "running"],
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  fireEvent.click(screen.getAllByRole("button", { name: "Dismiss" })[0]);
  expect(undo).toHaveBeenCalledOnce();
  expect(seen(container)).toEqual(["<triangle-alert> Low on disk [<x> Dismiss]", "<circle-alert> Not resumed: cause [<x> Dismiss]", "<info> Update: ready [<x> Dismiss]"]);
});

it("a message leaves after 6 s, waits while the pointer is on it, then counts again from the start", async () => {
  render(<Toaster />);
  act(() => showToast({ kind: "error", message: "Page is not mounted" }));
  const shown = () => screen.queryByTestId("toast-error") !== null;
  const steps: [string, () => unknown, boolean][] = [
    ["5.9 s", () => settle(5900), true],
    ["the pointer comes, 20 s", () => (fireEvent.pointerEnter(screen.getByTestId("toast-error")), settle(20_000)), true],
    ["it goes, 5.9 s", () => (fireEvent.pointerLeave(screen.getByTestId("toast-error")), settle(5900)), true],
    ["the last tenth", () => settle(100), false],
  ];
  const got = [];
  for (const [name, gesture] of steps) {
    await gesture();
    got.push([name, shown()]);
  }
  expect(got).toEqual(steps.map(([name, , there]) => [name, there]));
  // One nobody goes near.
  act(() => showToast({ kind: "error", message: "Page is not mounted" }));
  await settle(6000);
  expect(shown()).toBe(false);
});
