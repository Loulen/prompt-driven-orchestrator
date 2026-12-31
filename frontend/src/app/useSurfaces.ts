import { useCallback, useEffect, useRef, useState } from "react";
import { isLeaving, requestLeave } from "../shared/extensions/closeGuard";
import { closePage, leaveSettingsPage, usePages, type OpenPage } from "../shared/extensions/deepLink";
import { registerSettingsOpener } from "../shared/extensions/settingsOpener";
import type { Front } from "./frontLayer";
import type { SettingsPosition, StatsOpenIntent } from "../settings/components/SettingsSurface";

/** Whether `page` is a page of the top bar (`topbar/start`, `topbar/end`): a surface of its own. */
function isTopbarPage(page: OpenPage | null): boolean {
  return page?.location === "topbar/start" || page?.location === "topbar/end";
}

/**
 * Close the page of the top bar on screen, if one is, then `then`: through the page's close
 * guard (IIP-11), so `then` waits for its answer and never runs when the page stays.
 */
function leaveTopbarPage(then: () => void): void {
  requestLeave("topbar", () => {
    if (isTopbarPage(usePages.getState().open)) closePage();
    then();
  });
}

/**
 * The surfaces under the top bar (CORE-183): Settings, Stats and the pages of the top bar
 * (`ExtensionPageHost`), one open at a time. Opening one replaces the one on screen; the
 * icon of the open one toggles it shut.
 */
export function useSurfaces() {
  // #690: Settings and Stats are full-window surfaces on one shared shell, one open at a
  // time. `openSettings` / `openStats` are the single openers: the gear and the chart icon
  // call them bare, programmatic entries pass a position, which is applied by remounting
  // the surface (`key`). Settings lands where the user last was — its state survives a
  // close on purpose (page-session memory). Stats does the opposite (#819): it forgets
  // its settings on close, and owns that itself (see `StatsModal`).
  const [settingsOpen, setSettingsOpenState] = useState(false);
  // Read by the switches, which may run before a render (a page opened from the store).
  const settingsOpenRef = useRef(false);
  const setSettingsOpen = useCallback((open: boolean) => {
    settingsOpenRef.current = open;
    setSettingsOpenState(open);
  }, []);
  const [settingsEntry, setSettingsEntry] = useState<{ key: number; position?: SettingsPosition }>(
    { key: 0 },
  );
  // A position asked while Settings is on screen (API 0.61): the surface moves there in
  // place, its unsaved draft kept, rather than remounting on a new `key`.
  const [settingsNavigate, setSettingsNavigate] = useState<{ nonce: number; position: SettingsPosition } | null>(
    null,
  );
  const [statsOpen, setStatsOpen] = useState(false);
  // The Marketplace (CORE-456) is a surface of the same kind: it opens on Discover every
  // time, or on the extension a link names (« Open in the Marketplace »).
  const [marketplaceOpen, setMarketplaceOpen] = useState(false);
  const [marketplaceEntry, setMarketplaceEntry] = useState<{
    key: number;
    selection?: { source: string; id: string };
  }>({ key: 0 });
  // New Run and a surface can be open together: the last one opened is in front.
  const [front, setFront] = useState<Front>("surface");
  const raiseNewRun = useCallback(() => setFront("newRun"), []);
  const topbarPageOpen = usePages((s) => isTopbarPage(s.open));
  const [statsEntry, setStatsEntry] = useState<{ key: number; intent?: StatsOpenIntent }>({
    key: 0,
  });
  // Settings closes itself, behind its dirty-draft guard (CORE-183): a close asked from
  // outside bumps this, and the surface runs its own close. What waits for that close (the
  // surface switched to) runs once Settings is gone; « Keep editing » cancels it instead.
  const [settingsCloseRequest, setSettingsCloseRequest] = useState(0);
  const pending = useRef<{ then: () => void; cancel?: () => void } | null>(null);
  const leaveSettings = useCallback((then: () => void, cancel?: () => void) => {
    if (!settingsOpenRef.current) {
      then();
      return;
    }
    // It may ask a question: never from behind New Run.
    setFront("surface");
    // The close guard of the Settings' extension page waits for an answer (IIP-11): this
    // gesture is ignored, and what it already did is undone.
    if (isLeaving("settings")) {
      cancel?.();
      return;
    }
    pending.current = { then, cancel };
    setSettingsCloseRequest((n) => n + 1);
  }, []);
  /** Settings is gone (its ✕, Escape, or a close asked from outside): what waited runs. */
  const settingsClosed = useCallback(() => {
    setSettingsOpen(false);
    const waiting = pending.current;
    pending.current = null;
    waiting?.then();
  }, [setSettingsOpen]);
  /** The user kept editing: Settings stays, the switch that waited is undone. */
  const settingsCloseCancelled = useCallback(() => {
    const waiting = pending.current;
    pending.current = null;
    waiting?.cancel?.();
  }, []);
  const openSettings = useCallback(
    (position?: SettingsPosition) => {
      // From a page of the top bar, through its guard: Settings opens once the page is gone.
      leaveTopbarPage(() => {
        const show = () => {
          setFront("surface");
          setStatsOpen(false);
          setMarketplaceOpen(false);
          setSettingsOpen(true);
        };
        if (!position) {
          show();
          return;
        }
        // A position names a category of the core: it leaves an extension's page of the
        // Settings on screen, through its guard.
        requestLeave("settings", () => {
          leaveSettingsPage();
          // Already on screen (API 0.61): Settings moves to the position itself and keeps
          // its draft. A Projet to show (CORE-96) is read at mount only: it remounts.
          if (settingsOpenRef.current && !position.project) {
            setSettingsNavigate((current) => ({ nonce: (current?.nonce ?? 0) + 1, position }));
          } else {
            setSettingsEntry((entry) => ({ key: entry.key + 1, position }));
          }
          show();
        });
      });
    },
    [setSettingsOpen],
  );
  // The seam « open Settings » of the extensions (API 0.61) reaches this opener.
  useEffect(() => registerSettingsOpener((target) => openSettings(target as SettingsPosition)), [openSettings]);
  const openStats = useCallback(
    (intent?: StatsOpenIntent) => {
      // From Settings, through its guard: Stats opens once Settings is gone.
      leaveSettings(() => {
        // #819 — Stats opens on its defaults every time, so the entry is rebuilt on
        // every open: the intent of a programmatic entry (Settings › Diagnostics →
        // Cost › Pricing details) belongs to the open that carries it and must not
        // survive into the next bare one. The `key` bump covers the case where Stats
        // is already on screen, which no remount would otherwise reach. From a page of
        // the top bar, through its guard as well.
        leaveTopbarPage(() => {
          setStatsEntry((entry) => ({ key: entry.key + 1, intent }));
          setMarketplaceOpen(false);
          setFront("surface");
          setStatsOpen(true);
        });
      });
    },
    [leaveSettings],
  );
  const openMarketplace = useCallback(
    (selection?: { source: string; id: string }) => {
      // From Settings or a page of the top bar, through their guards.
      leaveSettings(() => {
        leaveTopbarPage(() => {
          setStatsOpen(false);
          setMarketplaceEntry((entry) => ({ key: entry.key + 1, selection }));
          setFront("surface");
          setMarketplaceOpen(true);
        });
      });
    },
    [leaveSettings],
  );
  /** The Marketplace's icon: opens it, or closes it. */
  const toggleMarketplace = useCallback(() => {
    if (marketplaceOpen) setMarketplaceOpen(false);
    else openMarketplace();
  }, [marketplaceOpen, openMarketplace]);
  /** Settings' icon: opens Settings, or, open, asks it to close. */
  const toggleSettings = useCallback(() => {
    if (settingsOpen) leaveSettings(() => {});
    else openSettings();
  }, [settingsOpen, leaveSettings, openSettings]);
  /** Stats' icon: opens Stats, or closes it. */
  const toggleStats = useCallback(() => {
    if (statsOpen) setStatsOpen(false);
    else openStats();
  }, [statsOpen, openStats]);
  /**
   * Back to the Workbench: every surface closes (a page of the top bar and Settings through
   * their guards), then `then`.
   */
  const closeSurfaces = useCallback(
    (then?: () => void) => {
      leaveTopbarPage(() => {
        setStatsOpen(false);
        setMarketplaceOpen(false);
        leaveSettings(() => then?.());
      });
    },
    [leaveSettings],
  );
  // A page of `settings/page` opened by its deep link (or by `openPage`): the
  // Settings surface shows it, so it opens; the surface picks the page itself.
  // A page of the top bar replaces Settings (through its guard: kept, the page closes)
  // and Stats.
  useEffect(() => {
    const show = (page: OpenPage | null, previous: OpenPage | null) => {
      // A page that only changes its path was not opened: it stays where it is.
      if (page && (page.key !== previous?.key || page.location !== previous.location)) setFront("surface");
      if (isTopbarPage(page)) {
        setStatsOpen(false);
        setMarketplaceOpen(false);
        leaveSettings(
          () => {},
          () => {
            if (usePages.getState().open === page) closePage();
          },
        );
        return;
      }
      if (page?.location !== "settings/page") return;
      setStatsOpen(false);
      setMarketplaceOpen(false);
      setSettingsOpen(true);
    };
    show(usePages.getState().open, null);
    return usePages.subscribe((state, previous) => {
      if (state.open !== previous.open) show(state.open, previous.open);
    });
  }, [leaveSettings, setSettingsOpen]);
  // The top bar's Settings and Stats icons: toggles, selected while their surface is open.
  const topBar = {
    onOpenSettings: toggleSettings,
    onOpenStats: toggleStats,
    onOpenMarketplace: toggleMarketplace,
    settingsOpen,
    statsOpen,
    marketplaceOpen,
  };
  return {
    topBar,
    front,
    surfaceOpen: settingsOpen || statsOpen || marketplaceOpen || topbarPageOpen,
    raiseNewRun,
    settingsOpen,
    setSettingsOpen,
    settingsEntry,
    settingsNavigate,
    statsOpen,
    setStatsOpen,
    statsEntry,
    marketplaceOpen,
    setMarketplaceOpen,
    marketplaceEntry,
    openMarketplace,
    openSettings,
    openStats,
    toggleSettings,
    toggleStats,
    settingsCloseRequest,
    settingsClosed,
    settingsCloseCancelled,
    closeSurfaces,
  };
}
