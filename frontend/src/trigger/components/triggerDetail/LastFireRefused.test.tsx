import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { TriggerFire } from "../../../shared/generated/TriggerFire";
import LastFireRefused from "./LastFireRefused";

let fires: Partial<TriggerFire>[] = [];
vi.mock("../../api/triggers", () => ({ fetchTriggerFires: async () => fires }));

describe("a Trigger whose last fire was refused", () => {
  it("says when and why, in red", async () => {
    fires = [
      {
        id: 2,
        ts: "2026-12-03T18:00:00.000Z",
        outcome: "refused",
        reason: "no Runner carries it. Add one.",
      },
    ];
    render(<LastFireRefused triggerId="t1" />);
    const banner = await screen.findByTestId("trigger-last-fire-refused");
    expect(banner.textContent).toContain("Last fire refused · Dec 3, 18:00 UTC");
    expect(banner.textContent).toContain("no Runner carries it. Add one.");
    expect(banner.querySelector("[role=alert]")).not.toBeNull();
  });

  it("says the reason alone, without a lead that repeats its title", async () => {
    fires = [{ id: 4, ts: "2026-12-03T18:10:00.000Z", outcome: "refused", reason: "the Run is refused: no Runner carries it. Add one." }];
    render(<LastFireRefused triggerId="t3" />);
    const banner = await screen.findByTestId("trigger-last-fire-refused");
    expect(banner.textContent).toContain("no Runner carries it. Add one.");
    expect(banner.textContent).not.toMatch(/is refused:/i);
  });

  it("opens the Trigger's form, unless the caller may not edit it", async () => {
    fires = [{ id: 5, ts: "2026-12-03T18:10:00.000Z", outcome: "refused", reason: "No Sandbox here." }];
    const onEdit = vi.fn();
    const { rerender } = render(<LastFireRefused triggerId="t4" onEdit={onEdit} />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit the Trigger" }));
    expect(onEdit).toHaveBeenCalledTimes(1);
    rerender(<LastFireRefused triggerId="t4" onEdit={onEdit} whyNotEdit="Refused by your role" />);
    fireEvent.click(screen.getByTestId("trigger-refused-edit"));
    expect(onEdit).toHaveBeenCalledTimes(1);
  });

  it("says nothing when the last fire was not refused", async () => {
    fires = [{ id: 3, ts: "2026-12-03T18:05:00.000Z", outcome: "fired" }];
    render(<LastFireRefused triggerId="t2" />);
    await waitFor(() => expect(screen.queryByTestId("trigger-last-fire-refused")).toBeNull());
  });
});
