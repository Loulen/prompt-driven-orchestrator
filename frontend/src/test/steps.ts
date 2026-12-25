import { act, fireEvent, screen, within } from "@testing-library/react";
import { vi } from "vitest";
import { seen } from "./seen";

/**
 * The gestures of a scenario, over fake timers: each one leaves the screen settled. Time goes
 * by in slices, the page redrawn between them: what one wait starts can end in the same call.
 */
export async function settle(ms = 0) {
  for (let left = ms; left >= 0; left -= 100) await act(() => vi.advanceTimersByTimeAsync(Math.min(left, 100)));
}

export const at = (target: string | Element): HTMLElement => (typeof target === "string" ? screen.getByTestId(target) : (target as HTMLElement));
export const shown = (testId: string): boolean => screen.queryByTestId(testId) !== null;

export async function click(target: string | Element, init: object = {}) {
  fireEvent.click(at(target), init);
  await settle();
}
/** Types in a field, or takes a value of a native list: one it does not offer is refused, where jsdom would empty the list. */
export async function type(target: string | Element, value: string) {
  const field = at(target);
  if (field instanceof HTMLSelectElement && ![...field.options].some((o) => o.value === value)) throw new Error(`no option « ${value} » in ${field.id || field.getAttribute("aria-label")}`);
  fireEvent.change(field, { target: { value } });
  await settle();
}
/** A key where the focus is. `false` when the page kept the browser from acting on it. */
export async function press(key: string, init: object = {}, target: Element = document.activeElement ?? document.body) {
  const went = fireEvent.keyDown(target, { key, ...init });
  await settle();
  return went;
}

/** A whole press of the pointer, as a backdrop or a drag wants it: down, up, then the click. */
export async function tap(target: string | Element) {
  fireEvent.pointerDown(at(target));
  fireEvent.pointerUp(at(target));
  await click(target);
}
/** Opens a menu and takes one of its entries, gone once its closing is over. */
export async function pick(menu: string | Element, entry: string) {
  await click(menu);
  await click(entry);
  await settle(300);
}

/** What an element shows, hover included; `null` when it is not there. */
export const look = (target: string | Element, options: Parameters<typeof seen>[1] = {}): string[] | null =>
  typeof target === "string" && !shown(target) ? null : seen(at(target), { titles: true, sr: false, ...options });

/** Why a greyed control does nothing: the sentence it gives when pressed. */
export async function why(target: string | Element): Promise<string | null> {
  fireEvent.pointerDown(at(target));
  await settle();
  const sentence = screen.queryByRole("tooltip")?.textContent ?? null;
  fireEvent.blur(at(target));
  await settle();
  return sentence;
}

/** The control a person finds by its name, in the part of the page `within` says. */
export const control = (role: string, name: string | RegExp, area: string | Element = document.body): HTMLElement => within(at(area)).getByRole(role, { name });
/** Opens the kit's select `label` and takes `option`; returns the options it offered. */
export async function choose(label: string | RegExp, option?: string | RegExp, area?: string | Element): Promise<string[] | null> {
  await click(control("button", label, area));
  const list = screen.getByRole("listbox");
  const offered = look(list);
  if (option === undefined) await press("Escape", {}, list);
  else await click(control("option", option, list));
  return offered;
}
/** Types in a field and leaves it with a key, or by going elsewhere. */
export async function write(target: string | Element, value: string, leave: "Enter" | "Escape" | "blur" = "blur") {
  const field = at(target);
  field.focus();
  await type(field, value);
  if (leave === "blur") field.blur();
  else await press(leave, {}, field);
  await settle();
}
/** Gives a file to a file field. */
export async function give(target: string | Element, ...files: File[]) {
  fireEvent.change(at(target), { target: { files } });
  await settle();
}
/** What two looks at the same place do not share: `-` is gone, `+` is new. */
export function moved(before: string[] | null, after: string[] | null): string[] {
  const left = [...(before ?? [])];
  const added = (after ?? []).filter((line) => {
    const i = left.indexOf(line);
    if (i >= 0) left.splice(i, 1);
    return i < 0;
  });
  return [...left.map((l) => `- ${l}`), ...added.map((l) => `+ ${l}`)];
}
