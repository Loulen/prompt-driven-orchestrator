/**
 * API 0.61: the seam « open Settings » — what reaches the app shell's
 * Settings from `openSettings` of `@pdo/extension-ui` and from
 * `CommandHost.openSettings`.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { commandHost } from "./commands";
import type { OpenSettingsTarget } from "./contract";
import { EXTENSION_SETTINGS_CATEGORIES, openSettings, registerSettingsOpener } from "./settingsOpener";
import { resetTopbarPanels, useTopbarPanels } from "./topbarPanels";
import { extensionUiModule } from "./uiModule";
import { SETTINGS_CATEGORIES } from "../../settings/model/settingsCategories";

let unregister: (() => void) | null = null;
afterEach(() => {
  unregister?.();
  unregister = null;
  resetTopbarPanels();
});

function listen() {
  const opened = vi.fn();
  unregister = registerSettingsOpener(opened);
  return opened;
}

describe("openSettings", () => {
  it("is exported by the shared module", () => {
    expect(extensionUiModule.openSettings).toBe(openSettings);
  });

  it("opens nothing, and says so, without the app shell", () => {
    expect(openSettings({ category: "general" })).toBe(false);
  });

  it("refuses an unknown category without calling the shell", () => {
    const opened = listen();
    expect(openSettings({ category: "foo" } as unknown as OpenSettingsTarget)).toBe(false);
    expect(openSettings(null as unknown as OpenSettingsTarget)).toBe(false);
    expect(opened).not.toHaveBeenCalled();
  });

  it("hands the category and the section to the shell", () => {
    const opened = listen();
    expect(openSettings({ category: "extensions", section: "test:settings" })).toBe(true);
    expect(opened).toHaveBeenCalledWith({ category: "extensions", section: "test:settings" });
    expect(openSettings({ category: "agents", section: "" })).toBe(true);
    expect(opened).toHaveBeenLastCalledWith({ category: "agents" });
  });

  it("closes the topbar/end panel that called it", () => {
    listen();
    useTopbarPanels.setState({ open: "test:messages" });
    openSettings({ category: "extensions" });
    expect(useTopbarPanels.getState().open).toBeNull();
  });

  it("is reached from a command's host", () => {
    const opened = listen();
    expect(commandHost("test").openSettings({ category: "system" })).toBe(true);
    expect(opened).toHaveBeenCalledWith({ category: "system" });
  });

  it("exposes every category of the rail, then the Extensions entry", () => {
    expect(EXTENSION_SETTINGS_CATEGORIES).toEqual([...SETTINGS_CATEGORIES.map((c) => c.id), "extensions"]);
  });
});
