/**
 * The Workbench's top bar: the command field and its palette, the core's
 * icons each named in a tooltip, the extensions' `topbar/end` icons before
 * them, and the theme.
 */

import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import { resetPages, usePages } from "../shared/extensions/deepLink";
import { setMode, setTheme } from "../hooks/useTheme";
import { runCreationRights, UNKNOWN_RIGHTS } from "../run/model/runCreationRights";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import type { Project } from "../workspace/model/project";
import { usePalette } from "./palette/paletteStore";
import TopBar from "./TopBar";

/** An extension with one page at `location` (`topbar/end` by default). */
function withPage(id: string, label: string, location: "topbar/end" | "topbar/start" = "topbar/end"): ExtensionEntry {
  return {
    id,
    name: label,
    version: "1.0.0",
    ui: {
      bundle_url: `/ext/${id}/ui.js`,
      react_major: hostReactMajor(),
      ui_module_major: null,
      contributions: [{ location, id: "home", label, type: "page", component: "Home" }],
      commands: [],
      locations: [],
    },
  } as ExtensionEntry;
}

function serve(extensions: ExtensionEntry[]) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url === "/ext"
        ? new Response(JSON.stringify(extensions), { status: 200 })
        : new Response("not found", { status: 404 }),
    ),
  );
}

function renderBar(onNewRun = vi.fn(), open: { settingsOpen?: boolean; statsOpen?: boolean } = {}) {
  const handlers = { onOpenSettings: vi.fn(), onOpenStats: vi.fn(), onNewRun };
  render(<TopBar {...handlers} {...open} />);
  return handlers;
}

/** The tooltip a hover on `el` shows. */
async function tooltipOf(el: HTMLElement): Promise<string> {
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
  const tip = await screen.findByTestId("tooltip-content");
  const text = tip.textContent ?? "";
  fireEvent.pointerLeave(el);
  await waitFor(() => expect(screen.queryByTestId("tooltip-content")).toBeNull());
  return text;
}

beforeEach(() => {
  resetExtensions();
  resetPages();
  usePalette.getState().hide();
  useRunCreationRightsStore.setState({ rights: UNKNOWN_RIGHTS, projects: [] });
  setBundleLoader(async () => ({ Home: () => <p>home</p> }));
  serve([]);
});

afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
  setMode("dark");
});

describe("the top bar", () => {
  it("names each of its icons in a tooltip", async () => {
    renderBar();
    expect(await tooltipOf(screen.getByTestId("topbar-new-run"))).toBe("New run");
    expect(await tooltipOf(screen.getByTestId("open-stats"))).toBe("Stats");
    expect(await tooltipOf(screen.getByTestId("open-settings"))).toBe("Settings");
    expect(await tooltipOf(screen.getByTestId("dark-mode-toggle"))).toBe("Dark mode off");
  });

  it("opens Stats, Settings and New run", () => {
    const handlers = renderBar();
    fireEvent.click(screen.getByTestId("open-stats"));
    fireEvent.click(screen.getByTestId("open-settings"));
    fireEvent.click(screen.getByTestId("topbar-new-run"));
    expect(handlers.onOpenStats).toHaveBeenCalledTimes(1);
    expect(handlers.onOpenSettings).toHaveBeenCalledTimes(1);
    expect(handlers.onNewRun).toHaveBeenCalledTimes(1);
  });

  it("greys New run, with its reason, where no Projet allows a Run", async () => {
    const P1 = { id: "p1", name: "One", members: ["/r"] } as unknown as Project;
    useRunCreationRightsStore.setState({
      rights: runCreationRights([P1], [
        { decision: "deny", reason: "rule r-7", sentence: "You can't create Runs here. Ask an administrator." },
        { decision: "deny", reason: "rule r-7", sentence: "You can't create Runs here. Ask an administrator." },
        { decision: "deny", reason: "rule r-7", sentence: "You can't create Runs here. Ask an administrator." },
      ]),
    });
    const handlers = renderBar();
    const button = screen.getByTestId("topbar-new-run");
    expect(button).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(button);
    expect(handlers.onNewRun).not.toHaveBeenCalled();
    const tip = await tooltipOf(button);
    expect(tip).toContain("You can't create Runs here. Ask an administrator.");
    expect(tip).not.toContain("rule r-7");
  });

  it("switches the Dark mode only, the Theme untouched", () => {
    setTheme("classic");
    setMode("dark");
    renderBar();
    fireEvent.click(screen.getByTestId("dark-mode-toggle"));
    expect(document.documentElement.getAttribute("data-mode")).toBe("light");
    expect(document.documentElement.getAttribute("data-theme")).toBe("classic");
    setTheme("acogni");
  });

  it("exposes the Dark mode as a toggle under a stable name, its tooltip naming the action", async () => {
    setMode("dark");
    renderBar();
    const toggle = screen.getByRole("button", { name: "Dark mode" });
    expect(toggle).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(toggle).toHaveAccessibleName("Dark mode");
    expect(await tooltipOf(toggle)).toBe("Dark mode on");
  });

  it("orders the core's icons: New run, Stats, Dark mode, Settings, then the account (CORE-373)", () => {
    renderBar();
    const order = ["topbar-new-run", "open-stats", "dark-mode-toggle", "open-settings"].map((id) =>
      screen.getByTestId(id),
    );
    for (let i = 1; i < order.length; i++) {
      expect(order[i - 1].compareDocumentPosition(order[i])).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    }
  });

  it("puts the extensions' topbar/end icons before the core's, one tooltip each", async () => {
    serve([withPage("one", "Docs"), withPage("two", "Reports"), withPage("three", "Deployments")]);
    renderBar();
    const group = await screen.findByRole("group", { name: "Extensions" });
    await waitFor(() => expect(within(group).getAllByRole("button")).toHaveLength(3));
    const names = within(group).getAllByRole("button").map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual(["Docs", "Reports", "Deployments"]);
    // Before New run: the group comes first in the right-hand cluster.
    expect(group.compareDocumentPosition(screen.getByTestId("topbar-new-run"))).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(await tooltipOf(within(group).getAllByRole("button")[1])).toBe("Reports");
  });
});

describe("the mark of the Marque (CORE-225)", () => {
  afterEach(() => {
    delete document.documentElement.dataset.brand;
  });

  it("is PDO's on the vanilla binary: without a way home, an image, never a control, and a single gear in the bar", () => {
    renderBar();
    const mark = within(screen.getByTestId("topbar")).getByRole("img", { name: "PDO" });
    expect(mark.closest("button, a")).toBeNull();
    expect(mark).not.toHaveAttribute("tabindex");
    // The gear of Acogni is Settings' icon, and only Settings'.
    const gears = within(screen.getByTestId("topbar")).getAllByTestId("acogni-gear");
    expect(gears).toHaveLength(1);
    expect(screen.getByTestId("open-settings")).toContainElement(gears[0]);
  });

  it("is Acogni Driver's when the daemon declares it", () => {
    document.documentElement.dataset.brand = "acogni-driver";
    renderBar();
    expect(within(screen.getByTestId("topbar")).getByRole("img", { name: "Acogni Driver" })).toBeInTheDocument();
  });
});

describe("the command field", () => {
  it("opens the palette on a click, says when nothing matches, and Escape closes it", async () => {
    renderBar();
    expect(screen.queryByTestId("command-palette")).toBeNull();
    fireEvent.click(screen.getByTestId("command-field"));
    const input = screen.getByTestId("command-palette-input");
    await waitFor(() => expect(input).toHaveFocus());
    // Nothing matches: the support agent's group alone offers to ask it.
    fireEvent.change(input, { target: { value: "deploy" } });
    expect(screen.queryByTestId("command-palette-empty")).toBeNull();
    expect(screen.getByTestId("palette-group-support")).toHaveTextContent("Ask the support agent: deploy");
    // Under `>`, no command matches.
    fireEvent.change(input, { target: { value: ">deploy" } });
    expect(screen.getByTestId("command-palette-empty")).toHaveTextContent("No match");
    fireEvent.keyDown(input, { key: "Escape" });
    expect(screen.queryByTestId("command-palette")).toBeNull();
    // Closed, the query is gone.
    expect(usePalette.getState().query).toBe("");
  });

  it("opens and closes with Ctrl+K, and closes on a click outside", () => {
    renderBar();
    act(() => {
      fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    });
    expect(screen.getByTestId("command-palette")).toBeInTheDocument();
    act(() => {
      fireEvent.keyDown(window, { key: "K", metaKey: true });
    });
    expect(screen.queryByTestId("command-palette")).toBeNull();
    fireEvent.click(screen.getByTestId("command-field"));
    fireEvent.mouseDown(screen.getByTestId("command-palette-scrim"));
    expect(screen.queryByTestId("command-palette")).toBeNull();
  });
});

describe("the entry of the surface open under the bar (CORE-183)", () => {
  it("selects Settings or Stats while it is open, a toggle for assistive technologies", () => {
    renderBar(vi.fn(), { settingsOpen: true });
    expect(screen.getByTestId("open-settings")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("open-stats")).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByTestId("open-settings")).toHaveClass("sh-tb__surface");
  });

  it("selects a topbar/end page's icon while its page is open; a second click closes it", async () => {
    serve([withPage("one", "Docs"), withPage("two", "Reports")]);
    renderBar();
    const docs = await screen.findByTestId("extension-topbar-end-one:home");
    expect(docs).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(docs);
    expect(usePages.getState().open?.key).toBe("one:home");
    expect(docs).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("extension-topbar-end-two:home")).toHaveAttribute("aria-pressed", "false");
    // Another icon replaces the page.
    fireEvent.click(screen.getByTestId("extension-topbar-end-two:home"));
    expect(usePages.getState().open?.key).toBe("two:home");
    expect(docs).toHaveAttribute("aria-pressed", "false");
    // A second click on the selected one closes its page.
    fireEvent.click(screen.getByTestId("extension-topbar-end-two:home"));
    expect(usePages.getState().open).toBeNull();
  });

  it("selects a topbar/start entry while its page is open; a second click closes it", async () => {
    serve([withPage("nav", "Events", "topbar/start")]);
    renderBar();
    const entry = await screen.findByTestId("extension-nav-nav:home");
    fireEvent.click(entry);
    expect(usePages.getState().open?.location).toBe("topbar/start");
    expect(entry).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(entry);
    expect(usePages.getState().open).toBeNull();
    expect(entry).toHaveAttribute("aria-pressed", "false");
  });

  it("keeps the page open while Escape only closes the command palette over it", async () => {
    serve([withPage("one", "Docs")]);
    renderBar();
    fireEvent.click(await screen.findByTestId("extension-topbar-end-one:home"));
    await screen.findByTestId("extension-page");
    fireEvent.click(screen.getByTestId("command-field"));
    fireEvent.keyDown(screen.getByTestId("command-palette-input"), { key: "Escape" });
    expect(screen.queryByTestId("command-palette")).toBeNull();
    expect(screen.getByTestId("extension-page")).toBeInTheDocument();
    // Escape again, outside the palette: the page closes.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(usePages.getState().open).toBeNull();
  });
});

describe("the way home (CORE-376)", () => {
  function renderWithHome() {
    const onHome = vi.fn();
    render(<TopBar onOpenSettings={vi.fn()} onOpenStats={vi.fn()} onNewRun={vi.fn()} onHome={onHome} />);
    return onHome;
  }

  it("is the mark of the Marque and Home, both under the tooltip « Home »", async () => {
    const onHome = renderWithHome();
    const mark = screen.getByTestId("topbar-mark-home");
    const home = screen.getByTestId("topbar-home");
    expect(mark).toHaveAccessibleName("Home");
    expect(home).toHaveAccessibleName("Home");
    expect(await tooltipOf(mark)).toBe("Home");
    expect(await tooltipOf(home)).toBe("Home");
    fireEvent.click(mark);
    fireEvent.click(home);
    expect(onHome).toHaveBeenCalledTimes(2);
  });

  it("puts Home at the head of the extensions' topbar/end icons", async () => {
    serve([withPage("one", "Docs")]);
    renderWithHome();
    const group = await screen.findByRole("group", { name: "Extensions" });
    expect(screen.getByTestId("topbar-home").compareDocumentPosition(group)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("closes an extension page open full-window through the shell, the cross still closing it", async () => {
    serve([withPage("one", "Docs")]);
    const onHome = vi.fn(() => usePages.setState({ open: null, requested: null }));
    render(<TopBar onOpenSettings={vi.fn()} onOpenStats={vi.fn()} onHome={onHome} />);
    fireEvent.click(await screen.findByTestId("extension-topbar-end-one:home"));
    expect(await screen.findByTestId("extension-page")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("topbar-mark-home"));
    await waitFor(() => expect(screen.queryByTestId("extension-page")).toBeNull());
    expect(onHome).toHaveBeenCalledTimes(1);
  });
});

describe("TopBar, the mode of a Run's page (CORE-481)", () => {
  it("has no entry of the page mode", () => {
    render(<TopBar onOpenSettings={() => {}} onOpenStats={() => {}} onHome={() => {}} onNewRun={() => {}} />);
    expect(screen.queryByRole("button", { name: /chat view|canvas view|classic view/i })).toBeNull();
    expect(screen.queryByTestId("topbar-chat-mode")).toBeNull();
    expect(screen.queryByTestId("topbar-canvas-mode")).toBeNull();
  });
});
