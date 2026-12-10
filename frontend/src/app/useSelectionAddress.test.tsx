// CORE-376 — the address follows the Sélection, in push: « Back » gives the
// Sélection before back, the bare address is the home, a shared link opens the
// same thing again, and an unknown Pipeline opens the home with an error.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import type { PipelineTarget } from "../shared/extensions/deepLink";
import { resetPages } from "../shared/extensions/deepLink";
import { resetToasts } from "../shared/ui/toast";
import Toaster from "../shared/ui/Toaster";
import { addressOf, HOME, type Selection } from "./selection";
import { useAddressFollowsSelection, useSelectionLinks } from "./useSelectionAddress";
import { useRunLink } from "./useRunLink";
import { usePipelineLink } from "./usePipelineLink";
import { useEditStore } from "../pipeline/store/editStore";

/** The Pipelines the daemon lists: two share an id, in two scopes. */
const LISTED = ["instance/deploy", "repo/deploy", "library/deploy"];

function Shell({ onOpenPipeline }: { onOpenPipeline?: (target: PipelineTarget) => void }) {
  const [selection, setSelection] = useState<Selection>(HOME);
  const [pageOpen, setPageOpen] = useState(false);
  const address = addressOf(selection);
  // `#/pipelines/<name>` opens through the editor's store: its tab is the Sélection.
  useEditStore.setState({
    openPipeline: async (id, scope) => setSelection({ kind: "pipeline", scope: scope ?? "instance", id }),
  });
  usePipelineLink((then) => then?.(), () => address);
  useRunLink(
    (runId) => setSelection({ kind: "run", runId }),
    undefined,
    () => address,
  );
  useSelectionLinks({
    openPipeline: async (target) => {
      onOpenPipeline?.(target);
      if (!LISTED.includes(`${target.scope}/${target.id}`)) return false;
      setSelection({ kind: "pipeline", ...target });
      return true;
    },
    goHome: () => setSelection(HOME),
    address,
  });
  useAddressFollowsSelection(address, pageOpen);
  const label =
    selection.kind === "run"
      ? `run:${selection.runId}`
      : selection.kind === "pipeline"
        ? `pipeline:${selection.scope}/${selection.id}`
        : selection.kind;
  return (
    <>
      <p data-testid="selection">{label}</p>
      <button onClick={() => setSelection({ kind: "run", runId: "r1" })}>open r1</button>
      <button onClick={() => setSelection({ kind: "pipeline", scope: "instance", id: "deploy" })}>open deploy</button>
      <button onClick={() => setPageOpen((open) => !open)}>page</button>
      <Toaster />
    </>
  );
}

function selection() {
  return screen.getByTestId("selection").textContent;
}

beforeEach(() => {
  resetPages();
  resetToasts();
  window.history.replaceState(null, "", "/");
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url === "/runs/r1") return Response.json({ run_id: "r1", nodes: {}, node_defs: [] });
      if (url === "/pipelines") return Response.json([{ id: "deploy", name: "Deploy", scope: "instance" }]);
      return Response.json({ error: "run not found" }, { status: 404 });
    }),
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("the address follows the Sélection", () => {
  it("pushes the address of each opening", () => {
    render(<Shell />);
    const before = window.history.length;
    fireEvent.click(screen.getByText("open r1"));
    expect(window.location.hash).toBe("#/runs/r1");
    fireEvent.click(screen.getByText("open deploy"));
    expect(window.location.hash).toBe("#/pipelines/instance/deploy");
    expect(window.history.length).toBe(before + 2);
  });

  it("« Back » gives the Sélection before back, down to the home at the bare address", async () => {
    render(<Shell />);
    fireEvent.click(screen.getByText("open r1"));
    fireEvent.click(screen.getByText("open deploy"));

    act(() => window.history.back());
    await waitFor(() => expect(selection()).toBe("run:r1"));
    expect(window.location.hash).toBe("#/runs/r1");

    act(() => window.history.back());
    await waitFor(() => expect(selection()).toBe("home"));
    expect(window.location.hash).toBe("");
  });

  it("leaves a link pasted in the address bar alone until it is followed", async () => {
    window.history.replaceState(null, "", "/#/pipelines/repo/deploy");
    render(<Shell />);
    expect(window.location.hash).toBe("#/pipelines/repo/deploy");
    await waitFor(() => expect(selection()).toBe("pipeline:repo/deploy"));
    expect(window.location.hash).toBe("#/pipelines/repo/deploy");
  });

  it("gives the address back to the Sélection once an extension page closes, in place", () => {
    render(<Shell />);
    fireEvent.click(screen.getByText("open r1"));
    fireEvent.click(screen.getByText("page"));
    // The page writes its own link meanwhile.
    window.history.pushState(null, "", "/#/ext/demo/topbar/end");
    window.history.pushState(null, "", "/");
    const before = window.history.length;
    fireEvent.click(screen.getByText("page"));
    expect(window.location.hash).toBe("#/runs/r1");
    expect(window.history.length).toBe(before);
  });

  it("leaves the link that closed an extension page to be followed", async () => {
    render(<Shell />);
    fireEvent.click(screen.getByText("page"));
    window.history.pushState(null, "", "/#/ext/demo/topbar/end");
    // A command of the page follows a link toward a Run: the page closes before the Run opens.
    act(() => {
      window.location.hash = "#/runs/r1";
    });
    fireEvent.click(screen.getByText("page"));
    expect(window.location.hash).toBe("#/runs/r1");
    await waitFor(() => expect(selection()).toBe("run:r1"));
    expect(window.location.hash).toBe("#/runs/r1");
    act(() => window.history.back());
    await waitFor(() => expect(window.location.hash).toBe("#/ext/demo/topbar/end"));
  });
});

describe("#/pipelines/<scope>/<id>", () => {
  it("opens the Pipeline of that scope: two Pipelines of one id each by their link", async () => {
    const opened: PipelineTarget[] = [];
    window.history.replaceState(null, "", "/#/pipelines/library/deploy");
    const { unmount } = render(<Shell onOpenPipeline={(t) => opened.push(t)} />);
    await waitFor(() => expect(selection()).toBe("pipeline:library/deploy"));
    unmount();

    window.history.replaceState(null, "", "/#/pipelines/repo/deploy");
    render(<Shell onOpenPipeline={(t) => opened.push(t)} />);
    await waitFor(() => expect(selection()).toBe("pipeline:repo/deploy"));
    expect(opened).toEqual([
      { scope: "library", id: "deploy" },
      { scope: "repo", id: "deploy" },
    ]);
  });

  it("toward an unknown Pipeline opens the home with an error", async () => {
    render(<Shell />);
    fireEvent.click(screen.getByText("open r1"));
    act(() => {
      window.location.hash = "#/pipelines/instance/ghost";
    });
    expect(await screen.findByTestId("toast-error")).toHaveTextContent(
      "Pipeline “ghost” (instance) not found: this link can't be opened.",
    );
    expect(selection()).toBe("home");
    expect(window.location.hash).toBe("");
  });
});

describe("#/pipelines/<name>, beside the Sélection's address", () => {
  it("takes the Pipeline's Sélection address in place: « Back » returns to the Run it was followed from", async () => {
    render(<Shell />);
    fireEvent.click(screen.getByText("open r1"));
    expect(window.location.hash).toBe("#/runs/r1");
    act(() => {
      window.location.hash = "#/pipelines/Deploy";
    });
    const entries = window.history.length;
    await waitFor(() => expect(selection()).toBe("pipeline:instance/deploy"));
    expect(window.location.hash).toBe("#/pipelines/instance/deploy");
    expect(window.history.length).toBe(entries);

    act(() => window.history.back());
    await waitFor(() => expect(selection()).toBe("run:r1"));
    expect(window.location.hash).toBe("#/runs/r1");
  });
});

// CORE-482: a node picked in the Mode Chat names itself in the address.
describe("writeNodeAddress", () => {
  it("pushes the node's link, the entry left naming the node it showed", async () => {
    const { writeNodeAddress } = await import("./useSelectionAddress");
    window.history.replaceState(null, "", "#/runs/r1");
    writeNodeAddress("r1", "planner", "check");
    expect(window.location.hash).toBe("#/runs/r1/nodes/check");
    window.history.back();
    await waitFor(() => expect(window.location.hash).toBe("#/runs/r1/nodes/planner"));
  });

  it("makes the entry left name the node shown, even when it named another", async () => {
    const { writeNodeAddress } = await import("./useSelectionAddress");
    window.history.replaceState(null, "", "#/runs/r1/nodes/old");
    writeNodeAddress("r1", "planner", "check");
    window.history.back();
    await waitFor(() => expect(window.location.hash).toBe("#/runs/r1/nodes/planner"));
  });

  it("writes nothing when the node stays", async () => {
    const { writeNodeAddress } = await import("./useSelectionAddress");
    window.history.replaceState(null, "", "#/runs/r1/nodes/planner");
    const before = window.history.length;
    writeNodeAddress("r1", "planner", "planner");
    expect(window.location.hash).toBe("#/runs/r1/nodes/planner");
    expect(window.history.length).toBe(before);
  });
});
