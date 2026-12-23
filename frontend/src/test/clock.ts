import { vi } from "vitest";

/** The clock of the scenarios: it is 10:00 on 1 December 2026. */
export const NOW = new Date(2026, 11, 1, 10, 0, 0);
/** The instant `HH:MM[:SS]` of that day, as the daemon says it. */
export const at = (clock: string) => {
  const [h, m, s = 0] = clock.split(":").map(Number);
  return new Date(2026, 11, 1, h, m, s).toISOString();
};
/** The instant `HH:MM` of that day of December, or of November before it (`0` is 30 November). */
export const on = (day: number, clock = "10:00") => {
  const [h, m] = clock.split(":").map(Number);
  return new Date(2026, 11, day, h, m).toISOString();
};

/** Set it: every machine reads the same hours, on 24 hours, whatever its language. */
export function setClock() {
  vi.setSystemTime(NOW);
  const clock = Date.prototype.toLocaleTimeString;
  vi.spyOn(Date.prototype, "toLocaleTimeString").mockImplementation(function (this: Date, _, options) {
    return clock.call(this, "en-GB", options);
  });
}
