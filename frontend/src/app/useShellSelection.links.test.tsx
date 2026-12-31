// The app shell's links together, as the browser tells them a move: `popstate`
// then `hashchange` for one `location.hash =` or one « Back ». A link toward an
// extension's Stats tab followed on a Run shows Stats over that Run, and
// « Back to <tab> » from a Pipeline a link opened shows that tab again over
// the screen it was followed from.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { create } from "zustand";
import TopBar from "./TopBar";
import { useShellSelection } from "./useShellSelection";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useEditStore } from "../pipeline/store/editStore";
import { askCenter } from "../pipeline/store/centerAsk";
import { useInfoRequest } from "../pipeline/store/infoRequest";
import { useMountedPages } from "../platform/store/mountedPages";
import type { StatsOpenIntent } from "../settings/components/SettingsSurface";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import { followDeepLink, registerPageHost, resetPages } from "../shared/extensions/deepLink";
import { noteScreen, resetPipelineReturn, usePipelineLinkBack } from "../shared/extensions/pipelineLinkReturn";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import type { PageMount } from "../shared/generated/PageMount";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { UiContribution } from "../shared/generated/UiContribution";
import { resetToasts } from "../shared/ui/toast";

const STATS_LINK = "#/ext/test/stats/tab/foo/bar";

const extension: ExtensionEntry = {
  id: "test",
  name: "Extension test",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/test/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions: [
      { location: "stats/tab", id: "panel", label: "Test stats", type: "tab", component: "PanelTab" } as UiContribution,
      { location: "topbar/end", id: "home", label: "Test", type: "page", component: "Page" },
    ],
    commands: [],
    locations: [],
  },
};

const library = [
  {
    id: "delivery",
    name: "delivery",
    scope: "instance",
    path: "/lib/delivery.yaml",
    node_count: 2,
    modified: null,
    variables: {},
    prompt_required: false,
    validation: { kind: "all" },
  },
];

function tab(id: string, extra: Partial<OpenPipeline> = {}): OpenPipeline {
  return { id, scope: "instance", ...extra } as OpenPipeline;
}

const RUN_TAB = tab("__run__r-1", { scope: "run", runId: "r-1" });

/** Stats, as the shell shows it: the tab it is on, or closed. */
const useStats = create<{ intent: StatsOpenIntent | null }>(() => ({ intent: null }));

const noop = () => {};
const closeSurfaces = (then?: () => void) => {
  useStats.setState({ intent: null });
  then?.();
};
const openStats = (intent: StatsOpenIntent) => useStats.setState({ intent });
const handleSelectRun = async (runId: string) => {
  const edit = useEditStore.getState();
  const id = `__run__${runId}`;
  if (!edit.openTabs.some((t) => t.id === id)) useEditStore.setState({ openTabs: [...edit.openTabs, RUN_TAB] });
  useEditStore.setState({ activeTabId: id });
};

function Shell() {
  const editTab = useEditStore((s) => s.openTabs.find((t) => t.id === s.activeTabId));
  const shownPage = useMountedPages((s) => s.active);
  const { handleHome } = useShellSelection({
    editTab,
    shownPage,
    selectedTriggerId: null,
    triggerOpenedTabId: null,
    selectedRunId: null,
    setSelectedRunId: noop,
    setSelectedTriggerId: noop,
    setSelectedNodeId: noop,
    selectRun: noop,
    closeSurfaces,
    openStats,
    handleSelectRun,
    setInfoPanelOpen: noop,
  });
  const intent = useStats((s) => s.intent);
  // The Stats tab declares itself while it is on show, as `StatsModal` does.
  useEffect(() => (intent ? noteScreen("Test stats", STATS_LINK) : undefined), [intent]);
  const linkBack = usePipelineLinkBack();
  return (
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
      <TopBar onOpenSettings={noop} onOpenStats={noop} />
      <button type="button" data-testid="home" onClick={handleHome}>
        Home
      </button>
      {intent && intent.tab === "extension" ? <p data-testid="stats">{intent.path}</p> : null}
      {linkBack ? (
        <button type="button" data-testid="pipeline-link-back" onClick={linkBack.back}>
          {linkBack.label}
        </button>
      ) : null}
    </ExtensionContextProvider>
  );
}

let unregister: () => void = noop;

beforeEach(() => {
  resetExtensions();
  resetPages();
  resetToasts();
  resetPipelineReturn();
  useInfoRequest.setState({ request: null });
  useStats.setState({ intent: null });
  useMountedPages.getState().reset();
  setBundleLoader(async () => ({ PanelTab: () => null, Page: () => null }));
  useEditStore.setState({
    activeTabId: null,
    openTabs: [],
    openPipeline: async (id: string) => {
      const edit = useEditStore.getState();
      if (!edit.openTabs.some((t) => t.id === id)) useEditStore.setState({ openTabs: [...edit.openTabs, tab(id)] });
      useEditStore.setState({ activeTabId: id });
    },
    loadPipelines: async () => {},
  });
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url === "/ext") return Response.json([extension]);
      if (url === "/pipelines") return Response.json(library);
      if (url.startsWith("/runs/r-1")) return Response.json({ run_id: "r-1", nodes: { work: {} }, node_defs: [] });
      return new Response("", { status: 404 });
    }),
  );
  unregister = registerPageHost();
});

afterEach(() => {
  unregister();
  vi.unstubAllGlobals();
  resetExtensions();
  resetPages();
});

/** The browser's moves (`popstate`, then its `hashchange`) and the answers they wait on. */
async function settle() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 30));
  });
}

async function mountOn(address: string, activeTab: OpenPipeline | null) {
  window.history.replaceState(null, "", address || "/");
  if (activeTab) useEditStore.setState({ openTabs: [activeTab], activeTabId: activeTab.id });
  render(<Shell />);
  await screen.findByTestId("extension-topbar-end-test:home");
  await settle();
}

async function follow(link: string) {
  act(() => followDeepLink(link));
  await settle();
}

describe("the Stats tab's link on a Run", () => {
  it("shows Stats over the Run: the echo of the link does not select the Run again", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
  });

  it("gives back the address it was followed from, a node's link included", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
  });
});

describe("an unknown Pipeline's link on a node", () => {
  it("gives back the node's link it was followed from", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow("#/pipelines/nope");
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
  });
});

describe("« Back to <tab> » from a Pipeline a link opened on Stats", () => {
  it("over a Run: selects the Run again, then shows Stats on its tab over it", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    await follow("#/pipelines/delivery");
    expect(screen.queryByTestId("stats")).toBeNull();
    expect(window.location.hash).toBe("#/pipelines/instance/delivery");
    const back = await screen.findByRole("button", { name: "Back to Test stats" });
    fireEvent.click(back);
    await waitFor(() => expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar"));
    await settle();
    expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
  });

  it("over the home: shows Stats on its tab, the template left", async () => {
    await mountOn("", null);
    await follow(STATS_LINK);
    expect(screen.getByTestId("stats")).toBeInTheDocument();
    await follow("#/pipelines/delivery");
    const back = await screen.findByRole("button", { name: "Back to Test stats" });
    fireEvent.click(back);
    await waitFor(() => expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar"));
    await settle();
    expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar");
    expect(useEditStore.getState().activeTabId).toBeNull();
    expect(window.location.hash).toBe("");
  });

  it("over a node, the Pipeline's link followed by the browser (`location.hash`, an `<a href>`): shows Stats again over the node", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
    act(() => {
      window.location.hash = "#/pipelines/delivery";
    });
    await settle();
    const back = await screen.findByRole("button", { name: "Back to Test stats" });
    fireEvent.click(back);
    await waitFor(() => expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar"));
    await settle();
    expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
  });

  it("the browser's Back does the same", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    await follow(STATS_LINK);
    await follow("#/pipelines/delivery");
    await screen.findByRole("button", { name: "Back to Test stats" });
    act(() => window.history.back());
    await waitFor(() => expect(screen.getByTestId("stats")).toHaveTextContent("foo/bar"));
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
  });

  it("is forgotten once the person chose another Sélection: Stats does not come back later", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    await follow(STATS_LINK);
    await follow("#/pipelines/delivery");
    await screen.findByRole("button", { name: "Back to Test stats" });
    fireEvent.click(screen.getByTestId("home"));
    await settle();
    await follow("#/runs/r-1");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(screen.queryByTestId("stats")).toBeNull();
  });

  it("does not follow another link left from the template: only the entry it was followed from", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    await follow(STATS_LINK);
    await follow("#/pipelines/delivery");
    await screen.findByRole("button", { name: "Back to Test stats" });
    await follow("#/runs/r-1/nodes/work");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(screen.queryByTestId("stats")).toBeNull();
  });
});

describe("« Back to <tab> » when the browser followed the Pipeline's link (`location.hash`)", () => {
  async function followByBrowser(link: string) {
    act(() => {
      window.location.hash = link;
    });
    await settle();
  }

  it("is forgotten once the person chose another Sélection", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    await followByBrowser("#/pipelines/delivery");
    await screen.findByRole("button", { name: "Back to Test stats" });
    fireEvent.click(screen.getByTestId("home"));
    await settle();
    await follow("#/runs/r-1/nodes/work");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(screen.queryByTestId("stats")).toBeNull();
  });

  it("does not follow another link left from the template", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    await follow(STATS_LINK);
    await followByBrowser("#/pipelines/delivery");
    await screen.findByRole("button", { name: "Back to Test stats" });
    await followByBrowser("#/runs/r-1");
    expect(useEditStore.getState().activeTabId).toBe("__run__r-1");
    expect(screen.queryByTestId("stats")).toBeNull();
  });
});

describe("a mounted page's tab shown", () => {
  const conges: PageMount = {
    name: "conges",
    port: 6612,
    run_id: null,
    node_id: null,
    created_at: "now",
    owner: null,
    project_id: null,
    guide: null,
  };

  it("names the page in the address, so a reload opens it again; Home gives the bare address back", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    act(() => useMountedPages.getState().openPage(conges));
    await settle();
    expect(window.location.hash).toBe("#/pages/conges");
    fireEvent.click(screen.getByTestId("home"));
    await settle();
    expect(window.location.hash).toBe("");
  });
});

// CORE-706: the tab in front stays, so its address does not move by itself.
describe("a link given up by a click on the tab already in front", () => {
  const asked = () => act(() => useEditStore.getState().setActiveTab(RUN_TAB.id));

  it.each(["#/runs/r-1b", "#/pipelines/instance/delivery", "#/pipelines/delivery"])(
    "gives the address back to that tab, in place (%s)",
    async (link) => {
      await mountOn("/#/runs/r-1", RUN_TAB);
      let answer!: () => void;
      const { openPipeline } = useEditStore.getState();
      const slow = new Promise<void>((resolve) => (answer = resolve));
      // The Run's state for a link toward a Run; the pipeline for the others.
      vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string) => {
          if (url === "/pipelines") return Response.json(library);
          await slow;
          return Response.json({ run_id: "r-1b", nodes: {}, node_defs: [] });
        }),
      );
      useEditStore.setState({ openPipeline: () => slow, pipelines: library as never });
      await follow(link);
      const entries = window.history.length;
      asked();
      expect(window.location.hash).toBe("#/runs/r-1");
      expect(window.history.length).toBe(entries);

      act(() => answer());
      await settle();
      expect(window.location.hash).toBe("#/runs/r-1");
      expect(useEditStore.getState().activeTabId).toBe(RUN_TAB.id);
      // No « Back to … » nor Pipeline info for a Pipeline that did not open.
      expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
      expect(useInfoRequest.getState().request).toBeNull();
      useEditStore.setState({ openPipeline });
    },
  );

  it("gives it back to the mounted page in front, asked for again", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    act(() => useMountedPages.getState().openPage({ name: "conges" } as never));
    let answer!: () => void;
    useEditStore.setState({ openPipeline: () => new Promise<void>((resolve) => (answer = resolve)) });
    await follow("#/pipelines/delivery");
    expect(window.location.hash).toBe("#/pipelines/instance/delivery");
    act(() => useMountedPages.getState().showPage("conges"));
    expect(window.location.hash).toBe("#/pages/conges");
    act(() => answer());
  });

  it("leaves alone a link that names it, its node included", async () => {
    await mountOn("/#/runs/r-1/nodes/work", RUN_TAB);
    asked();
    expect(window.location.hash).toBe("#/runs/r-1/nodes/work");
  });
});

describe("a link whose first request answers after something else was asked for, still opening", () => {
  it.each(["#/runs/r-1b", "#/pipelines/instance/delivery", "#/pipelines/delivery"])(
    "is given up, the address back to the tab in front (%s)",
    async (link) => {
      await mountOn("/#/runs/r-1", RUN_TAB);
      const { openPipeline } = useEditStore.getState();
      const opening = vi.fn(async () => {});
      let answer!: () => void;
      const slow = new Promise<void>((resolve) => (answer = resolve));
      vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string) => {
          await slow;
          return Response.json(url === "/pipelines" ? library : { run_id: "r-1b", nodes: {}, node_defs: [] });
        }),
      );
      useEditStore.setState({ openPipeline: opening, loadPipelines: () => slow, pipelines: library as never });
      await follow(link);
      askCenter("still-opening");
      act(() => answer());
      await settle();
      expect(opening).not.toHaveBeenCalled();
      expect(useEditStore.getState().activeTabId).toBe(RUN_TAB.id);
      expect(window.location.hash).toBe("#/runs/r-1");
      useEditStore.setState({ openPipeline });
    },
  );
});

describe("a link followed while something else is opening", () => {
  it("counts from its click: what was opening is given up", async () => {
    await mountOn("/", null);
    const wanted = askCenter("still-opening");
    await follow("#/runs/r-1");
    expect(wanted()).toBe(false);
    expect(window.location.hash).toBe("#/runs/r-1");
  });

  it("followed twice, opens once, without giving its address back in between", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    let answer!: () => void;
    const slow = new Promise<void>((resolve) => (answer = resolve));
    useEditStore.setState({ loadPipelines: () => slow, pipelines: library as never });
    await follow("#/pipelines/instance/delivery");
    const entries = window.history.length;
    act(() => void window.dispatchEvent(new HashChangeEvent("hashchange")));
    act(() => answer());
    await settle();
    expect(useEditStore.getState().activeTabId).toBe("delivery");
    expect(window.location.hash).toBe("#/pipelines/instance/delivery");
    expect(window.history.length).toBe(entries);
  });
});

describe("a link toward a mounted page", () => {
  const conges = { name: "conges", port: 6612 } as PageMount;

  /** The browser follows it itself: an `<a href>`, the address bar. */
  async function followPage(link: string) {
    act(() => {
      window.location.hash = link;
    });
    await settle();
    expect(window.location.hash).toBe(link);
  }

  /** `/pages`, answered when the returned function is called. */
  function slowPages(mounts: PageMount[]): () => void {
    let answer!: () => void;
    const slow = new Promise<void>((resolve) => (answer = resolve));
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => {
        await slow;
        return Response.json(mounts);
      }),
    );
    return () => act(() => answer());
  }

  it("counts from its click: what was opening is given up, the page opens", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    const wanted = askCenter("still-opening");
    const answer = slowPages([conges]);
    await followPage("#/pages/conges");
    expect(wanted()).toBe(false);
    answer();
    await settle();
    expect(useMountedPages.getState().active).toBe("conges");
    expect(window.location.hash).toBe("#/pages/conges");
  });

  it("is given up for what was asked for after it, the address back to the tab in front", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    const answer = slowPages([conges]);
    await followPage("#/pages/conges");
    const wanted = askCenter("still-opening");
    answer();
    await settle();
    expect(wanted()).toBe(true);
    expect(useMountedPages.getState().active).toBeNull();
    expect(window.location.hash).toBe("#/runs/r-1");
  });

  it("toward a page nobody mounted gives the address back to the tab in front", async () => {
    await mountOn("/#/runs/r-1", RUN_TAB);
    const answer = slowPages([]);
    await followPage("#/pages/ghost");
    answer();
    await settle();
    expect(window.location.hash).toBe("#/runs/r-1");
  });
});
