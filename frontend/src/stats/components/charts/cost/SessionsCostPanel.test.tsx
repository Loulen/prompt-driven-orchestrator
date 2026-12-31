import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { NO_SESSIONS_COST, NOTHING_SPENT } from "../../../../test/statsCost";
import type { StatsSessionsCost } from "../../../../shared/generated/StatsSessionsCost";
import { SessionsApartLine, SessionsCostPanel } from "./SessionsCostPanel";

const spent = (usd: number, median_usd: number, executions: number) => ({ ...NOTHING_SPENT, usd, median_usd, executions });
const COST: StatsSessionsCost = {
  total: spent(44.07, 1.5, 28),
  by_opener: [
    {
      extension: "demo",
      kind: "Canvas",
      ...spent(39.5, 1.84, 21),
      origins: [
        { name: "Sprint board", link: "#/ext/demo/topbar/1", ...spent(30, 2, 15) },
        { name: "Onboarding map", link: "#/ext/demo/topbar/2", ...spent(9.5, 1.5, 6) },
      ],
    },
    { extension: "demo", kind: "Support agent", ...spent(4.57, 0.5, 7), origins: [] },
  ],
};
const texts = (row: HTMLElement) => within(row).getAllByRole("cell").map((c) => c.textContent);

describe("Stats › Cost — the sessions outside pipelines", () => {
  it("says their total is not counted above, and their cost by what opened them", async () => {
    render(<SessionsCostPanel cost={COST} />);
    expect(screen.getByTestId("stats-sessions-cost")).toHaveTextContent("Sessions outside pipelines28~$44.07 not counted above");
    const [canvas, support] = screen.getAllByTestId("stats-session-opener");
    expect(texts(canvas)).toEqual(["Canvas", "21", "~$39.50", "~$1.84"]);
    expect(texts(support)).toEqual(["Support agent", "7", "~$4.57", "~$0.5000"]);

    expect(within(support).queryByRole("button")).toBeNull();
    expect(screen.queryByTestId("stats-session-origin")).toBeNull();
    await userEvent.click(within(canvas).getByRole("button", { name: "Expand Canvas" }));
    expect(screen.getAllByTestId("stats-session-origin").map((r) => texts(r)[0])).toEqual(["Sprint board", "Onboarding map"]);
  });

  it("says there was none", () => {
    render(<SessionsCostPanel cost={NO_SESSIONS_COST} />);
    expect(screen.getByTestId("stats-sessions-cost")).toHaveTextContent("No session outside pipelines in this period");
    expect(screen.queryByRole("table")).toBeNull();
  });

  it("leads to them from the Pipelines' figures", async () => {
    const show = vi.fn();
    render(<SessionsApartLine onShow={show} />);
    expect(screen.getByTestId("stats-sessions-apart")).toHaveTextContent(
      "Pipelines only: sessions outside pipelines are apart. See their cost",
    );
    await userEvent.click(screen.getByRole("button", { name: "See their cost" }));
    expect(show).toHaveBeenCalledOnce();
  });
});
