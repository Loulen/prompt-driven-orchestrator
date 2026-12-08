/**
 * The icon an extension shows for itself, on the label of its sections in the
 * modals (`project/edit`, `run/new`): the one it declares, else its first
 * page's, else the first letter of its name.
 */

import { render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../generated/ExtensionEntry";
import type { UiContribution } from "../generated/UiContribution";
import { extensionIconUrl, modalSection } from "./sectionLayout";

function entry(icon: string | undefined, contributions: UiContribution[]): ExtensionEntry {
  return {
    id: "demo",
    name: "Demo",
    version: "1.0.0",
    ui: {
      bundle_url: "/ext/demo/ui.js",
      react_major: 19,
      ui_module_major: null,
      ...(icon ? { icon } : {}),
      contributions,
      commands: [],
      locations: [],
    },
  };
}

const section = { location: "run/new", id: "s", label: "S", type: "section", component: "S" } as UiContribution;
const page = {
  location: "topbar/end",
  id: "p",
  label: "P",
  type: "page",
  component: "P",
  icon: "/ext/demo/page.svg",
} as UiContribution;

describe("extensionIconUrl", () => {
  it("is the icon the extension declares, when it has no page", () => {
    expect(extensionIconUrl(entry("/ext/demo/logo.svg", [section]))).toBe("/ext/demo/logo.svg");
  });

  it("prefers the declared icon to its first page's", () => {
    expect(extensionIconUrl(entry("/ext/demo/logo.svg", [section, page]))).toBe("/ext/demo/logo.svg");
  });

  it("falls back to its first page's icon", () => {
    expect(extensionIconUrl(entry(undefined, [section, page]))).toBe("/ext/demo/page.svg");
  });

  it("is null without either", () => {
    expect(extensionIconUrl(entry(undefined, [section]))).toBeNull();
    expect(extensionIconUrl({ id: "bare", name: "Bare", version: "0.1.0" })).toBeNull();
  });
});

describe("a modal's section", () => {
  beforeEach(() => {
    // Every icon loads: the probe settles at once.
    class LoadingImage {
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      set src(_: string) {
        queueMicrotask(() => this.onload?.());
      }
    }
    vi.stubGlobal("Image", LoadingImage);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("labels the section with the icon its page-less extension declares", async () => {
    const extension = entry("/ext/demo/declared.svg", [section]);
    render(modalSection({ key: "demo:s", label: "S", extension, body: <p>body</p> }));
    const tag = screen.getByRole("img", { name: "Demo" });
    await waitFor(() => expect(within(tag).getByTestId("extension-icon")).toBeInTheDocument());
    expect(within(tag).getByTestId("extension-icon").getAttribute("style")).toContain("/ext/demo/declared.svg");
    expect(within(tag).queryByTestId("extension-icon-fallback")).toBeNull();
  });

  it("shows the boxed first letter when the extension has no icon at all", () => {
    const extension = entry(undefined, [section]);
    render(modalSection({ key: "demo:s", label: "S", extension, body: <p>body</p> }));
    const tag = screen.getByRole("img", { name: "Demo" });
    expect(within(tag).getByTestId("extension-icon-fallback")).toHaveTextContent("D");
  });
});
