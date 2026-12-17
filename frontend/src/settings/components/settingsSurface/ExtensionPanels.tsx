import { useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { createPortal } from "react-dom";
import ExtensionBoundary from "../../../shared/extensions/ExtensionBoundary";
import ExtensionIcon from "../../../shared/extensions/ExtensionIcon";
import {
  useContributions,
  useLocationContext,
  useSettingsPages,
  useSettingsPanels,
} from "../../../shared/extensions/catalogue";
import { openPage } from "../../../shared/extensions/deepLink";
import InstalledSection from "../installed/InstalledSection";
import SourcesSection from "../sources/SourcesSection";
import { PageContext } from "./search";
import type { ExtensionEntry } from "../../../shared/generated/ExtensionEntry";
import Section from "./Section";

/**
 * The `settings` location (the 0.1 settings-panel slot): the Extensions page of the
 * Settings surface, one section per contribution, headed like the core's sections with the
 * extension that added it and the « saves as you go » mark — each saves the way its
 * extension decides, never with the instance form. Its sections are listed in the
 * surface's section column (`navSlot`) while it is on screen. A programmatic entry
 * (`openSettings` of the extensions, API 0.61) lands on one of its sections, pulsed.
 */
export default function ExtensionPanels({
  active,
  navSlot,
  onOpenPage,
  onOpenScreen,
  onOpenMarketplace,
  initialSection,
  landing = 0,
}: {
  active: boolean;
  navSlot?: HTMLElement | null;
  /** The section to land on: `installed`, `sources`, or a contribution's key. */
  initialSection?: string;
  /** Bumped by each programmatic entry: land on `initialSection` again. */
  landing?: number;
  /** Show the settings page `key` of an extension (the cog of its row). */
  onOpenPage: (key: string) => void;
  /** Leave the Settings for an extension's own screen (the toast's « Open »). */
  onOpenScreen: () => void;
  /** « Open in the Marketplace » on a row of Installed. */
  onOpenMarketplace?: (selection: { source: string; id: string }) => void;
}) {
  const panels = useSettingsPanels();
  const pages = useSettingsPages();
  const context = useLocationContext("settings");
  // The extensions' own screens, read when « Open » is clicked: a freshly installed
  // extension adds its entry after the toast is shown.
  const screens = useContributions("topbar/start", useLocationContext("topbar/start"));
  const screensRef = useRef(screens);
  useEffect(() => {
    screensRef.current = screens;
  }, [screens]);
  const openScreen = (extensionId: string) => {
    const screen = screensRef.current.find((item) => item.extension.id === extensionId);
    if (!screen) return;
    onOpenScreen();
    openPage({ key: screen.key, extension: extensionId, location: "topbar/start", path: "" });
  };
  useLandOnSection(active, initialSection, landing, panels.length);
  const page = useMemo(() => ({ dirty: new Set<string>(), category: "Extensions" }), []);
  // A section contribution has no icon of its own: its extension's, the one it
  // declares, else the one of its Settings page.
  const iconOf = (extension: ExtensionEntry) => {
    if (extension.ui?.icon) return extension.ui.icon;
    const owned = pages.find((item) => item.extension.id === extension.id)?.contribution;
    return owned?.type === "page" ? (owned.icon ?? null) : null;
  };
  return (
    <>
      {active &&
        navSlot &&
        createPortal(
          <nav aria-label="Extensions sections" data-testid="settings-subcolumn">
            <button
              type="button"
              className="set-nav__item"
              onClick={() =>
                document
                  .getElementById("settings-section-installed")
                  ?.scrollIntoView?.({ behavior: "smooth", block: "start" })
              }
            >
              <span className="set-nav__label">Installed</span>
            </button>
            <button
              type="button"
              className="set-nav__item"
              onClick={() =>
                document
                  .getElementById("settings-section-sources")
                  ?.scrollIntoView?.({ behavior: "smooth", block: "start" })
              }
            >
              <span className="set-nav__label">Sources</span>
            </button>
            {panels.map(({ key, contribution }) => (
              <button
                key={key}
                type="button"
                className="set-nav__item"
                title={contribution.label}
                onClick={() =>
                  document
                    .getElementById(`settings-section-${key}`)
                    ?.scrollIntoView?.({ behavior: "smooth", block: "start" })
                }
              >
                <span className="set-nav__label">{contribution.label}</span>
              </button>
            ))}
          </nav>,
          navSlot,
        )}
      <div hidden={!active} className={active ? "set-page" : undefined} data-testid="settings-page-extensions">
        <div className="set-page__col">
          <PageContext.Provider value={page}>
            <InstalledSection
              active={active}
              pages={pages.map((item) => ({ extensionId: item.extension.id, key: item.key }))}
              onOpenPage={onOpenPage}
              onOpenExtension={openScreen}
              onOpenMarketplace={onOpenMarketplace}
            />
            <SourcesSection active={active} />
            {panels.map(({ key, contribution, extension, Component }) => (
              <div key={key} data-testid={`extension-settings-${key}`}>
                <Section
                  section={{ id: key, label: contribution.label, ownPersistence: true }}
                  badge={
                    <span
                      className="set-sec__by"
                      title={`Added by the extension ${extension.name} ${extension.version}`}
                    >
                      <ExtensionIcon url={iconOf(extension)} label={extension.name} size={12} />
                      <span className="set-ellipsis">{extension.name}</span>
                    </span>
                  }
                >
                  <div className="set-extra">
                    <ExtensionBoundary extensionId={extension.id}>
                      {Component && (
                        <Component extension={{ id: extension.id, name: extension.name }} context={context} />
                      )}
                    </ExtensionBoundary>
                  </div>
                </Section>
              </div>
            ))}
          </PageContext.Provider>
        </div>
      </div>
    </>
  );
}

/**
 * Land once per entry (`landing`) on the section `wanted`, pulsed as the core's
 * categories pulse theirs (`CategoryPage`). The sections of the extensions arrive with
 * their catalogue, maybe after the page shows: the landing waits until the section
 * exists, re-checking as `count` changes.
 */
function useLandOnSection(active: boolean, wanted: string | undefined, landing: number, count: number) {
  const landed = useRef<number | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useLayoutEffect(() => {
    if (!active || landed.current === landing) return;
    if (!wanted) {
      // An entry while open on the page's top: its first section, from where it was.
      landed.current = landing;
      if (landing > 0) document.getElementById("settings-section-installed")?.scrollIntoView?.({ block: "start" });
      return;
    }
    const el = document.getElementById(`settings-section-${wanted}`);
    if (!el) return;
    landed.current = landing;
    el.scrollIntoView?.({ behavior: "auto", block: "start" });
    el.dataset.landed = "true";
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      delete el.dataset.landed;
    }, 2200);
  }, [active, wanted, landing, count]);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );
}
