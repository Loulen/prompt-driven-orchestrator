import type { useSurfaces } from "./useSurfaces";
import type { ProjectsSource } from "../settings/components/settingsSurface/ProjectsSections";
import type { AppearanceEntities } from "../settings/components/settingsSurface/surfaceProps";
import { lazyView } from "../shared/lib/lazyView";
import AppLayer from "./AppLayer";

const StatsModal = lazyView(() => import("../stats/components/StatsModal"), { shownWhen: (p) => p.open, closedBy: (p) => p.onClose });
const MarketplaceSurface = lazyView(() => import("../marketplace/components/MarketplaceSurface"), { shownWhen: (p) => p.open, closedBy: (p) => p.onClose });
const SettingsSurface = lazyView(() => import("../settings/components/SettingsSurface"), { shownWhen: (p) => p.open, closedBy: (p) => p.onClose });

interface Props {
  surfaces: ReturnType<typeof useSurfaces>;
  /** Behind New Run, opened over it. */
  behind: boolean;
  liveSessions: number;
  onSessionsSaved: () => void;
  onOpenChangelog: () => void;
  onRequestUpdate: () => void;
  onStartTour: (id: string) => void;
  onStartFullTour: () => void;
  /** CORE-96: Settings › Projects reads the live Projets and counts the Runs. */
  projects: ProjectsSource;
  /** The live Runs and Triggers the previews of Settings › Appearance show. */
  entities: AppearanceEntities;
}

/** Settings, Stats (#690) and the Marketplace (CORE-456), opened under the top bar (CORE-183), one open at a time. */
export default function AppSurfaces({
  surfaces,
  behind,
  liveSessions,
  onSessionsSaved,
  onOpenChangelog,
  onRequestUpdate,
  onStartTour,
  onStartFullTour,
  projects,
  entities,
}: Props) {
  const intent = surfaces.statsEntry.intent;
  return (
    // Behind, still drawn: under the scrim of New Run (z-index 50), over the workbench.
    <AppLayer behind={behind} behindClassName="relative z-[45]" data-testid="surfaces-layer">
      <SettingsSurface
        // #717: keys MUST be namespaced per sibling — two always-mounted siblings sharing a
        // bare numeric key (both started at 0) collide in React 19's mapRemainingChildren,
        // which keys its lookup map by fiber.key alone; the wrong fiber wins the update and
        // the surface becomes permanently unclosable.
        key={"settings-" + surfaces.settingsEntry.key}
        open={surfaces.settingsOpen}
        onClose={surfaces.settingsClosed}
        closeRequest={surfaces.settingsCloseRequest}
        onCloseCancelled={surfaces.settingsCloseCancelled}
        liveSessions={liveSessions}
        onSaved={onSessionsSaved}
        initialPosition={surfaces.settingsEntry.position}
        navigateRequest={surfaces.settingsNavigate}
        onOpenStats={surfaces.openStats}
        onOpenMarketplace={surfaces.openMarketplace}
        // « What's new » and « Update » leave Settings first, through its draft
        // guard (the surface closes, then calls them): their modals open over the
        // app (`UpdateModals`, mounted after this), never under it.
        onOpenChangelog={onOpenChangelog}
        onRequestUpdate={onRequestUpdate}
        onStartTour={onStartTour}
        onStartFullTour={onStartFullTour}
        projects={projects}
        entities={entities}
      />
      <MarketplaceSurface
        // #717: sibling keys must never collide.
        key={"marketplace-" + surfaces.marketplaceEntry.key}
        open={surfaces.marketplaceOpen}
        onClose={() => surfaces.setMarketplaceOpen(false)}
        initialSelection={surfaces.marketplaceEntry.selection}
        onOpenSettings={surfaces.openSettings}
      />
      <StatsModal
        // #717: see the SettingsSurface key above — sibling keys must never collide.
        key={"stats-" + surfaces.statsEntry.key}
        open={surfaces.statsOpen}
        onClose={() => surfaces.setStatsOpen(false)}
        initialTab={intent?.tab === "cost" ? "cost" : undefined}
        initialPricingOpen={intent?.tab === "cost" ? intent.pricingOpen : undefined}
        initialExtensionTab={intent?.tab === "extension" ? { key: intent.key, path: intent.path } : undefined}
      />
    </AppLayer>
  );
}
