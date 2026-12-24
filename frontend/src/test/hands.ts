import { act, fireEvent, screen } from "@testing-library/react";
import { settle } from "./daemon";

/** The hands of a person on a page whose daemon is in memory: each gesture lets the page work after it. */
export const settled = async () => (await settle(20), settle(20));
export const press = async (name: string | RegExp) => (fireEvent.click(screen.getByRole("button", { name })), settled());
export const tab = async (name: string | RegExp) => (fireEvent.click(screen.getByRole("tab", { name })), settled());
export const click = async (testId: string) => (fireEvent.click(screen.getByTestId(testId)), settled());
/** Whether the page left the key to the browser. */
export const key = (init: KeyboardEventInit, on: Element | Window = document.activeElement ?? window) => act(async () => fireEvent.keyDown(on, init));
export const type = async (field: Element, value: string) => (fireEvent.change(field, { target: { value } }), settled());
/** What the hover on `el` says. */
export async function hint(el: Element) {
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
  await settle(300);
  const said = screen.queryAllByRole("tooltip").map((tip) => tip.textContent);
  fireEvent.pointerLeave(el);
  await settle();
  return said;
}
