/** Settings › Extensions › Installed: « Open in the Marketplace » on a row installed from a Source. */
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { PageContext } from "../settingsSurface/search";

vi.mock("../../api/installedExtensions", () => ({
  fetchInstalledExtensions: vi.fn(),
  fetchExtensionContract: vi.fn().mockResolvedValue({ contract: "1.0", oldest_major: 1 }),
  installExtensionFromFile: vi.fn(),
  restartExtension: vi.fn(),
  removeExtension: vi.fn(),
}));

const api = await import("../../api/installedExtensions");
const { default: InstalledSection } = await import("./InstalledSection");

const row = (id: string, source: string): ExtensionView => ({
  id, name: id, version: "0.1.0", kind: "installed", state: "running", source,
});

beforeEach(() => {
  vi.mocked(api.fetchInstalledExtensions).mockResolvedValue([
    row("demo", "acme/tools"),
    row("loose", "From a file"),
    row("orphan", "No Source"),
  ]);
});

async function menuOf(id: string, onOpenMarketplace = vi.fn()) {
  render(
    <PageContext.Provider value={{ dirty: new Set<string>(), category: "Extensions" }}>
      <InstalledSection active pages={[]} onOpenPage={vi.fn()} onOpenMarketplace={onOpenMarketplace} />
    </PageContext.Provider>,
  );
  const line = await screen.findByTestId(`installed-extension-${id}`);
  await userEvent.click(within(line).getByRole("button", { name: `${id} actions` }));
  return onOpenMarketplace;
}

describe("Open in the Marketplace", () => {
  it("leads to the extension's Source and id", async () => {
    const open = await menuOf("demo");
    await userEvent.click(screen.getByRole("menuitem", { name: "Open in the Marketplace" }));
    await waitFor(() => expect(open).toHaveBeenCalledWith({ source: "acme/tools", id: "demo" }));
  });

  it("is not offered for an extension without a Source", async () => {
    await menuOf("loose");
    expect(screen.queryByRole("menuitem", { name: "Open in the Marketplace" })).not.toBeInTheDocument();
  });

  it("shows « No Source » for an extension whose Source was removed", async () => {
    await menuOf("orphan");
    expect(within(screen.getByTestId("installed-extension-orphan")).getByText("No Source")).toBeInTheDocument();
  });
});
