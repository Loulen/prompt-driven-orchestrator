import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { requestLeave, resetCloseGuards, setCloseGuard } from "../shared/extensions/closeGuard";
import { navigatePage, openPage, resetPages, syncWithAddress, usePages } from "../shared/extensions/deepLink";
import { openSettings } from "../shared/extensions/settingsOpener";
import { useSurfaces } from "./useSurfaces";

afterEach(() => {
  resetCloseGuards();
  resetPages();
  window.history.replaceState(null, "", "/");
});

describe("useSurfaces and the pages of the Settings", () => {
  it("opens Settings, closing Stats, when a `settings/page` page opens", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openStats());
    expect(result.current.statsOpen).toBe(true);
    act(() => openPage({ key: "test:settings-page", extension: "test", location: "settings/page", path: "" }));
    expect(result.current.settingsOpen).toBe(true);
    expect(result.current.statsOpen).toBe(false);
  });

  it("opens Settings at mount on a deep link already followed", () => {
    openPage({ key: "test:settings-page", extension: "test", location: "settings/page", path: "x" });
    const { result } = renderHook(() => useSurfaces());
    expect(result.current.settingsOpen).toBe(true);
  });

  it("leaves Settings closed for a full-window page", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => openPage({ key: "test:page", extension: "test", location: "topbar/end", path: "" }));
    expect(result.current.settingsOpen).toBe(false);
  });
});

describe("useSurfaces: one surface under the top bar at a time (CORE-183)", () => {
  const page = { key: "test:page", extension: "test", location: "topbar/end", path: "" } as const;

  it("closes Stats when a page of the top bar opens", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openStats());
    act(() => openPage({ ...page, location: "topbar/start" }));
    expect(result.current.statsOpen).toBe(false);
  });

  it("closes the page of the top bar on screen when Settings or Stats opens", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => openPage(page));
    act(() => result.current.openSettings());
    expect(usePages.getState().open).toBeNull();
    expect(result.current.settingsOpen).toBe(true);
    act(() => result.current.settingsClosed());
    act(() => openPage(page));
    act(() => result.current.openStats());
    expect(usePages.getState().open).toBeNull();
    expect(result.current.statsOpen).toBe(true);
  });

  it("toggles Stats: a second click closes it", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.toggleStats());
    expect(result.current.statsOpen).toBe(true);
    act(() => result.current.toggleStats());
    expect(result.current.statsOpen).toBe(false);
  });

  it("toggles Settings: a second click asks the surface to close, through its own guard", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.toggleSettings());
    expect(result.current.settingsOpen).toBe(true);
    const before = result.current.settingsCloseRequest;
    act(() => result.current.toggleSettings());
    // The surface closes itself (its dirty draft may ask first): still open here.
    expect(result.current.settingsOpen).toBe(true);
    expect(result.current.settingsCloseRequest).toBe(before + 1);
    act(() => result.current.settingsClosed());
    expect(result.current.settingsOpen).toBe(false);
  });

  it("toggling Settings from Stats switches surfaces", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.toggleStats());
    act(() => result.current.toggleSettings());
    expect(result.current.statsOpen).toBe(false);
    expect(result.current.settingsOpen).toBe(true);
  });

  it("switches from Settings to Stats once Settings has closed through its guard", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openSettings());
    const before = result.current.settingsCloseRequest;
    act(() => result.current.toggleStats());
    expect(result.current.settingsCloseRequest).toBe(before + 1);
    expect(result.current.statsOpen).toBe(false);
    act(() => result.current.settingsClosed());
    expect(result.current.settingsOpen).toBe(false);
    expect(result.current.statsOpen).toBe(true);
  });

  it("kept editing, Settings stays and the switch is undone", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openSettings());
    act(() => result.current.toggleStats());
    act(() => result.current.settingsCloseCancelled());
    // Settings closed later by its ✕: Stats does not follow.
    act(() => result.current.settingsClosed());
    expect(result.current.statsOpen).toBe(false);
  });

  it("a page of the top bar replaces Settings through its guard; kept editing, the page closes", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openSettings());
    const before = result.current.settingsCloseRequest;
    act(() => openPage(page));
    expect(result.current.settingsCloseRequest).toBe(before + 1);
    act(() => result.current.settingsCloseCancelled());
    expect(usePages.getState().open).toBeNull();
    expect(result.current.settingsOpen).toBe(true);
    // Answered by closing: the page stays.
    act(() => openPage(page));
    act(() => result.current.settingsClosed());
    expect(usePages.getState().open?.key).toBe("test:page");
    expect(result.current.settingsOpen).toBe(false);
  });

  it("closes every surface at once, then runs what waited for it", () => {
    const { result } = renderHook(() => useSurfaces());
    const then = vi.fn();
    act(() => result.current.openStats());
    act(() => result.current.closeSurfaces(then));
    expect(result.current.statsOpen).toBe(false);
    expect(then).toHaveBeenCalledTimes(1);
    act(() => openPage(page));
    act(() => result.current.closeSurfaces());
    expect(usePages.getState().open).toBeNull();
    // Over Settings, only once Settings is gone.
    act(() => result.current.openSettings());
    act(() => result.current.closeSurfaces(then));
    expect(then).toHaveBeenCalledTimes(1);
    act(() => result.current.settingsClosed());
    expect(then).toHaveBeenCalledTimes(2);
  });
});

describe("useSurfaces: the close guard of a page of the top bar (IIP-11)", () => {
  const page = { key: "test:page", extension: "test", location: "topbar/end", path: "" } as const;

  /** The page on screen, guarded by `guard`. */
  function guarded(guard: () => boolean | Promise<boolean>) {
    act(() => openPage(page));
    setCloseGuard("topbar", {}, guard);
  }

  it("asks the guard before Settings or Stats opens; false keeps the page and nothing opens", () => {
    const { result } = renderHook(() => useSurfaces());
    const guard = vi.fn(() => false);
    guarded(guard);
    act(() => result.current.openSettings());
    act(() => result.current.openStats());
    act(() => result.current.toggleSettings());
    expect(guard).toHaveBeenCalledTimes(3);
    expect(usePages.getState().open?.key).toBe("test:page");
    expect(result.current.settingsOpen).toBe(false);
    expect(result.current.statsOpen).toBe(false);
  });

  it("goes on with the gesture once an asynchronous guard answers true", async () => {
    const { result } = renderHook(() => useSurfaces());
    let answer!: (value: boolean) => void;
    guarded(() => new Promise<boolean>((resolve) => (answer = resolve)));
    act(() => result.current.openSettings({ category: "agents" }));
    expect(usePages.getState().open?.key).toBe("test:page");
    expect(result.current.settingsOpen).toBe(false);
    await act(async () => answer(true));
    expect(usePages.getState().open).toBeNull();
    expect(result.current.settingsOpen).toBe(true);
    expect(result.current.settingsEntry.position).toEqual({ category: "agents" });
  });

  it("opens Stats once the guard lets the page go", () => {
    const { result } = renderHook(() => useSurfaces());
    guarded(() => true);
    act(() => result.current.toggleStats());
    expect(usePages.getState().open).toBeNull();
    expect(result.current.statsOpen).toBe(true);
  });

  it("back to the Workbench: kept, nothing runs; let go, the page closes and what waited runs", () => {
    const { result } = renderHook(() => useSurfaces());
    let answer = false;
    guarded(() => answer);
    const then = vi.fn();
    act(() => result.current.closeSurfaces(then));
    expect(then).not.toHaveBeenCalled();
    expect(usePages.getState().open?.key).toBe("test:page");
    answer = true;
    act(() => result.current.closeSurfaces(then));
    expect(then).toHaveBeenCalledTimes(1);
    expect(usePages.getState().open).toBeNull();
  });

  it("asks the guard of the Settings' page before a programmatic entry names a category", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => openPage({ key: "test:prefs", extension: "test", location: "settings/page", path: "" }));
    expect(result.current.settingsOpen).toBe(true);
    let answer = false;
    setCloseGuard("settings", {}, () => answer);
    act(() => result.current.openSettings({ category: "agents" }));
    expect(usePages.getState().open?.key).toBe("test:prefs");
    expect(result.current.settingsNavigate).toBeNull();
    answer = true;
    act(() => result.current.openSettings({ category: "agents" }));
    expect(usePages.getState().open).toBeNull();
    // Settings is open: it moves in place (API 0.61), no remount.
    expect(result.current.settingsNavigate?.position).toEqual({ category: "agents" });
  });

  it("ignores a switch while the guard of the Settings' page waits, and undoes the page it opened", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openSettings());
    setCloseGuard("settings", {}, () => new Promise<boolean>(() => {}));
    // The Settings' ✕: the guard waits for the page's confirmation.
    requestLeave("settings", () => {});
    const before = result.current.settingsCloseRequest;
    act(() => result.current.toggleStats());
    act(() => openPage(page));
    expect(result.current.settingsCloseRequest).toBe(before);
    expect(usePages.getState().open).toBeNull();
    act(() => result.current.settingsClosed());
    expect(result.current.statsOpen).toBe(false);
  });

  it("leaves the browser's Back unguarded", () => {
    renderHook(() => useSurfaces());
    const guard = vi.fn(() => false);
    guarded(guard);
    // Back: the address no longer names the page, and the page follows it.
    act(() => {
      window.history.replaceState(null, "", "/");
      syncWithAddress();
    });
    expect(guard).not.toHaveBeenCalled();
    expect(usePages.getState().open).toBeNull();
  });
});

describe("useSurfaces: Settings opened on a position (API 0.61)", () => {
  it("remounts a closed Settings on the position, moves an open one in place", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => result.current.openSettings({ category: "extensions", section: "test:settings" }));
    expect(result.current.settingsOpen).toBe(true);
    const entry = result.current.settingsEntry;
    expect(entry.position).toEqual({ category: "extensions", section: "test:settings" });

    act(() => result.current.openSettings({ category: "agents" }));
    // No remount: the surface keeps its draft and moves itself.
    expect(result.current.settingsEntry).toBe(entry);
    expect(result.current.settingsNavigate).toEqual({ nonce: 1, position: { category: "agents" } });
    act(() => result.current.openSettings({ category: "system" }));
    expect(result.current.settingsNavigate?.nonce).toBe(2);
  });

  it("is what `openSettings` of the extensions reaches, while mounted", () => {
    const { result, unmount } = renderHook(() => useSurfaces());
    let answer = false;
    act(() => {
      answer = openSettings({ category: "extensions" });
    });
    expect(answer).toBe(true);
    expect(result.current.settingsOpen).toBe(true);
    expect(result.current.settingsEntry.position).toEqual({ category: "extensions" });
    unmount();
    expect(openSettings({ category: "extensions" })).toBe(false);
  });
});

describe("useSurfaces: the last one opened is in front of New Run, or behind it", () => {
  const page = { key: "test:page", extension: "test", location: "topbar/end", path: "" } as const;
  const settingsPage = { key: "test:settings-page", extension: "test", location: "settings/page", path: "" } as const;
  type Surfaces = ReturnType<typeof useSurfaces>;

  it.each<[string, (surfaces: Surfaces) => void]>([
    ["Settings", (s) => s.openSettings()],
    ["Settings at a position", (s) => s.openSettings({ category: "sandbox", section: "staging-profiles" })],
    ["Stats", (s) => s.openStats()],
    ["the Marketplace", (s) => s.openMarketplace()],
    ["a page of the top bar", () => openPage(page)],
    ["a page of the Settings", () => openPage(settingsPage)],
  ])("%s, opened after New Run, comes in front", (_name, open) => {
    const { result } = renderHook(() => useSurfaces());
    expect(result.current.surfaceOpen).toBe(false);
    act(() => result.current.raiseNewRun());
    expect(result.current.front).toBe("newRun");
    act(() => open(result.current));
    expect(result.current.front).toBe("surface");
    expect(result.current.surfaceOpen).toBe(true);
    // New Run opened again over it.
    act(() => result.current.raiseNewRun());
    expect(result.current.front).toBe("newRun");
    expect(result.current.surfaceOpen).toBe(true);
  });

  it("a page that only changes its path stays behind New Run", () => {
    const { result } = renderHook(() => useSurfaces());
    act(() => openPage(page));
    act(() => result.current.raiseNewRun());
    act(() => navigatePage("item/2"));
    expect(result.current.front).toBe("newRun");
  });

  it("asked to close, Settings comes in front with its question; kept, what waited never runs", () => {
    const { result } = renderHook(() => useSurfaces());
    const then = vi.fn();
    act(() => result.current.openSettings());
    act(() => result.current.raiseNewRun());
    act(() => result.current.closeSurfaces(then));
    expect(result.current.front).toBe("surface");
    act(() => result.current.settingsCloseCancelled());
    expect(result.current.settingsOpen).toBe(true);
    expect(then).not.toHaveBeenCalled();

    act(() => result.current.closeSurfaces(then));
    act(() => result.current.settingsClosed());
    expect(result.current.surfaceOpen).toBe(false);
    expect(then).toHaveBeenCalledTimes(1);
  });
});
