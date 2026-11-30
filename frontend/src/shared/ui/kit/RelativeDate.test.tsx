// The Date relative (CONTEXT.md): one ladder for every date the interface
// says « since », short in a row, long in a detail, exact on hover.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RelativeDate } from "./RelativeDate";
import { exactDate, relativeLong, relativeShort } from "./relativeDateFormat";

const now = new Date(2026, 10, 30, 15, 0, 0);
const at = (d: Date) => d.toISOString();

describe("relativeShort — the dense form of a row", () => {
  it("climbs now, minutes, hours, yesterday, weekday, day and month", () => {
    expect(relativeShort(at(new Date(2026, 10, 30, 14, 59, 40)), now)).toBe("now");
    expect(relativeShort(at(new Date(2026, 10, 30, 14, 48)), now)).toBe("12m");
    expect(relativeShort(at(new Date(2026, 10, 30, 12, 0)), now)).toBe("3h");
    expect(relativeShort(at(new Date(2026, 10, 29, 9, 0)), now)).toBe("yesterday");
    expect(relativeShort(at(new Date(2026, 10, 27, 9, 0)), now)).toBe("Fri");
    expect(relativeShort(at(new Date(2026, 10, 2, 9, 0)), now)).toBe("2 Nov");
    expect(relativeShort(at(new Date(2025, 10, 2, 9, 0)), now)).toBe("2 Nov 2025");
  });

  it("counts hours past midnight within the last 12 hours", () => {
    const early = new Date(2026, 10, 30, 2, 0);
    expect(relativeShort(at(new Date(2026, 10, 29, 23, 0)), early)).toBe("3h");
  });

  it("takes an epoch in ms as well as an instant, and a date in the future reads now", () => {
    expect(relativeShort(new Date(2026, 10, 30, 14, 0).getTime(), now)).toBe("1h");
    expect(relativeShort(at(new Date(2026, 10, 30, 16, 0)), now)).toBe("now");
  });

  it("is null for a missing or unreadable date", () => {
    expect(relativeShort(undefined, now)).toBeNull();
    expect(relativeShort(null, now)).toBeNull();
    expect(relativeShort("not a date", now)).toBeNull();
  });
});

describe("relativeLong — the form of a detail", () => {
  it("climbs just now, minutes, hours, days, then the date", () => {
    expect(relativeLong(at(new Date(2026, 10, 30, 14, 59, 40)), now)).toBe("just now");
    expect(relativeLong(at(new Date(2026, 10, 30, 14, 19)), now)).toBe("41 min ago");
    expect(relativeLong(at(new Date(2026, 10, 30, 12, 0)), now)).toBe("3 h ago");
    expect(relativeLong(at(new Date(2026, 10, 27, 15, 0)), now)).toBe("3 d ago");
    expect(relativeLong(at(new Date(2026, 9, 2, 9, 0)), now)).toBe("2 Oct");
    expect(relativeLong(at(new Date(2025, 9, 2, 9, 0)), now)).toBe("2 Oct 2025");
  });

  it("is null for a missing or unreadable date", () => {
    expect(relativeLong(undefined, now)).toBeNull();
    expect(relativeLong("garbage", now)).toBeNull();
  });
});

describe("exactDate — the instant in full, for the tooltip", () => {
  it("says the weekday, the day, the month, the year and the time", () => {
    expect(exactDate(at(new Date(2026, 10, 30, 14, 5, 9)))).toBe("Mon 30 Nov 2026, 14:05:09");
  });

  it("is null for an unreadable date", () => {
    expect(exactDate("nope")).toBeNull();
  });
});

describe("<RelativeDate>", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("renders the short form in a <time> carrying the instant", () => {
    vi.useFakeTimers({ now });
    const iso = at(new Date(2026, 10, 30, 12, 0));
    render(<RelativeDate at={iso} data-testid="d" />);
    const el = screen.getByTestId("d");
    expect(el.tagName).toBe("TIME");
    expect(el).toHaveAttribute("datetime", iso);
    expect(el).toHaveTextContent("3h");
  });

  it("renders the long form on request", () => {
    vi.useFakeTimers({ now });
    render(<RelativeDate at={at(new Date(2026, 10, 30, 14, 19))} form="long" data-testid="d" />);
    expect(screen.getByTestId("d")).toHaveTextContent("41 min ago");
  });

  it("renders its fallback for a missing date", () => {
    render(<RelativeDate at={null} fallback="—" data-testid="d" />);
    expect(screen.getByTestId("d")).toHaveTextContent("—");
  });

  it("names every instant of its tooltip, exact, on keyboard focus", () => {
    vi.useFakeTimers({ now });
    render(
      <RelativeDate
        at={at(new Date(2026, 10, 30, 14, 48))}
        dates={[
          { label: "Last activity", at: at(new Date(2026, 10, 30, 14, 48)) },
          { label: "Started", at: at(new Date(2026, 10, 30, 14, 0, 3)) },
          { label: "Ended", at: null },
        ]}
        focusable
        data-testid="d"
      />,
    );
    fireEvent.focus(screen.getByTestId("d"));
    act(() => {
      vi.advanceTimersByTime(400);
    });
    const tip = screen.getByTestId("relative-date-tip");
    expect(tip).toHaveTextContent("Last activity");
    expect(tip).toHaveTextContent("Mon 30 Nov 2026, 14:48:00");
    expect(tip).toHaveTextContent("Started");
    expect(tip).toHaveTextContent("Mon 30 Nov 2026, 14:00:03");
    // An instant still to come says so.
    expect(tip).toHaveTextContent("Ended");
    expect(tip).toHaveTextContent("—");
  });

  it("gives the exact date alone without other instants", () => {
    vi.useFakeTimers({ now });
    render(<RelativeDate at={at(new Date(2026, 10, 30, 14, 48))} focusable data-testid="d" />);
    fireEvent.focus(screen.getByTestId("d"));
    act(() => {
      vi.advanceTimersByTime(400);
    });
    expect(screen.getByTestId("relative-date-tip")).toHaveTextContent("Mon 30 Nov 2026, 14:48:00");
  });

  it("is no tab stop by default (a row, a button), and its tooltip opens on hover", () => {
    vi.useFakeTimers({ now });
    render(<RelativeDate at={at(new Date(2026, 10, 30, 14, 48))} data-testid="d" />);
    const el = screen.getByTestId("d");
    expect(el).not.toHaveAttribute("tabindex");
    fireEvent.pointerEnter(el);
    fireEvent.pointerMove(el);
    act(() => {
      vi.advanceTimersByTime(400);
    });
    expect(screen.getByTestId("relative-date-tip")).toHaveTextContent("Mon 30 Nov 2026, 14:48:00");
  });

  it("moves on with the clock", () => {
    vi.useFakeTimers({ now });
    render(<RelativeDate at={at(new Date(2026, 10, 30, 14, 59, 50))} data-testid="d" />);
    expect(screen.getByTestId("d")).toHaveTextContent("now");
    act(() => {
      vi.advanceTimersByTime(2 * 60_000);
    });
    expect(screen.getByTestId("d")).toHaveTextContent("2m");
  });
});
