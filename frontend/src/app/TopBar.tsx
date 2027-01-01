import { House, Moon, Plus, Store, Sun } from "lucide-react";
import type { DecorationContext } from "../shared/extensions/contract";
import ExtensionAppBanner from "../shared/extensions/ExtensionAppBanner";
import ExtensionBanner from "../shared/extensions/ExtensionBanner";
import ExtensionDecorations from "../shared/extensions/ExtensionDecorations";
import ExtensionNavigation from "../shared/extensions/ExtensionNavigation";
import ExtensionPageHost from "../shared/extensions/ExtensionPageHost";
import { useSettingsAttention } from "../shared/extensions/pageCounter";
import ExtensionTopbarEnd from "../shared/extensions/ExtensionTopbarEnd";
import { BrandMark } from "../shared/ui/brand/BrandMark";
import { SettingsIcon, StatsIcon } from "../shared/ui/brand/AccentIcons";
import { IconButton, Tooltip } from "../shared/ui/kit";
import { useTheme } from "../hooks/useTheme";
import { whyNoRunAnywhere } from "../run/model/runCreationRights";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import { useDiskHealth } from "../run/store/diskHealth";
import { diskHealthAppBanner } from "../run/components/diskHealthAppBanner";
import CommandField from "./palette/CommandField";
import CommandPalette from "./palette/CommandPalette";
import BugReportHost from "../platform/components/bugReport/BugReportHost";
import SupportAgent from "../session/components/support/SupportAgent";

/** What `topbar/account` adds to the base context: no item. */
const ACCOUNT_ITEM: Omit<DecorationContext, "location" | "run" | "project"> = { entity: null };

/**
 * The app's top bar, 36 px: the mark of the Marque, the extensions' `topbar/start`
 * entries, the command field in the middle, then the right-hand group: Home and
 * the extensions' `topbar/end` icons, New run, the Marketplace, Stats, the Dark mode, Settings (CORE-373), and the
 * extensions' `topbar/account` components (an avatar menu, say). Under it, the
 * disk banner at `critical` (CORE-396) then the extensions' application
 * banners (`app/banner`, full width, on every screen),
 * the banner of the extensions whose interface could not be loaded, and the
 * extension page open (by its entry or its deep link), under the bar like
 * Settings and Stats (CORE-183); over everything, the command palette, and
 * the Bug report window it opens.
 *
 * No entry of the page mode (CORE-481): the switch between the Mode Chat and
 * the Mode Canvas is the Run's own (its toolbar, the head of the thread).
 *
 * The entry of the surface open under the bar is selected (`aria-pressed`): a
 * second click on it closes the surface, another entry replaces it. The mark
 * and Home lead to the home (CONTEXT.md « Sélection »): whatever is open under
 * the bar closes, and nothing stays selected.
 */
export default function TopBar({
  onOpenSettings,
  onOpenStats,
  onOpenMarketplace,
  marketplaceBadge,
  settingsOpen = false,
  statsOpen = false,
  marketplaceOpen = false,
  onNewRun,
  onHome,
}: {
  /** Settings' icon: opens Settings, or closes it when it is open. */
  onOpenSettings: () => void;
  /** Stats' icon: opens Stats, or closes it when it is open. */
  onOpenStats: () => void;
  /** The Marketplace's icon: opens it, or closes it. Absent: no Marketplace in the bar. */
  onOpenMarketplace?: () => void;
  /** Installed extensions with an update available: the icon's count. */
  marketplaceBadge?: number;
  settingsOpen?: boolean;
  statsOpen?: boolean;
  marketplaceOpen?: boolean;
  /** Absent: no New run in the bar. */
  onNewRun?: () => void;
  /** The mark and Home: back to the home. Absent: a decorative mark, no Home. */
  onHome?: () => void;
}) {
  const diskBanner = diskHealthAppBanner(useDiskHealth());
  return (
    <>
      <header className="sh-tb" data-testid="topbar">
        {onHome ? (
          <Tooltip label="Home">
            <button
              type="button"
              className="sh-tb__mark sh-tb__mark--home"
              aria-label="Home"
              onClick={onHome}
              data-testid="topbar-mark-home"
            >
              <BrandMark size={16} decorative />
            </button>
          </Tooltip>
        ) : (
          <span className="sh-tb__mark">
            <BrandMark size={16} />
          </span>
        )}

        {/* ADR-0081: the extensions' `topbar/start` entries (none without extension). */}
        <ExtensionNavigation />

        <div className="sh-tb__mid">
          <CommandField />
        </div>

        <div className="sh-tb__end">
          {/* Home, at the head of the extensions' `topbar/end` icons (#29), before the core's. */}
          {onHome && <IconButton icon={House} label="Home" onClick={onHome} data-testid="topbar-home" />}
          <ExtensionTopbarEnd />
          {onNewRun && <NewRunButton onNewRun={onNewRun} />}
          {onOpenMarketplace && (
            <IconButton
              icon={Store}
              label="Marketplace"
              pressed={marketplaceOpen}
              badge={marketplaceBadge || null}
              className="sh-tb__surface"
              onClick={onOpenMarketplace}
              data-testid="open-marketplace"
            />
          )}
          <IconButton
            icon={StatsIcon}
            label="Stats"
            pressed={statsOpen}
            className="sh-tb__surface"
            onClick={onOpenStats}
            data-testid="open-stats"
          />
          <DarkModeToggle />
          <SettingsButton open={settingsOpen} onClick={onOpenSettings} />
          {/* 0.8: the `topbar/account` components, at the far right (none without extension). */}
          <ExtensionDecorations<DecorationContext>
            location="topbar/account"
            extra={ACCOUNT_ITEM}
            className="sh-tb__account flex-nowrap"
          />
        </div>
      </header>
      {/* `app/banner`: the core's disk banner, then the extensions' full-width banners, nothing when none shows. */}
      <ExtensionAppBanner core={diskBanner} />
      {/* ADR-0081: a UI bundle built for another React is not loaded: the banner says so. */}
      <ExtensionBanner />
      <ExtensionPageHost />
      <CommandPalette />
      <BugReportHost />
      <SupportAgent />
    </>
  );
}

/** New run, greyed with its reason when no Projet allows creating a Run (CORE-5, the kit's `disabledReason`: CORE-205). */
function NewRunButton({ onNewRun }: { onNewRun: () => void }) {
  const noRunReason = useRunCreationRightsStore((s) => whyNoRunAnywhere(s.rights));
  return (
    <IconButton
      icon={Plus}
      label="New run"
      disabledReason={noRunReason}
      onClick={onNewRun}
      data-testid="topbar-new-run"
    />
  );
}

/** Settings, with what the extensions' pages there ask attention for (contract 1.10). */
function SettingsButton({ open, onClick }: { open: boolean; onClick: () => void }) {
  const { count, detail } = useSettingsAttention();
  return (
    <IconButton
      icon={SettingsIcon}
      label="Settings"
      aria-label={count ? `Settings, ${count}` : "Settings"}
      description={count ? detail : undefined}
      badge={count || null}
      pressed={open}
      className="sh-tb__surface"
      onClick={onClick}
      data-testid="open-settings"
    />
  );
}

/** Switches the Dark mode (ADR-0093); the Theme is chosen in Settings › Interface. */
function DarkModeToggle() {
  const { mode, toggleMode } = useTheme();
  const dark = mode === "dark";
  return (
    <IconButton
      icon={dark ? Sun : Moon}
      label={dark ? "Dark mode off" : "Dark mode on"}
      // A toggle: its state on `aria-pressed`, under a name that does not move.
      aria-label="Dark mode"
      pressed={dark}
      className="sh-tb__mode"
      onClick={toggleMode}
      data-testid="dark-mode-toggle"
    />
  );
}
