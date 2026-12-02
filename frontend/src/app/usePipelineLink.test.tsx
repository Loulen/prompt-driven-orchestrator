// The deep link toward a Pipeline (`#/pipelines/<name>`): from the
// address bar, a markdown link or an extension, it closes the surfaces, opens
// the Pipeline's template and Pipeline info; an unknown name is a warning
// toast and changes nothing; followed from a screen of the app, the editor
// offers « Back to <screen> ».
import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import Markdown from "react-markdown";
import { usePipelineLink } from "./usePipelineLink";
import { findPipeline, usePipelineKnown } from "../shared/extensions/pipelineKnown";
import { useEditStore } from "../pipeline/store/editStore";
import { useInfoRequest } from "../pipeline/store/infoRequest";
import { formatPipelineNameLink, registerPageHost, resetPages, usePages } from "../shared/extensions/deepLink";
import { noteScreen, resetPipelineReturn, usePipelineLinkBack } from "../shared/extensions/pipelineLinkReturn";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import { extensionUiModule } from "../shared/extensions/uiModule";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../shared/markdown/plugins";
import { resetToasts } from "../shared/ui/toast";
import Toaster from "../shared/ui/Toaster";

function entry(id: string, name = id): PipelineListEntry {
  return {
    id,
    name,
    scope: "instance",
    path: `/lib/${id}.yaml`,
    node_count: 2,
    modified: null,
    variables: {},
    prompt_required: false,
    validation: { kind: "all" },
  };
}

const library = [entry("delivery"), entry("deploiement-equipe", "team/déploiement")];

let opened: string[];
let closeSurfaces: ReturnType<typeof vi.fn<(then?: () => void) => void>>;

/** The toolbar's way back, as `EditToolbar` draws it. */
function PipelineLinkBack() {
  const linkBack = usePipelineLinkBack();
  return linkBack ? (
    <button type="button" data-testid="pipeline-link-back" onClick={linkBack.back}>
      {linkBack.label}
    </button>
  ) : null;
}

function Shell() {
  usePipelineLink(closeSurfaces);
  return (
    <>
      <PipelineLinkBack />
      <Toaster />
    </>
  );
}

/** Follow `hash` as a click on a link would: a new entry, then `hashchange`. */
async function navigate(hash: string) {
  await act(async () => {
    window.history.pushState(null, "", hash);
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  });
}

beforeEach(() => {
  resetPages();
  resetToasts();
  resetPipelineReturn();
  useInfoRequest.setState({ request: null });
  window.history.replaceState(null, "", "/");
  opened = [];
  closeSurfaces = vi.fn<(then?: () => void) => void>((then) => then?.());
  useEditStore.setState({
    activeTabId: null,
    openTabs: [],
    openPipeline: async (id: string) => {
      opened.push(id);
      useEditStore.setState({ activeTabId: id });
    },
  });
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => (url === "/pipelines" ? Response.json(library) : new Response("", { status: 404 }))),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetPages();
});

describe("#/pipelines/<name>", () => {
  it("in the address bar on load opens the template and Pipeline info, its Sélection address in its place", async () => {
    window.history.replaceState(null, "", "/#/pipelines/delivery");
    const entries = window.history.length;
    render(<Shell />);
    await waitFor(() => expect(opened).toEqual(["delivery"]));
    await waitFor(() => expect(useInfoRequest.getState().request?.tab).toBe("info"));
    expect(closeSurfaces).toHaveBeenCalledTimes(1);
    // ADR « l'adresse suit la Sélection »: the scope and id, in place, no entry more.
    expect(window.location.hash).toBe("#/pipelines/instance/delivery");
    expect(window.history.length).toBe(entries);
    // No screen of the app behind a link on load: no way back.
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });

  it("decodes a percent-encoded name (spaces, slash, accents) and finds the Pipeline by name", async () => {
    window.history.replaceState(null, "", `/${formatPipelineNameLink("team/déploiement")}`);
    render(<Shell />);
    await waitFor(() => expect(opened).toEqual(["deploiement-equipe"]));
  });

  it("toward an unknown Pipeline says so in a warning toast; the screen on show stays", async () => {
    usePages.setState({ open: { key: "demo:home", extension: "demo", location: "topbar/end", path: "" } });
    render(<Shell />);
    await navigate("#/pipelines/ghost");
    const toast = await screen.findByTestId("toast-warning");
    expect(toast).toHaveTextContent("Pipeline not found");
    expect(toast).toHaveTextContent("“ghost” no longer exists: it was renamed or deleted.");
    expect(opened).toEqual([]);
    expect(closeSurfaces).not.toHaveBeenCalled();
    expect(usePages.getState().open?.key).toBe("demo:home");
    expect(window.location.hash).toBe("#/ext/demo/topbar/end");
  });

  it("toward an unknown Pipeline from a selected Run leaves the Run's address, the Sélection's", async () => {
    window.history.replaceState(null, "", "/#/runs/r1");
    function OnARun() {
      usePipelineLink(closeSurfaces, () => "#/runs/r1");
      return <Toaster />;
    }
    render(<OnARun />);
    await navigate("#/pipelines/ghost");
    await screen.findByTestId("toast-warning");
    expect(opened).toEqual([]);
    expect(window.location.hash).toBe("#/runs/r1");
  });

  it("followed from an extension's Stats tab offers « Back to Panel », which goes back one entry", async () => {
    const leave = noteScreen("Panel", "#/ext/demo/stats/tab");
    render(<Shell />);
    // The extension's tab rewrites its entry, then the link pushes the Pipeline's.
    window.history.replaceState(null, "", "#/ext/demo/stats/tab/delivery");
    await navigate("#/pipelines/delivery");
    leave();
    const back = await screen.findByRole("button", { name: "Back to Panel" });
    expect(window.location.hash).toBe("#/pipelines/instance/delivery");
    const historyBack = vi.spyOn(window.history, "back").mockImplementation(() => {});
    fireEvent.click(back);
    expect(historyBack).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
    historyBack.mockRestore();
  });

  it("back on the Stats entry, which holds no link, shows the tab again through its deep link", async () => {
    const leave = noteScreen("Panel", "#/ext/demo/stats/tab/a%20b");
    const followed: string[] = [];
    const onHash = () => followed.push(window.location.hash);
    window.addEventListener("hashchange", onHash);
    render(<Shell />);
    // Stats keeps nothing in the URL: its entry holds no link.
    await navigate("#/pipelines/delivery");
    leave();
    const back = await screen.findByRole("button", { name: "Back to Panel" });
    vi.spyOn(window.history, "back").mockImplementation(() => {
      window.history.replaceState(null, "", "/");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    await act(async () => fireEvent.click(back));
    expect(followed.at(-1)).toBe("#/ext/demo/stats/tab/a%20b");
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
    window.removeEventListener("hashchange", onHash);
    vi.mocked(window.history.back).mockRestore();
  });

  it("offers « Back » from a screen that declared none, and only over the template it opened", async () => {
    render(<Shell />);
    await navigate("#/pipelines/delivery");
    expect(await screen.findByRole("button", { name: "Back" })).toBeInTheDocument();
    act(() => useEditStore.setState({ activeTabId: "another" }));
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });

  it("is forgotten once « Back » left it", async () => {
    render(<Shell />);
    await navigate("#/pipelines/delivery");
    await screen.findByTestId("pipeline-link-back");
    await act(async () => {
      window.history.replaceState(null, "", "#/ext/demo/stats/tab/delivery");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });

  it("followed from a Run's view, « Back » selects that Run again through its deep link", async () => {
    const run = { id: "__run__r-1", runId: "r-1" } as unknown as ReturnType<typeof useEditStore.getState>["openTabs"][number];
    act(() => useEditStore.setState({ openTabs: [run], activeTabId: "__run__r-1" }));
    const followed: string[] = [];
    const onHash = () => followed.push(window.location.hash);
    window.addEventListener("hashchange", onHash);
    render(<Shell />);
    // A markdown link of the Run's output: the Run's entry holds no link.
    await navigate("#/pipelines/delivery");
    const back = await screen.findByRole("button", { name: "Back" });
    vi.spyOn(window.history, "back").mockImplementation(() => {
      window.history.replaceState(null, "", "/");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    await act(async () => fireEvent.click(back));
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
    expect(followed).toContain("#/runs/r-1");
    window.removeEventListener("hashchange", onHash);
    vi.mocked(window.history.back).mockRestore();
  });

  it("followed from another template, the browser's Back shows that template again", async () => {
    const other = { id: "other" } as unknown as ReturnType<typeof useEditStore.getState>["openTabs"][number];
    act(() => useEditStore.setState({ openTabs: [other], activeTabId: "other" }));
    const setActiveTab = vi.fn((id: string) => useEditStore.setState({ activeTabId: id }));
    useEditStore.setState({ setActiveTab });
    render(<Shell />);
    await navigate("#/pipelines/delivery");
    await screen.findByTestId("pipeline-link-back");
    await act(async () => {
      window.history.replaceState(null, "", "/");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(setActiveTab).toHaveBeenCalledWith("other");
    expect(screen.queryByTestId("pipeline-link-back")).toBeNull();
  });

  it("leaves the screen alone when the entry reached holds a link of its own, or the template is no longer on show", async () => {
    const other = { id: "other" } as unknown as ReturnType<typeof useEditStore.getState>["openTabs"][number];
    act(() => useEditStore.setState({ openTabs: [other], activeTabId: "other" }));
    const setActiveTab = vi.fn();
    useEditStore.setState({ setActiveTab });
    render(<Shell />);
    await navigate("#/pipelines/delivery");
    await screen.findByTestId("pipeline-link-back");
    await act(async () => {
      window.history.replaceState(null, "", "#/ext/demo/stats/tab/delivery");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    await navigate("#/pipelines/delivery");
    await screen.findByTestId("pipeline-link-back");
    act(() => useEditStore.setState({ activeTabId: "third" }));
    await act(async () => {
      window.history.replaceState(null, "", "/");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(setActiveTab).not.toHaveBeenCalled();
  });

  it("is clickable in a markdown render of the core", async () => {
    const unregister = registerPageHost();
    render(
      <>
        <Shell />
        <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
          {"Open [delivery](#/pipelines/delivery)."}
        </Markdown>
      </>,
    );
    const link = screen.getByRole("link", { name: "delivery" });
    expect(link).toHaveAttribute("href", "#/pipelines/delivery");
    expect(link).toHaveAttribute("data-deep-link");
    fireEvent.click(link);
    await waitFor(() => expect(opened).toEqual(["delivery"]));
    unregister();
  });
});

describe("findPipeline", () => {
  it("prefers the library id, then the name", () => {
    const both = [entry("a", "b"), entry("b", "c")];
    expect(findPipeline(both, "b")?.id).toBe("b");
    expect(findPipeline(both, "c")?.id).toBe("b");
    expect(findPipeline(both, "z")).toBeNull();
  });
});

describe("usePipelineKnown", () => {
  it("says whether the library holds the Pipeline, by id or name; unknown while the library is not read", () => {
    useEditStore.setState({ pipelines: [], pipelinesRefused: null });
    const { result, rerender } = renderHook(({ name }) => usePipelineKnown(name), { initialProps: { name: "delivery" } });
    expect(result.current).toBeNull();
    act(() => useEditStore.setState({ pipelines: library }));
    expect(result.current).toBe(true);
    rerender({ name: "team/déploiement" });
    expect(result.current).toBe(true);
    rerender({ name: "gone" });
    expect(result.current).toBe(false);
    act(() => useEditStore.setState({ pipelines: [], pipelinesRefused: "You may not read the library." }));
    expect(result.current).toBeNull();
  });

  it("is handed to the extensions by the shared module", () => {
    expect(extensionUiModule.usePipelineKnown).toBe(usePipelineKnown);
  });
});
