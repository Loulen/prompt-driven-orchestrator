/**
 * The full-window host only ever shows a *page* (CORE-165): a deep link toward
 * an extension that declares a panel before its page at `topbar/end` opens the
 * page, and an open entry naming a panel renders nothing full-window.
 */
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import type { UiContribution } from "../generated/UiContribution";
import { hasCloseGuard, resetCloseGuards, type CloseGuard } from "./closeGuard";
import type { PageProps } from "./contract";
import { openPage, resetPages, syncWithAddress, togglePage, usePages } from "./deepLink";
import ExtensionContextProvider from "./ExtensionContextProvider";
import ExtensionPageHost from "./ExtensionPageHost";
import { hostReactMajor } from "./shared";
import { resetExtensions, setBundleLoader, useExtensionsLoaded } from "./store";

vi.mock("../../run/store/useDaemonSocket", () => ({ subscribe: () => () => {} }));

const contributions: UiContribution[] = [
  { location: "topbar/end", id: "inbox", label: "Inbox", type: "panel", component: "InboxPanel" },
  { location: "topbar/end", id: "pages", label: "Demo pages", type: "page", component: "PagesPage" },
  { location: "topbar/end", id: "editor", label: "Editor", type: "page", component: "EditorPage" },
];

/** What the editor's guard answers, set by each test. */
let editorGuard: CloseGuard | null = null;

/** A page that guards its close while `editorGuard` is set, and can close itself. */
function EditorPage({ shell }: PageProps) {
  useEffect(() => {
    shell.setCloseGuard(editorGuard);
  }, [shell]);
  return (
    <div>
      <p>editor page</p>
      <button type="button" onClick={() => shell.close()}>
        save and close
      </button>
      <button type="button" onClick={() => shell.setCloseGuard(null)}>
        saved
      </button>
    </div>
  );
}

const demo: ExtensionEntry = {
  id: "demo",
  name: "Demo",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/demo/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions,
    commands: [],
    locations: [],
  },
};

const bundle = {
  InboxPanel: () => <p>inbox panel</p>,
  PagesPage: ({ context }: PageProps) => <p>{`pages page at ${context.path}`}</p>,
  EditorPage,
};

beforeEach(() => {
  resetExtensions();
  resetPages();
  window.history.replaceState(null, "", "/");
  setBundleLoader(async () => bundle);
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) =>
      url === "/ext" ? Response.json([demo]) : new Response("not found", { status: 404 }),
    ),
  );
});

afterEach(() => {
  editorGuard = null;
  resetCloseGuards();
  vi.unstubAllGlobals();
  resetExtensions();
  resetPages();
  window.history.replaceState(null, "", "/");
});

/** The host, with a probe that says once every bundle is loaded. */
function Probe() {
  return useExtensionsLoaded() ? <span data-testid="loaded" /> : null;
}

function host() {
  return render(
    <ExtensionContextProvider selectedRun={null} runs={[]} projects={[]}>
      <ExtensionPageHost />
      <Probe />
    </ExtensionContextProvider>,
  );
}

describe("ExtensionPageHost", () => {
  it("opens the page, not the panel declared before it, on a deep link", async () => {
    window.history.replaceState(null, "", "/#/ext/demo/topbar/end/x");
    host();
    const page = await screen.findByTestId("extension-page");
    expect(page).toHaveTextContent("pages page at x");
    expect(page).toHaveTextContent("Demo pages");
    expect(screen.queryByText("inbox panel")).toBeNull();
  });

  it("renders nothing full-window when the open entry names a panel", async () => {
    host();
    await screen.findByTestId("loaded");
    act(() => {
      usePages.setState({ open: { key: "demo:inbox", extension: "demo", location: "topbar/end", path: "" } });
    });
    expect(screen.queryByTestId("extension-page")).toBeNull();
    expect(screen.queryByText("inbox panel")).toBeNull();
  });
});

describe("ExtensionPageHost: the page's close guard (IIP-11)", () => {
  const editor = { key: "demo:editor", extension: "demo", location: "topbar/end", path: "" } as const;

  async function openEditor() {
    host();
    await screen.findByTestId("loaded");
    act(() => openPage(editor));
    await screen.findByText("editor page");
  }
  const close = () => fireEvent.click(screen.getByRole("button", { name: "Close Editor" }));

  it("asks the guard on ✕ and Escape: false keeps the page, true closes it", async () => {
    let answer = false;
    const guard = vi.fn(() => answer);
    editorGuard = guard;
    await openEditor();
    close();
    expect(guard).toHaveBeenCalledTimes(1);
    expect(screen.getByText("editor page")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(guard).toHaveBeenCalledTimes(2);
    expect(usePages.getState().open?.key).toBe("demo:editor");
    answer = true;
    close();
    expect(usePages.getState().open).toBeNull();
    expect(screen.queryByText("editor page")).toBeNull();
  });

  it("waits for an asynchronous guard, ignoring a second ✕ meanwhile", async () => {
    let answer!: (value: boolean) => void;
    const guard = vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve)));
    editorGuard = guard;
    await openEditor();
    close();
    close();
    expect(guard).toHaveBeenCalledTimes(1);
    expect(screen.getByText("editor page")).toBeInTheDocument();
    await act(async () => answer(true));
    expect(usePages.getState().open).toBeNull();
  });

  it("closes when the guard rejects, its error in the console", async () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    editorGuard = () => Promise.reject(new Error("boom"));
    await openEditor();
    await act(async () => close());
    expect(usePages.getState().open).toBeNull();
    expect(error).toHaveBeenCalled();
    error.mockRestore();
  });

  it("forgets the waiting gesture when Back takes the page away: the late answer closes nothing", async () => {
    let answer!: (value: boolean) => void;
    editorGuard = () => new Promise<boolean>((resolve) => (answer = resolve));
    await openEditor();
    close();
    // Back, to another page, while the confirmation is open.
    act(() => {
      window.history.replaceState(null, "", "/#/ext/demo/topbar/end/x");
      syncWithAddress();
    });
    await screen.findByText("pages page at x");
    await act(async () => answer(true));
    expect(usePages.getState().open?.key).toBe("demo:pages");
    // The next gesture is not ignored.
    act(() => togglePage({ ...editor, key: "demo:pages" }));
    expect(usePages.getState().open).toBeNull();
  });

  it("asks the guard on a second click of the page's top-bar entry", async () => {
    const guard = vi.fn(() => false);
    editorGuard = guard;
    await openEditor();
    act(() => togglePage(editor));
    expect(guard).toHaveBeenCalledTimes(1);
    expect(usePages.getState().open?.key).toBe("demo:editor");
    // Another page's entry leaves it too.
    act(() => togglePage({ ...editor, key: "demo:pages" }));
    expect(guard).toHaveBeenCalledTimes(2);
    expect(usePages.getState().open?.key).toBe("demo:editor");
  });

  it("lets `shell.close()` close without asking, and the guard falls with the page", async () => {
    const guard = vi.fn(() => false);
    editorGuard = guard;
    await openEditor();
    expect(hasCloseGuard("topbar")).toBe(true);
    fireEvent.click(screen.getByText("save and close"));
    expect(guard).not.toHaveBeenCalled();
    expect(usePages.getState().open).toBeNull();
    expect(hasCloseGuard("topbar")).toBe(false);
  });

  it("closes at once once the page removed its guard", async () => {
    const guard = vi.fn(() => false);
    editorGuard = guard;
    await openEditor();
    fireEvent.click(screen.getByText("saved"));
    close();
    expect(guard).not.toHaveBeenCalled();
    expect(usePages.getState().open).toBeNull();
  });
});
