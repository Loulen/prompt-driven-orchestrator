import { cleanup, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { useMarketplaceStore } from "../marketplace/store/marketplaceStore";
import { useSourcesStore } from "../marketplace/store/sourcesStore";
import { useVersionChangeStore } from "../marketplace/store/versionChangeStore";
import { resetDiskHealth } from "../run/store/diskHealth";
import { forgetSessionProfileNames } from "../settings/model/profileNames";
import SettingsSurface from "../settings/components/SettingsSurface";
import { resetExtensions } from "../shared/extensions/store";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { settingsDaemon } from "./settingsDaemon";
import { seen } from "./seen";
import { at, click, look, settle } from "./steps";

type Props = Parameters<typeof SettingsSurface>[0];

/** Before and after each scenario: a fresh daemon and browser storage, on 2 January 2026 at 10:00 UTC. */
export function startSettings() {
  vi.useFakeTimers();
  vi.setSystemTime("2026-01-02T10:00:00Z");
  vi.stubEnv("TZ", "UTC");
  localStorage.clear();
  forgetSessionProfileNames();
  resetExtensions();
  useMarketplaceStore.setState({ listings: null, error: null });
  useSourcesStore.setState({ sources: null, error: null });
  useVersionChangeStore.setState({ pending: {}, refusals: {} });
  resetDiskHealth();
  return settingsDaemon();
}
export async function stopSettings() {
  // What the page still writes when it goes reaches the daemon, and not the next scenario.
  cleanup();
  await vi.advanceTimersByTimeAsync(0);
  resetExtensions();
  resetToasts();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
}

/**
 * Settings opened over `settingsDaemon()`. What it asks of the app around it (close, open
 * Stats, start a tour) is kept in order, and read once by `asked()`.
 */
export async function openSettings(over: Partial<Props> = {}) {
  const said: string[] = [];
  const say = (what: string) => (value?: unknown) => void said.push(value === undefined || typeof value === "function" ? what : `${what} ${JSON.stringify(value)}`);
  const asks = {
    onCloseCancelled: say("stays open"),
    onSaved: say("saved"),
    onOpenStats: say("open Stats"),
    onOpenMarketplace: say("open the Marketplace"),
    onOpenChangelog: say("open the changelog"),
    onRequestUpdate: say("update"),
    onStartTour: say("start tour"),
    onStartFullTour: say("start the full tour"),
  };
  let props: Props = { open: true, onClose: say("closed"), ...asks, ...over };
  const app = () => (
    <>
      <SettingsSurface {...props} />
      <Toaster />
    </>
  );
  const view = render(app());
  await settle(1);
  return {
    asked: () => said.splice(0),
    /** The app around Settings changes what it gives it. */
    async set(next: Partial<Props>) {
      props = { ...props, ...next };
      view.rerender(app());
      await settle(1);
    },
    unmount: view.unmount,
  };
}

export const go = (category: string) => click(`settings-category-${category}`);
export const page = (category: string) => look(`settings-page-${category}`);
export const section = (id: string) => look(`settings-section-body-${id}`);
/** What a row holds, without its name nor its help: its control, then its note. */
export const row = (id: string) => [...at(`setting-row-${id}`).querySelectorAll(".set-row__ctl, .set-row__note")].flatMap((part) => seen(part, { sr: false })).join(" ");
/** The help of a row, and where its value comes from. */
export const help = (id: string) => at(`setting-row-${id}`).querySelector(".set-row__name")!.getAttribute("title");
export const flip = (id: string) => click(at(`setting-row-${id}`).querySelector("[role=switch]")!);
export const toasts = () => screen.queryAllByTestId(/^toast-(info|success|warning|error)$/).map((toast) => `${toast.dataset.testid!.slice(6)}: ${toast.querySelector(".d-toast__text")!.textContent}`);
export const footer = () => look("settings-footer");
/** The ✕ of the window. */
export const close = () => click(document.querySelector("[aria-label='Close settings']")!);
/** The marks of an unsaved change, on the rail and in the column of sections. */
export const marks = () => screen.queryAllByTestId(/^settings-(category|section)-.*-dirty$/).map((mark) => mark.dataset.testid!.replace(/^settings-(\w+)-(.*)-dirty$/, "$1 $2"));
