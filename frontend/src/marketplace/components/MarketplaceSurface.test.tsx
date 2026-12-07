/**
 * The Marketplace surface: the list of what the Sources publish, its search
 * and tabs, the detail of one extension, the install confirmation, the rights
 * of the caller, and the silence about an unreadable Source.
 */
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Decision } from "../../shared/authorization/api";
import { listing, powers, source, version } from "../testing";

vi.mock("../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(),
}));
vi.mock("../api/marketplace", () => ({
  fetchMarketplace: vi.fn(),
  fetchReadme: vi.fn(),
  installFromSource: vi.fn(),
  switchVersion: vi.fn(),
}));
vi.mock("../api/sources", () => ({
  fetchSources: vi.fn(),
  addSource: vi.fn(),
  removeSource: vi.fn(),
  replaceSourceToken: vi.fn(),
  refreshSource: vi.fn(),
  refreshSources: vi.fn(),
}));
vi.mock("../../settings/api/installedExtensions", () => ({
  fetchInstalledExtensions: vi.fn(async () => []),
  installExtensionFromFile: vi.fn(),
  restartExtension: vi.fn(),
  removeExtension: vi.fn(),
  purgeExtensionData: vi.fn(),
}));

const { askAuthorization } = await import("../../shared/authorization/api");
const market = await import("../api/marketplace");
const sourcesApi = await import("../api/sources");
const { useMarketplaceStore } = await import("../store/marketplaceStore");
const { useSourcesStore } = await import("../store/sourcesStore");
const { default: MarketplaceSurface } = await import("./MarketplaceSurface");

const NO_BUILD = {
  kind: "platform" as const,
  short: "No build for this platform",
  reason: "this version has no executable for x86_64-unknown-linux-gnu",
};

const LISTINGS = [
  listing({
    id: "demo",
    siblings: [{ id: "other", name: "Other" }],
    versions: [
      version({
        version: "0.2.0",
        powers: powers([
          { group: "rights", label: "Decides who may do what in every Projet", origin: "authorize" },
          { group: "does", label: "Is told of everything that happens: Runs, Nodes, edits", origin: "on_event" },
          { group: "adds", label: "Adds a page to Settings", origin: "settings" },
        ]),
      }),
      version({ version: "0.1.0" }),
    ],
  }),
  listing({ id: "other", name: "Other", versions: [version({ version: "1.0.0", compatible: false, incompatibility: NO_BUILD })] }),
  listing({ id: "kept", installed: { version: "0.3.0", state: "running", update_available: "0.4.0" } }),
];

function answer(refusal?: string) {
  vi.mocked(askAuthorization).mockImplementation(async (questions) =>
    questions.map((): Decision => (refusal ? { decision: "deny", reason: "the rules", sentence: refusal } : { decision: "allow" })),
  );
}

function renderSurface(props: Partial<React.ComponentProps<typeof MarketplaceSurface>> = {}) {
  const onClose = vi.fn();
  render(<MarketplaceSurface open onClose={onClose} onOpenSettings={vi.fn()} {...props} />);
  return { onClose };
}

beforeEach(() => {
  vi.clearAllMocks();
  useMarketplaceStore.setState({ listings: null, error: null });
  useSourcesStore.setState({ sources: null, error: null });
  answer();
  vi.mocked(market.fetchMarketplace).mockResolvedValue(LISTINGS);
  vi.mocked(market.fetchReadme).mockResolvedValue({ markdown: "# Demo readme", base: "https://raw.githubusercontent.com/acme/tools/main/extensions/demo/README.md" });
  vi.mocked(sourcesApi.fetchSources).mockResolvedValue([source({ repo: "acme/tools" })]);
});

describe("the list", () => {
  it("lists every extension the Sources publish on Discover, with its Source and version", async () => {
    renderSurface();
    const row = await screen.findByTestId("marketplace-row-demo");
    expect(within(row).getByText("Demo")).toBeInTheDocument();
    expect(within(row).getByText("0.2.0")).toBeInTheDocument();
    expect(within(row).getByText("acme/tools")).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Install" })).toBeInTheDocument();
    expect(screen.getByTestId("marketplace-row-kept")).toBeInTheDocument();
  });

  it("names the update in the Installed tab and lists only installed extensions there", async () => {
    renderSurface();
    await screen.findByTestId("marketplace-row-demo");
    await userEvent.click(screen.getByRole("radio", { name: "Installed · 1 update" }));
    expect(screen.queryByTestId("marketplace-row-demo")).not.toBeInTheDocument();
    const kept = screen.getByTestId("marketplace-row-kept");
    expect(within(kept).getByText("0.3.0")).toBeInTheDocument();
    expect(screen.getByTestId("marketplace-update-kept")).toHaveTextContent("Update");
    expect(within(kept).queryByRole("button", { name: "Install" })).not.toBeInTheDocument();
  });

  it("shows the newest installable version on a row, not a newer one it cannot install", async () => {
    vi.mocked(market.fetchMarketplace).mockResolvedValue([
      listing({
        id: "gap",
        name: "Gap",
        versions: [version({ version: "0.4.0", compatible: false, incompatibility: NO_BUILD }), version({ version: "0.3.0" })],
      }),
    ]);
    renderSurface();
    const row = await screen.findByTestId("marketplace-row-gap");
    expect(within(row).getByText("0.3.0")).toBeInTheDocument();
    expect(within(row).queryByText("0.4.0")).not.toBeInTheDocument();
  });

  it("shows why a version cannot be installed instead of the Install button", async () => {
    renderSurface();
    const row = await screen.findByTestId("marketplace-row-other");
    expect(within(row).getByTestId("marketplace-why-other")).toHaveTextContent("No build for this platform");
    expect(within(row).queryByRole("button", { name: "Install" })).not.toBeInTheDocument();
  });

  it("opens the search with the magnifier, filters, and Escape clears and closes it", async () => {
    renderSurface();
    await screen.findByTestId("marketplace-row-demo");
    expect(screen.queryByRole("textbox", { name: "Search extensions" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Search" }));
    const field = screen.getByRole("textbox", { name: "Search extensions" });
    expect(field).toHaveFocus();
    await userEvent.type(field, "kept");
    expect(screen.queryByTestId("marketplace-row-demo")).not.toBeInTheDocument();
    expect(screen.getByTestId("marketplace-row-kept")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("textbox", { name: "Search extensions" })).not.toBeInTheDocument();
    expect(screen.getByTestId("marketplace-row-demo")).toBeInTheDocument();
  });

  it("offers the menu's gestures", async () => {
    renderSurface();
    await screen.findByTestId("marketplace-row-demo");
    await userEvent.click(screen.getByRole("button", { name: "Marketplace actions" }));
    for (const name of ["Add a Source…", /^Manage Sources/, "Read Sources again", "Install from a file…"]) {
      expect(screen.getByRole("menuitem", { name })).toBeInTheDocument();
    }
  });
});

describe("the detail", () => {
  it("shows the selected extension with its tabs, its capabilities and its siblings", async () => {
    renderSurface();
    const detail = await screen.findByTestId("marketplace-detail");
    expect(within(detail).getByRole("heading", { name: "Demo" })).toBeInTheDocument();
    expect(within(detail).getByRole("button", { name: "Install 0.2.0" })).toBeInTheDocument();
    expect(await within(detail).findByTestId("marketplace-readme")).toHaveTextContent("Demo readme");
    expect(within(screen.getByTestId("marketplace-siblings")).getByRole("button", { name: "Other" })).toBeInTheDocument();
    const tab = within(detail).getByRole("tab", { name: /Capabilities/ });
    expect(tab).toHaveTextContent("3");
    await userEvent.click(tab);
    const block = screen.getByTestId("marketplace-capabilities");
    expect(within(block).getByTestId("marketplace-rights")).toHaveTextContent("Decides who may do what in every Projet");
    expect(block).toHaveTextContent("Adds a page to Settings");
    expect(within(block).getByText("Runs with PDO's rights, unconfined")).toBeInTheDocument();
    await userEvent.click(within(detail).getByRole("tab", { name: /Versions/ }));
    expect(screen.getByTestId("marketplace-version-0.1.0")).toHaveTextContent("Compatible");
  });

  it("says when the extension has no README", async () => {
    vi.mocked(market.fetchReadme).mockRejectedValue(new Error("`demo` has no README"));
    renderSurface();
    expect(await screen.findByText("This extension has no README.")).toBeInTheDocument();
  });

  it("renders the README's HTML like GitHub, its relative links and media resolved against its address", async () => {
    vi.mocked(market.fetchReadme).mockResolvedValue({
      markdown: [
        '<h1 align="center">Demo</h1>',
        "",
        '<p><picture><source srcset="docs/a.gif" type="image/gif"><img src="docs/a.jpg" alt="A walkthrough" width="100%" /></picture></p>',
        "",
        "See [the CLI](docs/cli.md), [the root](../../README.md) and [PDO](https://example.com/pdo).",
        "",
        '<img src="x.png" onerror="alert(1)"><script>alert(2)</script>',
      ].join("\n"),
      base: "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/README.md",
    });
    renderSurface();
    const readme = await screen.findByTestId("marketplace-readme");
    expect(within(readme).getByRole("heading", { name: "Demo", level: 1 })).toBeInTheDocument();
    const media = within(readme).getByAltText("A walkthrough");
    expect(media).toHaveAttribute("src", "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/docs/a.jpg");
    expect(readme.querySelector("source")).toHaveAttribute(
      "srcset",
      "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/docs/a.gif",
    );
    expect(within(readme).getByRole("link", { name: "the CLI" })).toHaveAttribute(
      "href",
      "https://github.com/acme/tools/blob/v0.2.0/extensions/demo/docs/cli.md",
    );
    expect(within(readme).getByRole("link", { name: "the root" })).toHaveAttribute(
      "href",
      "https://github.com/acme/tools/blob/v0.2.0/README.md",
    );
    expect(within(readme).getByRole("link", { name: "PDO" })).toHaveAttribute("href", "https://example.com/pdo");
    expect(readme.querySelector("script")).toBeNull();
    expect(readme.querySelector("[onerror]")).toBeNull();
  });

  it("shows a Source given by an address without its https://, with the globe, and « Also from » takes its host", async () => {
    const address = "https://mirror.example.org/pdo/index.json";
    vi.mocked(market.fetchMarketplace).mockResolvedValue([
      listing({ id: "demo", source: address, siblings: [{ id: "other", name: "Other" }] }),
      listing({ id: "other", name: "Other", source: address }),
    ]);
    renderSurface();
    const row = await screen.findByTestId("marketplace-row-demo");
    expect(within(row).getByText("mirror.example.org/pdo/index.json")).toBeInTheDocument();
    expect(within(row).getByTestId("source-globe")).toBeInTheDocument();
    expect(within(screen.getByTestId("marketplace-siblings")).getByText("Also from mirror.example.org:")).toBeInTheDocument();
    expect(within(screen.getByTestId("marketplace-detail")).getByTestId("source-globe")).toBeInTheDocument();
  });

  it("selects a sibling extension", async () => {
    renderSurface();
    await userEvent.click(await within(await screen.findByTestId("marketplace-siblings")).findByRole("button", { name: "Other" }));
    expect(within(screen.getByTestId("marketplace-detail")).getByRole("heading", { name: "Other" })).toBeInTheDocument();
  });
});

describe("the install", () => {
  it("shows what it will do and the warning before the confirmation, and sends it with the chosen version", async () => {
    vi.mocked(market.installFromSource).mockResolvedValue({
      id: "demo", name: "Demo", version: "0.2.0", kind: "installed", state: "running", source: "acme/tools",
    });
    renderSurface();
    await userEvent.click(await within(await screen.findByTestId("marketplace-row-demo")).findByRole("button", { name: "Install" }));
    const modal = await screen.findByTestId("marketplace-install-modal");
    expect(within(modal).queryByText(/Capabilities of/)).toBeNull();
    const block = within(modal).getByTestId("marketplace-capabilities");
    expect(within(block).getByTestId("marketplace-rights")).toHaveTextContent("authorize");
    expect(block).toHaveTextContent("Is told of everything that happens: Runs, Nodes, edits");
    expect(within(block).getByText("Runs with PDO's rights, unconfined")).toBeInTheDocument();
    expect(market.installFromSource).not.toHaveBeenCalled();
    await userEvent.click(within(modal).getByRole("button", { name: "Install 0.2.0" }));
    await waitFor(() => expect(market.installFromSource).toHaveBeenCalledWith("acme/tools", "demo", "0.2.0"));
    await waitFor(() => expect(screen.queryByTestId("marketplace-install-modal")).not.toBeInTheDocument());
  });

  it("keeps the dialog open and says why when the install is refused", async () => {
    vi.mocked(market.installFromSource).mockRejectedValue(new Error("The download does not match the manifest."));
    renderSurface();
    await userEvent.click(await within(await screen.findByTestId("marketplace-row-demo")).findByRole("button", { name: "Install" }));
    const modal = await screen.findByTestId("marketplace-install-modal");
    await userEvent.click(within(modal).getByRole("button", { name: "Install 0.2.0" }));
    expect(await within(modal).findByText("The download does not match the manifest.")).toBeInTheDocument();
  });
});

/** An installed extension at 1.2.0 whose Source publishes 1.3.0, 1.2.0, 1.1.4 and an incompatible 0.9.0. */
function lifecycle(over: Partial<React.ComponentProps<typeof MarketplaceSurface>> & { rights?: boolean } = {}) {
  const installed = {
    version: "1.2.0",
    state: "running" as const,
    update_available: "1.3.0",
    powers: version({ version: "1.2.0" }).powers,
    ...(over.rights ? { answers_rights: true } : {}),
  };
  vi.mocked(market.fetchMarketplace).mockResolvedValue([
    listing({
      id: "demo",
      installed,
      versions: [
        version({ version: "1.3.0" }),
        version({ version: "1.2.0" }),
        version({ version: "1.1.4", on_disk: true }),
        version({
          version: "0.9.0",
          compatible: false,
          incompatibility: { kind: "contract", short: "Built for an older PDO", reason: "built for extension API 0.1" },
        }),
      ],
    }),
  ]);
}

const RUNNING = {
  id: "demo", name: "Demo", version: "1.3.0", kind: "installed" as const, state: "running" as const, source: "acme/tools",
};

describe("updating, choosing a version, removing", () => {
  beforeEach(() => lifecycle());

  it("updates in one click, without a confirmation, and reads the listings again", async () => {
    vi.mocked(market.switchVersion).mockResolvedValue(RUNNING);
    renderSurface();
    const detail = await screen.findByTestId("marketplace-detail");
    await userEvent.click(within(detail).getByRole("button", { name: "Update to 1.3.0" }));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalledWith("acme/tools", "demo", "1.3.0", true));
    expect(screen.queryByTestId("marketplace-version-confirm")).not.toBeInTheDocument();
    // The listings are read again once the swap is done.
    await waitFor(() => expect(market.fetchMarketplace).toHaveBeenCalledTimes(2));
  });

  it("updates from the row's Update button", async () => {
    vi.mocked(market.switchVersion).mockResolvedValue(RUNNING);
    renderSurface();
    await userEvent.click(await screen.findByTestId("marketplace-update-demo"));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalledWith("acme/tools", "demo", "1.3.0", true));
  });

  it("lists every version with what each can do, the incompatible one refused with its reason", async () => {
    renderSurface();
    const detail = await screen.findByTestId("marketplace-detail");
    await userEvent.click(within(detail).getByRole("tab", { name: /Versions/ }));
    expect(within(screen.getByTestId("marketplace-version-1.3.0")).getByRole("button", { name: "Update to this" })).toBeInTheDocument();
    expect(within(screen.getByTestId("marketplace-version-1.2.0")).getByText("Current")).toBeInTheDocument();
    const older = screen.getByTestId("marketplace-version-1.1.4");
    expect(within(older).getByText("On disk")).toBeInTheDocument();
    expect(within(older).getByRole("button", { name: "Roll back to this" })).toBeInTheDocument();
    const refused = screen.getByTestId("marketplace-version-0.9.0");
    expect(within(refused).getByText("Built for an older PDO")).toBeInTheDocument();
    expect(within(refused).getByRole("button", { name: "Roll back to this" })).toHaveAttribute("aria-disabled", "true");
  });

  it("asks before a roll back, naming what may not read, then rolls back", async () => {
    vi.mocked(market.switchVersion).mockResolvedValue({ ...RUNNING, version: "1.1.4" });
    renderSurface();
    await userEvent.click(within(await screen.findByTestId("marketplace-detail")).getByRole("tab", { name: /Versions/ }));
    await userEvent.click(within(screen.getByTestId("marketplace-version-1.1.4")).getByRole("button", { name: "Roll back to this" }));
    const dialog = await screen.findByTestId("marketplace-version-confirm");
    expect(within(dialog).getByText("Roll back Demo?")).toBeInTheDocument();
    expect(within(dialog).getByText("Content written by 1.2.0 may not read in 1.1.4.")).toBeInTheDocument();
    expect(within(dialog).getByText("1.2.0 → 1.1.4")).toBeInTheDocument();
    expect(market.switchVersion).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Roll back" }));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalledWith("acme/tools", "demo", "1.1.4", true));
  });

  it("asks before updating an extension that answers authorization or identity", async () => {
    lifecycle({ rights: true });
    vi.mocked(market.switchVersion).mockResolvedValue(RUNNING);
    renderSurface();
    await userEvent.click(within(await screen.findByTestId("marketplace-detail")).getByRole("button", { name: "Update to 1.3.0" }));
    const dialog = await screen.findByTestId("marketplace-version-confirm");
    expect(within(dialog).getByText("Requests are refused during the swap.")).toBeInTheDocument();
    expect(within(dialog).getByText(/decides rights and identity/)).toBeInTheDocument();
    expect(market.switchVersion).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Update" }));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalled());
  });

  it("asks before an update that does more than the running version, naming what it adds", async () => {
    lifecycle();
    const [current] = await vi.mocked(market.fetchMarketplace)();
    current.versions[0] = version({
      version: "1.3.0",
      powers: powers([
        { group: "rights", label: "Decides who may do what in every Projet", origin: "authorize" },
        ...version({ version: "1.3.0" }).powers.lines,
      ]),
    });
    vi.mocked(market.fetchMarketplace).mockResolvedValue([current]);
    vi.mocked(market.switchVersion).mockResolvedValue(RUNNING);
    renderSurface();
    await userEvent.click(within(await screen.findByTestId("marketplace-detail")).getByRole("button", { name: "Update to 1.3.0" }));
    const dialog = await screen.findByTestId("marketplace-version-confirm");
    expect(within(dialog).getByText("1.3.0 does more than 1.2.0:")).toBeInTheDocument();
    expect(within(dialog).getByText("Decides who may do what in every Projet (authorize)")).toBeInTheDocument();
    expect(market.switchVersion).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Update" }));
    await waitFor(() => expect(market.switchVersion).toHaveBeenCalledWith("acme/tools", "demo", "1.3.0", true));
  });

  it("keeps the reason of a refused update under the row and in the detail until dismissed", async () => {
    vi.mocked(market.switchVersion).mockRejectedValue(new Error("1.3.0 was refused: handshake failed. The previous version, 1.2.0, was kept."));
    renderSurface();
    await userEvent.click(await screen.findByTestId("marketplace-update-demo"));
    expect(await screen.findByTestId("marketplace-refused-demo")).toHaveTextContent("1.2.0, was kept");
    expect(screen.getByTestId("marketplace-detail-refused")).toHaveTextContent("handshake failed");
    await userEvent.click(within(screen.getByTestId("marketplace-detail")).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByTestId("marketplace-refused-demo")).not.toBeInTheDocument();
    expect(screen.queryByTestId("marketplace-detail-refused")).not.toBeInTheDocument();
  });

  it("shows the change in flight, in words, instead of the Update button", async () => {
    vi.mocked(market.fetchMarketplace).mockResolvedValue([
      listing({
        id: "demo",
        installed: { version: "1.2.0", state: "running", update_available: "1.3.0", updating: { version: "1.3.0", phase: "starting" } },
        versions: [version({ version: "1.3.0" }), version({ version: "1.2.0" })],
      }),
    ]);
    renderSurface();
    expect(await screen.findByTestId("marketplace-changing-demo")).toHaveTextContent("1.3.0 · Starting…");
    expect(screen.queryByTestId("marketplace-update-demo")).not.toBeInTheDocument();
  });

  it("greys the update with the reason when the caller may not update", async () => {
    answer("You can't update extensions.");
    renderSurface();
    const button = await screen.findByTestId("marketplace-update-demo");
    await waitFor(() => expect(button).toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(button);
    expect(market.switchVersion).not.toHaveBeenCalled();
  });

  it("removes from the menu of the primary button, after a confirmation that says the data is kept", async () => {
    const settings = await import("../../settings/api/installedExtensions");
    vi.mocked(settings.removeExtension).mockResolvedValue(undefined);
    renderSurface();
    await userEvent.click(await screen.findByRole("button", { name: "Demo actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    const dialog = await screen.findByTestId("remove-extension-confirm");
    expect(within(dialog).getByText("Remove Demo?")).toBeInTheDocument();
    expect(within(dialog).getByText("Its data is kept.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(settings.removeExtension).toHaveBeenCalledWith("demo", true));
  });

  it("chooses a version from the menu of the primary button", async () => {
    renderSurface();
    await userEvent.click(await screen.findByRole("button", { name: "Demo actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Choose a version…" }));
    expect(await screen.findByTestId("marketplace-versions")).toBeInTheDocument();
  });
});

describe("the data a removed extension left", () => {
  beforeEach(() => {
    vi.mocked(market.fetchMarketplace).mockResolvedValue([
      listing({ id: "demo", kept_data: { path: "/home/me/.pdo/extensions/demo", bytes: 2048 } }),
    ]);
  });

  it("says it is still here and purges it after a confirmation that names the folder", async () => {
    const settings = await import("../../settings/api/installedExtensions");
    vi.mocked(settings.purgeExtensionData).mockResolvedValue({ path: "/home/me/.pdo/extensions/demo", bytes: 2048 });
    renderSurface();
    const detail = await screen.findByTestId("marketplace-detail");
    expect(within(detail).getByText("Its data is still here")).toBeInTheDocument();
    await userEvent.click(within(detail).getByRole("button", { name: "Purge its data…" }));
    const dialog = await screen.findByTestId("marketplace-purge-confirm");
    expect(within(dialog).getByText("Delete Demo's data?")).toBeInTheDocument();
    expect(within(dialog).getByText("2 KB · /home/me/.pdo/extensions/demo")).toBeInTheDocument();
    expect(settings.purgeExtensionData).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(settings.purgeExtensionData).toHaveBeenCalledWith("demo"));
  });

  it("offers nothing to purge for an extension that is installed", async () => {
    vi.mocked(market.fetchMarketplace).mockResolvedValue([listing({ id: "demo", installed: { version: "0.2.0", state: "running" } })]);
    renderSurface();
    await screen.findByTestId("marketplace-detail");
    expect(screen.queryByRole("button", { name: "Purge its data…" })).not.toBeInTheDocument();
  });
});

describe("the rights", () => {
  it("greys the install with the reason and opens nothing", async () => {
    answer("You can't install extensions. Ask an administrator.");
    renderSurface();
    const button = await within(await screen.findByTestId("marketplace-row-demo")).findByRole("button", { name: "Install" });
    await waitFor(() => expect(button).toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(button);
    expect(screen.queryByTestId("marketplace-install-modal")).not.toBeInTheDocument();
    expect(screen.getByTestId("marketplace-row-demo")).toBeInTheDocument();
  });
});

describe("an unreadable Source", () => {
  it("is not said in the Marketplace, which keeps the other Sources' extensions", async () => {
    vi.mocked(sourcesApi.fetchSources).mockResolvedValue([
      source({ repo: "acme/tools" }),
      source({ repo: "acme/private", access: "private", error: "GitHub refused the token (401)" }),
    ]);
    renderSurface();
    expect(await screen.findByTestId("marketplace-row-demo")).toBeInTheDocument();
    await waitFor(() => expect(sourcesApi.fetchSources).toHaveBeenCalled());
    expect(screen.queryByText(/refused the token/)).not.toBeInTheDocument();
    expect(screen.queryByText(/acme\/private/)).not.toBeInTheDocument();
  });
});

describe("the surface", () => {
  it("is not rendered while closed", () => {
    render(<MarketplaceSurface open={false} onClose={vi.fn()} onOpenSettings={vi.fn()} />);
    expect(screen.queryByTestId("marketplace-surface")).not.toBeInTheDocument();
  });
});
