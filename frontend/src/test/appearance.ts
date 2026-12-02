/**
 * Test helper: this browser's copy of the Apparence holds `elements` (element id →
 * shown), read at the next render; put back to the defaults when the test ends.
 */
import { onTestFinished } from "vitest";
import { resetAppearance } from "../hooks/useAppearance";
import { ELEMENTS_STORAGE_KEY, NODE_PANEL_CONVERSATION } from "../lib/appearance";

export function withElements(elements: Record<string, boolean>): void {
  localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify(elements));
  resetAppearance();
  onTestFinished(() => {
    localStorage.removeItem(ELEMENTS_STORAGE_KEY);
    resetAppearance();
  });
}

/**
 * Test helper: this browser's Apparence opens a node's panel on its Terminal
 * (CORE-363), for the tests about the terminal; read at the next render.
 */
export function pinTerminalPanel(): void {
  localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify({ [NODE_PANEL_CONVERSATION]: false }));
  resetAppearance();
}

/**
 * Test helper: this browser's Apparence opens a node's panel on its
 * Conversation, the Terminal being the default; read at the next render.
 */
export function pinConversationPanel(): void {
  localStorage.setItem(ELEMENTS_STORAGE_KEY, JSON.stringify({ [NODE_PANEL_CONVERSATION]: true }));
  resetAppearance();
}
