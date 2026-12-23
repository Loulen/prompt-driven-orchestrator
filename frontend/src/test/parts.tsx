import { cleanup, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import { useGestureRightsStore } from "../run/store/gestureRightsStore";
import { resetExtensions } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import { setClock } from "./clock";
import { type Asked, fakeDaemon, type FakeDaemon } from "./daemon";
import { seen } from "./seen";

/**
 * A small part of the app alone on screen, over a daemon in memory: what the scenarios of the banners, of the
 * status bar and of the canvas' windows share. It is 10:00 on 1 December 2026.
 */
export let daemon: FakeDaemon;
/** The refused gestures, by the sentence of the refusal: `r1 cancel_run`. */
export let denied: Record<string, string>;

export function aroundEachPart(routes: Record<string, unknown> = {}) {
  beforeEach(() => {
    localStorage.clear();
    denied = {};
    daemon = fakeDaemon({
      "GET /ext": [],
      "POST /authorize": ({ body }: Asked) => ({
        decisions: (body as { operations: { verb: { action: string }; target: string }[] }).operations.map(({ verb, target }) => {
          const sentence = denied[`${target} ${verb.action}`];
          return sentence ? { decision: "deny", reason: "policy", sentence } : { decision: "allow" };
        }),
      }),
      ...routes,
    });
    setClock();
  });
  afterEach(() => {
    cleanup();
    resetToasts();
    resetExtensions();
    window.history.replaceState(null, "", "/");
    for (const store of [useGestureRightsStore, useEditStore]) store.setState(store.getInitialState() as never, true);
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    expect(daemon.unknown.join()).toBe("");
  });
}

/** The whole page, what the hover says included; the toasts apart. */
export const page = () => seen(document.body, { titles: true });
/** What was asked of the daemon, but the rights. */
export const sent = () => daemon.asked(/^(POST|PUT|DELETE) (?!\/authorize)/);
export const toasts = () => screen.queryAllByTestId(/^toast-(success|error|info)/).map((toast) => seen(toast).join(" "));
