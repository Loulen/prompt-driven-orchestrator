// CORE-1 — the deep link toward a Run (`#/runs/<id>`): from the address bar,
// from an extension's `CommandHost.open` and from a markdown link, it closes
// the open extension page and selects the Run, whose link then stays in the
// address bar (CORE-376); an unknown Run is a toast and changes nothing.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import Markdown from "react-markdown";
import TopBar from "./TopBar";
import { useRunLink } from "./useRunLink";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import type { UiContribution } from "../shared/generated/UiContribution";
import type { CommandHost } from "../shared/extensions/contract";
import ExtensionContextProvider from "../shared/extensions/ExtensionContextProvider";
import { followDeepLink, resetPages } from "../shared/extensions/deepLink";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader, type BundleModule } from "../shared/extensions/store";
import { registerTransientOverlay } from "../lib/overlays";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../shared/markdown/plugins";
import { resetToasts } from "../shared/ui/toast";
import Toaster from "../shared/ui/Toaster";

const contributions: UiContribution[] = [
  { location: "topbar/end", id: "home", label: "Demo", type: "page", component: "DemoPage" },
  { location: "topbar/end", id: "go", label: "Go to r1", type: "action", command: "demo.go" } as UiContribution,
  { location: "topbar/end", id: "ghost", label: "Go to ghost", type: "action", command: "demo.ghost" } as UiContribution,
];

const demo: ExtensionEntry = {
  id: "demo",
  name: "Extension demo",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/demo/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions,
    commands: [
      { id: "demo.go", title: "Go to r1", export: "go" },
      { id: "demo.ghost", title: "Go to ghost", export: "ghost" },
    ],
    locations: [],
  },
};

const bundle: BundleModule = {
  DemoPage: () => <p>the demo page</p>,
  go: (_context: unknown, host: CommandHost) => host.open("#/runs/r1"),
  ghost: (_context: unknown, host: CommandHost) => host.open("#/runs/ghost"),
};

function serve() {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url === "/ext") return Response.json([demo]);
      if (url === "/runs/r1")
        return Response.json({
          run_id: "r1",
          pipeline_name: "demo",
          status: "running",
          nodes: { designer: { node_id: "designer", status: "awaiting_user", iter: 2 } },
          node_defs: [{ id: "designer" }, { id: "reviewer" }],
        });
      if (url === "/runs/ghost") return Response.json({ error: "run not found" }, { status: 404 });
      return new Response("not found", { status: 404 });
    }),
  );
}

/** The app shell's part of the link: TopBar hosts the extension pages, `useRunLink` the Runs. */
function Shell({ onSelect }: { onSelect: (runId: string) => void }) {
  const [selected, setSelected] = useState<string | null>("r0");
  useRunLink((runId) => {
    onSelect(runId);
    setSelected(runId);
  });
  return (
    <>
      <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
        <TopBar onOpenSettings={() => {}} onOpenStats={() => {}} />
        <p data-testid="selected-run">{selected}</p>
        <Toaster />
      </ExtensionContextProvider>
    </>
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

describe("#/runs/<id>", () => {
  it("in the address bar on load selects the Run, and its link stays there", async () => {
    window.history.replaceState(null, "", "/#/runs/r1");
    const onSelect = vi.fn();
    render(<Shell onSelect={onSelect} />);
    await waitFor(() => expect(screen.getByTestId("selected-run")).toHaveTextContent("r1"));
    expect(onSelect).toHaveBeenCalledWith("r1");
    // The address follows the Sélection: the Run opened is the one it says.
    expect(window.location.hash).toBe("#/runs/r1");
  });

  it("toward a Run opens it on its Nœud d'atterrissage; toward a node, on that node", async () => {
    const calls: [string, unknown][] = [];
    function LandingShell() {
      useRunLink((runId, options) => {
        calls.push([runId, options]);
      }, () => {});
      return null;
    }
    window.history.replaceState(null, "", "/#/runs/r1");
    const { unmount } = render(<LandingShell />);
    await waitFor(() => expect(calls).toEqual([["r1", { land: true }]]));
    unmount();
    window.history.replaceState(null, "", "/#/runs/r1/nodes/designer");
    render(<LandingShell />);
    await waitFor(() => expect(calls).toEqual([["r1", { land: true }], ["r1", { land: false }]]));
  });

  it("toward an unknown Run gives the address back to the Sélection on screen", async () => {
    window.history.replaceState(null, "", "/#/runs/ghost");
    function AddressShell() {
      useRunLink(() => {}, undefined, () => "#/runs/r0");
      return <Toaster />;
    }
    render(<AddressShell />);
    expect(await screen.findByTestId("toast-error")).toHaveTextContent("Run “ghost” not found");
    expect(window.location.hash).toBe("#/runs/r0");
  });

  it("opened by an extension's command closes its page and selects the Run", async () => {
    const onSelect = vi.fn();
    render(<Shell onSelect={onSelect} />);
    fireEvent.click(await screen.findByTestId("extension-topbar-end-demo:home"));
    expect(await screen.findByTestId("extension-page")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("extension-topbar-end-demo:go"));
    await waitFor(() => expect(screen.getByTestId("selected-run")).toHaveTextContent("r1"));
    expect(screen.queryByTestId("extension-page")).toBeNull();
    expect(window.location.hash).toBe("#/runs/r1");
  });

  it("toward an unknown Run says so in a toast and changes nothing", async () => {
    const onSelect = vi.fn();
    render(<Shell onSelect={onSelect} />);
    fireEvent.click(await screen.findByTestId("extension-topbar-end-demo:home"));
    await screen.findByTestId("extension-page");

    fireEvent.click(screen.getByTestId("extension-topbar-end-demo:ghost"));
    expect(await screen.findByTestId("toast-error")).toHaveTextContent(
      "Run “ghost” not found: this link can't be opened.",
    );
    expect(onSelect).not.toHaveBeenCalled();
    expect(screen.getByTestId("selected-run")).toHaveTextContent("r0");
    // The page stays, and so does its own link in the address bar.
    expect(screen.getByTestId("extension-page")).toBeInTheDocument();
    expect(window.location.hash).toBe("#/ext/demo/topbar/end");
  });

  it("toward a node selects the Run, then the node", async () => {
    window.history.replaceState(null, "", "/#/runs/r1/nodes/designer");
    const order: string[] = [];
    function NodeShell() {
      useRunLink(
        async (runId) => {
          order.push(`run:${runId}`);
        },
        (nodeId) => order.push(`node:${nodeId}`),
      );
      return null;
    }
    render(<NodeShell />);
    await waitFor(() => expect(order).toEqual(["run:r1", "node:designer"]));
    expect(window.location.hash).toBe("#/runs/r1/nodes/designer");
  });

  it("toward a node at an iteration selects the node at that iteration", async () => {
    window.history.replaceState(null, "", "/#/runs/r1/nodes/designer/iter/1");
    const order: string[] = [];
    function NodeShell() {
      useRunLink(
        async (runId) => {
          order.push(`run:${runId}`);
        },
        (nodeId, iter) => order.push(`node:${nodeId}@${iter}`),
      );
      return null;
    }
    render(<NodeShell />);
    await waitFor(() => expect(order).toEqual(["run:r1", "node:designer@1"]));
  });

  it("toward a node the pipeline defines but that never started selects it", async () => {
    window.history.replaceState(null, "", "/#/runs/r1/nodes/reviewer");
    const order: string[] = [];
    function NodeShell() {
      useRunLink(
        async (runId) => {
          order.push(`run:${runId}`);
        },
        (nodeId, iter) => order.push(`node:${nodeId}@${iter}`),
      );
      return null;
    }
    render(<NodeShell />);
    await waitFor(() => expect(order).toEqual(["run:r1", "node:reviewer@null"]));
  });

  it("toward a node the Run does not hold opens the Run alone", async () => {
    window.history.replaceState(null, "", "/#/runs/r1/nodes/ghost");
    const order: string[] = [];
    function NodeShell() {
      useRunLink(
        async (runId) => {
          order.push(`run:${runId}`);
        },
        (nodeId) => order.push(`node:${nodeId}`),
      );
      return null;
    }
    render(<NodeShell />);
    await waitFor(() => expect(order).toEqual(["run:r1"]));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(order).toEqual(["run:r1"]);
    expect(window.location.hash).toBe("#/runs/r1/nodes/ghost");
  });

  it("followed twice in a row selects the Run each time", async () => {
    const onSelect = vi.fn();
    render(<Shell onSelect={onSelect} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    act(() => followDeepLink("#/runs/r1"));
    await waitFor(() => expect(onSelect).toHaveBeenCalledTimes(1));
    act(() => followDeepLink("#/runs/r1"));
    await waitFor(() => expect(onSelect).toHaveBeenCalledTimes(2));
  });

  it("is clickable in a markdown render, and the viewer it sits in gives way", async () => {
    const onSelect = vi.fn();
    render(<Shell onSelect={onSelect} />);
    await screen.findByTestId("extension-topbar-end-demo:home");
    render(
      <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
        {"See [the run](#/runs/r1)."}
      </Markdown>,
    );
    const dismissViewer = vi.fn();
    const unregister = registerTransientOverlay(dismissViewer);
    fireEvent.click(screen.getByRole("link", { name: "the run" }));
    await waitFor(() => expect(onSelect).toHaveBeenCalledWith("r1"));
    expect(dismissViewer).toHaveBeenCalled();
    unregister();
  });
});
