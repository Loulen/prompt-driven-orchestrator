/**
 * The Settings' icon shows what the pages of `settings/page` ask attention for
 * (contract 1.10): the sum of their counters, named in its accessible name.
 */

import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ExtensionEntry } from "../shared/generated/ExtensionEntry";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import TopBar from "./TopBar";

const EXTENSION = {
  id: "demo",
  name: "Demo",
  version: "1.0.0",
  ui: {
    bundle_url: "/ext/demo/ui.js",
    react_major: hostReactMajor(),
    ui_module_major: null,
    contributions: [
      { location: "settings/page", id: "rules", label: "Rules", type: "page", component: "Rules", counter: "/ext/demo/v1/attention" },
    ],
    commands: [],
    locations: [],
  },
} as unknown as ExtensionEntry;

function serve(count: number) {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string) => {
      if (url === "/ext") return new Response(JSON.stringify([EXTENSION]), { status: 200 });
      if (url === "/ext/demo/v1/attention") {
        return new Response(JSON.stringify({ count, detail: "One rule to review" }), { status: 200 });
      }
      return new Response("not found", { status: 404 });
    }),
  );
}

beforeEach(() => {
  resetExtensions();
  setBundleLoader(async () => ({ Rules: () => null }));
});
afterEach(() => {
  vi.unstubAllGlobals();
  resetExtensions();
});

const renderBar = () => render(<TopBar onOpenSettings={() => {}} onOpenStats={() => {}} />);

it("counts what the pages of the Settings ask attention for", async () => {
  serve(1);
  renderBar();
  await waitFor(() => expect(screen.getByTestId("open-settings")).toHaveAccessibleName("Settings, 1"));
  expect(screen.getByTestId("open-settings")).toHaveTextContent("1");
});

it("shows nothing while no page asks for any", async () => {
  serve(0);
  renderBar();
  await waitFor(() => expect(vi.mocked(fetch)).toHaveBeenCalledWith("/ext/demo/v1/attention", expect.anything()));
  expect(screen.getByTestId("open-settings")).toHaveAccessibleName("Settings");
  expect(screen.getByTestId("open-settings")).toHaveTextContent("");
});
