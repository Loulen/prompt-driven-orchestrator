/**
 * Settings › Extensions › Installed: « Open in the Marketplace » on a row installed from a Source,
 * and its update (the version waiting, the Update button, the confirmation of a removal that
 * changes what is authorized).
 */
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

vi.mock("../../../marketplace/api/marketplace", () => ({
  fetchMarketplace: vi.fn(async () => []),
  fetchReadme: vi.fn(),
  installFromSource: vi.fn(),
  switchVersion: vi.fn(),
}));

const api = await import("../../api/installedExtensions");
const market = await import("../../../marketplace/api/marketplace");
const { listing, version } = await import("../../../marketplace/testing");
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

describe("Update", () => {
  const ROWS: ExtensionView[] = [
    { ...row("demo", "acme/tools"), data_dir: "/home/me/.pdo/extensions/demo" },
    { ...row("gate", "acme/tools"), answers_rights: true },
  ];

  beforeEach(() => {
    vi.mocked(market.switchVersion).mockClear();
    vi.mocked(api.fetchInstalledExtensions).mockResolvedValue(ROWS);
    vi.mocked(market.fetchMarketplace).mockResolvedValue([
      listing({
        id: "demo",
        installed: { version: "0.1.0", state: "running", update_available: "0.2.0", powers: version({ version: "0.1.0" }).powers },
      }),
      listing({
        id: "gate",
        installed: { version: "0.1.0", state: "running", update_available: "0.2.0", answers_rights: true },
      }),
    ]);
    vi.mocked(market.switchVersion).mockResolvedValue({ ...row("demo", "acme/tools"), version: "0.2.0" });
  });

  function mount() {
    render(
      <PageContext.Provider value={{ dirty: new Set<string>(), category: "Extensions" }}>
        <InstalledSection active pages={[]} onOpenPage={vi.fn()} />
      </PageContext.Provider>,
    );
  }

  it("shows the version waiting next to the version and updates in one click", async () => {
    mount();
    const line = await screen.findByTestId("installed-extension-demo");
    expect(await within(line).findByText("0.2.0")).toBeInTheDocument();
    await userEvent.click(within(line).getByRole("button", { name: "Update" }));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalledWith("acme/tools", "demo", "0.2.0", true));
  });

  it("asks first for an extension that answers authorization or identity", async () => {
    mount();
    const line = await screen.findByTestId("installed-extension-gate");
    await userEvent.click(await within(line).findByRole("button", { name: "Update" }));
    expect(await screen.findByTestId("marketplace-version-confirm")).toHaveTextContent("Requests are refused during the swap.");
    expect(market.switchVersion).not.toHaveBeenCalled();
  });

  it("names where the data is kept, and what removing an extension that answers rights changes", async () => {
    vi.mocked(api.removeExtension).mockResolvedValue(undefined);
    mount();
    const demo = await screen.findByTestId("installed-extension-demo");
    await userEvent.click(within(demo).getByRole("button", { name: "demo actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(await screen.findByText("Data kept in /home/me/.pdo/extensions/demo")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));

    const gate = screen.getByTestId("installed-extension-gate");
    await userEvent.click(within(gate).getByRole("button", { name: "gate actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(await screen.findByText(/decides rights and identity/)).toBeInTheDocument();
  });
});
