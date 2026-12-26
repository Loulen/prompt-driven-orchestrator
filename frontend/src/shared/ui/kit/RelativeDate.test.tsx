// Dates and figures as the lists say them: short in a row, long in a detail, exact on hover.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { settle } from "../../../test/daemon";
import { table } from "../../../test/table";
import { fmtCost, fmtEdited, fmtUntil } from "../leftList/format";
import { RelativeDate } from "./RelativeDate";
import { exactDate, type Instant, relativeLong, relativeShort } from "./relativeDateFormat";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** Monday 30 November 2026, 15:00, on the reader's clock. */
const NOW = new Date(2026, 10, 30, 15, 0, 0);

it("says how long ago, in the short words of a row and the longer ones of a detail", () => {
  const at = (...[month, day, hour, minute = 0, second = 0, year = 2026]: number[]) => new Date(year, month - 1, day, hour, minute, second).toISOString();
  const cases: Record<string, [Instant | null | undefined, [string | null, string | null], Date?]> = {
    "59 s ago": [at(11, 30, 14, 59, 1), ["now", "just now"]],
    "a minute ago": [at(11, 30, 14, 59), ["1m", "1 min ago"]],
    "59 min ago": [at(11, 30, 14, 1), ["59m", "59 min ago"]],
    "an hour ago, as a number": [NOW.getTime() - 3_600_000, ["1h", "1 h ago"]],
    "this morning": [at(11, 30, 0, 10), ["14h", "14 h ago"]],
    "last evening, read at 2 in the night": [at(11, 29, 23), ["3h", "3 h ago"], new Date(2026, 10, 30, 2)],
    yesterday: [at(11, 29, 9), ["yesterday", "1 d ago"]],
    "last evening, 16 h ago": [at(11, 29, 23), ["yesterday", "16 h ago"]],
    "this week": [at(11, 27, 9), ["Fri", "3 d ago"]],
    "six days ago": [at(11, 24, 9), ["Tue", "6 d ago"]],
    "a week ago": [at(11, 23, 9), ["23 Nov", "7 d ago"]],
    "28 days ago": [at(11, 1, 16), ["1 Nov", "28 d ago"]],
    "more than a month": [at(10, 2, 9), ["2 Oct", "2 Oct"]],
    "last year": [at(10, 2, 9, 0, 0, 2025), ["2 Oct 2025", "2 Oct 2025"]],
    "a clock ahead of this one": [at(11, 30, 16), ["now", "just now"]],
    none: [null, [null, null]],
    "not yet": [undefined, [null, null]],
    empty: ["", [null, null]],
    unreadable: ["not a date", [null, null]],
  };
  const read = Object.entries(cases).map(([name, [t, , now = NOW]]) => [name, [relativeShort(t, now), relativeLong(t, now)]]);
  expect(Object.fromEntries(read)).toEqual(Object.fromEntries(Object.entries(cases).map(([name, [, said]]) => [name, said])));
  expect([exactDate(at(11, 30, 14, 5, 9)), exactDate("nope"), exactDate(null)]).toEqual(["Mon 30 Nov 2026, 14:05:09", null, null]);
});

it("a date on the page: its instant, its fallback, the exact dates on hover or focus, and it moves on with the clock", async () => {
  vi.useFakeTimers({ now: NOW });
  const at = new Date(2026, 10, 30, 14, 48).toISOString();
  const dates = [
    { label: "Last activity", at },
    { label: "Started", at: new Date(2026, 10, 30, 14, 0, 3).toISOString() },
    { label: "Ended", at: null },
  ];
  render(
    <>
      <RelativeDate at={at} data-testid="row" data-kind="run" className="mine" />
      <RelativeDate at={at} form="long" dates={dates} focusable data-testid="detail" />
      <RelativeDate at={Date.parse(at)} data-testid="number" />
      <RelativeDate at={null} fallback="—" data-testid="none" data-kind="run" />
      <RelativeDate at={null} data-testid="nothing" />
    </>,
  );
  const row = screen.getByTestId("row");
  const detail = screen.getByTestId("detail");
  const said = () => [row, detail, screen.getByTestId("number"), screen.getByTestId("none")].map((el) => el.textContent);
  expect([said(), screen.queryByTestId("nothing")]).toEqual([["12m", "12 min ago", "12m", "—"], null]);
  expect([row.tagName, row.className, row.dataset.kind, screen.getByTestId("none").dataset.kind]).toEqual(["TIME", "d-reldate mine", "run", "run"]);
  expect([row, detail, screen.getByTestId("number")].map((el) => el.getAttribute("datetime"))).toEqual([at, at, at]);
  // In a row, the row is the tab stop.
  expect([row, detail].map((el) => el.getAttribute("tabindex"))).toEqual([null, "0"]);

  const tip = () => [...screen.getByTestId("relative-date-tip").children].map((el) => el.textContent);
  fireEvent.pointerEnter(row);
  fireEvent.pointerMove(row);
  await settle(300);
  expect(tip()).toEqual(["Mon 30 Nov 2026, 14:48:00"]);
  fireEvent.pointerLeave(row);
  fireEvent.focus(detail);
  await settle(300);
  expect(tip()).toEqual(["Last activity", "Mon 30 Nov 2026, 14:48:00", "Started", "Mon 30 Nov 2026, 14:00:03", "Ended", "—"]);

  await settle(3 * 60_000);
  expect(said()).toEqual(["15m", "15 min ago", "15m", "—"]);
});

it("the figures of a row: the time to a fire, a cost, a day", () => {
  const now = Date.parse("2026-10-28T12:00:00Z");
  const T = (hour: string) => `2026-10-28T${hour}:00Z`;
  table({ minutes: [T("12:05"), "5m"], hours: ["2026-10-29T04:00:00Z", "16h"], days: ["2026-10-31T12:00:00Z", "3d"], past: [T("11:00"), "now"], unreadable: ["x", ""] }, (iso: string) => fmtUntil(iso, now));
  expect([fmtCost(0.4141), fmtCost(12)]).toEqual(["$0.41", "$12.00"]);
  expect([fmtEdited("2026-10-25T10:00:00Z"), fmtEdited(null), fmtEdited("x")]).toEqual(["25 Oct", "", ""]);
});
