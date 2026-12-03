// The deep link toward an extension's Stats tab
// (`#/ext/<extension>/stats/tab/<path>`): once the extensions are loaded, Stats
// opens on the extension's tab with the path; a link toward an extension
// without a tab is the deep links' error toast; the pages' links do not change.
import { act, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TopBar from "./TopBar";
import { useStatsTabLink } from "./useStatsTabLink";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { UiContribution } from "../shared/generated/UiContribution";
import type { StatsOpenIntent } from "../settings/components/SettingsSurface";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import { followDeepLink, resetPages } from "../shared/extensions/deepLink";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader, type BundleModule } from "../shared/extensions/store";
import { resetToasts } from "../shared/ui/toast";
import Toaster from "../shared/ui/Toaster";

function entry(id: string, contributions: UiContribution[]): ExtensionEntry {
  return {
    id,
    name: `Extension ${id}`,
    version: "1.0.0",
    ui: {
      bundle_url: `/ext/${id}/ui.js`,
      react_major: hostReactMajor(),
      ui_module_major: null,
      contributions,
      commands: [],
      locations: [],
    },
  };
}

const withTab = entry("test", [
  { location: "stats/tab", id: "panel", label: "Panel", type: "tab", component: "PanelTab" } as UiContribution,
]);
const withPage = entry("demo", [
  { location: "topbar/end", id: "home", label: "Demo", type: "page", component: "DemoPage" },
]);

const bundle: BundleModule = {
  PanelTab: () => <p>the panel tab</p>,
  DemoPage: ({ context }: { context: { path: string } }) => <p data-testid="demo-path">{context.path}</p>,
};

let resolveExtensions: () => void = () => {};

function serve() {
  const ready = new Promise<void>((resolve) => {
    resolveExtensions = resolve;
  });
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url === "/ext") {
        await ready;
        return Response.json([withTab, withPage]);
      }
      return new Response("not found", { status: 404 });
    }),
  );
}

function Shell({
  onOpenStats,
  address = "",
}: {
  onOpenStats: (intent: StatsOpenIntent) => void;
  /** The Sélection's address under Stats. */
  address?: string;
}) {
  useStatsTabLink(onOpenStats, () => address);
  return (
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
      <TopBar onOpenSettings={() => {}} onOpenStats={() => {}} />
      <Toaster />
    </ExtensionContextProvider>
  );
}

beforeEach(() => {
  resetExtensions();
  resetPages();
  resetToasts();
  window.history.replaceState(null, "", "/");
  setBundleLoader(async () => bundle);
  serve();
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
  resetPages();
});

describe("#/ext/<extension>/stats/tab/<path>", () => {
  it("in the address bar on load waits for the extensions, opens Stats on the tab with the path, then leaves the bar", async () => {
    window.history.replaceState(null, "", "/#/ext/test/stats/tab/foo/bar");
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    await act(async () => {});
    expect(onOpenStats).not.toHaveBeenCalled();
    resolveExtensions();
    await waitFor(() =>
      expect(onOpenStats).toHaveBeenCalledWith({ tab: "extension", key: "test:panel", path: "foo/bar" }),
    );
    expect(onOpenStats).toHaveBeenCalledTimes(1);
    expect(window.location.hash).toBe("");
    expect(screen.queryByTestId("toast-error")).toBeNull();
  });

  it("followed from a markdown link or a page, opens Stats the same way", async () => {
    resolveExtensions();
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    act(() => followDeepLink("#/ext/test/stats/tab/delivery"));
    await waitFor(() =>
      expect(onOpenStats).toHaveBeenCalledWith({ tab: "extension", key: "test:panel", path: "delivery" }),
    );
    expect(window.location.hash).toBe("");
  });

  it("followed from a selected Run gives the Run's address back, in place: « Back » never lands on the bare address", async () => {
    resolveExtensions();
    window.history.replaceState(null, "", "/#/runs/r1");
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} address="#/runs/r1" />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    const entries = window.history.length;
    act(() => followDeepLink("#/ext/test/stats/tab/delivery"));
    await waitFor(() =>
      expect(onOpenStats).toHaveBeenCalledWith({ tab: "extension", key: "test:panel", path: "delivery" }),
    );
    expect(window.location.hash).toBe("#/runs/r1");
    // The link's own entry, now the Run's: the one behind it is the Run too.
    expect(window.history.length).toBe(entries + 1);
  });

  it("toward an extension without a Stats tab shows the deep links' error toast and opens nothing", async () => {
    resolveExtensions();
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    act(() => followDeepLink("#/ext/demo/stats/tab/x"));
    expect(await screen.findByTestId("toast-error")).toHaveTextContent(
      "The extension Extension demo has no Stats tab for this link: it can't be opened.",
    );
    expect(onOpenStats).not.toHaveBeenCalled();
    expect(window.location.hash).toBe("");
  });

  it("puts the open page's link back in the bar: Stats, once open, closes the page itself", async () => {
    resolveExtensions();
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    act(() => followDeepLink("#/ext/demo/topbar/end/folder"));
    expect(await screen.findByTestId("demo-path")).toHaveTextContent("folder");
    act(() => followDeepLink("#/ext/test/stats/tab/foo"));
    await waitFor(() => expect(onOpenStats).toHaveBeenCalledTimes(1));
    // Here Stats is a spy, so the page stays, with its link: as after « Keep editing ».
    expect(window.location.hash).toBe("#/ext/demo/topbar/end/folder");
    expect(screen.getByTestId("demo-path")).toHaveTextContent("folder");
  });

  it("toward an extension that is not installed shows the error toast", async () => {
    resolveExtensions();
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    act(() => followDeepLink("#/ext/audit/stats/tab"));
    expect(await screen.findByTestId("toast-error")).toHaveTextContent(
      "Extension “audit” is not installed: this link can't be opened.",
    );
    expect(onOpenStats).not.toHaveBeenCalled();
  });

  it("leaves the pages' links as they were: a page opens, Stats does not", async () => {
    resolveExtensions();
    const onOpenStats = vi.fn();
    render(<Shell onOpenStats={onOpenStats} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    act(() => followDeepLink("#/ext/demo/topbar/end/folder"));
    expect(await screen.findByTestId("demo-path")).toHaveTextContent("folder");
    expect(window.location.hash).toBe("#/ext/demo/topbar/end/folder");
    expect(onOpenStats).not.toHaveBeenCalled();
  });
});
