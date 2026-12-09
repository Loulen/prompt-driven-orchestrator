/**
 * Settings › Extensions › Sources: the table, the unreadable Source's banner
 * (said here and only here), adding a public or a private Source, replacing a
 * token, removing a Source, and the rights of the caller.
 */
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Decision } from "../../../shared/authorization/api";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { source } from "../../../marketplace/testing";
import { PageContext } from "../settingsSurface/search";

vi.mock("../../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(),
}));
vi.mock("../../../marketplace/api/sources", () => ({
  fetchSources: vi.fn(),
  addSource: vi.fn(),
  removeSource: vi.fn(),
  replaceSourceToken: vi.fn(),
  refreshSource: vi.fn(),
  refreshSources: vi.fn(),
}));
vi.mock("../../../marketplace/api/marketplace", () => ({ fetchMarketplace: vi.fn(async () => []) }));
vi.mock("../../api/installedExtensions", () => ({
  fetchInstalledExtensions: vi.fn(),
  installExtensionFromFile: vi.fn(),
  restartExtension: vi.fn(),
  removeExtension: vi.fn(),
}));

const { askAuthorization } = await import("../../../shared/authorization/api");
const api = await import("../../../marketplace/api/sources");
const installed = await import("../../api/installedExtensions");
const { useSourcesStore } = await import("../../../marketplace/store/sourcesStore");
const { default: SourcesSection } = await import("./SourcesSection");

const WHY = "You can't change the Sources. Ask an administrator.";

function answer(refused: boolean) {
  vi.mocked(askAuthorization).mockImplementation(async (questions) =>
    questions.map((): Decision => (refused ? { decision: "deny", reason: "the rules", sentence: WHY } : { decision: "allow" })),
  );
}

const view = (id: string, from: string): ExtensionView => ({
  id, name: id, version: "0.1.0", kind: "installed", state: "running", source: from,
});

function renderSection() {
  render(
    <PageContext.Provider value={{ dirty: new Set<string>(), category: "Extensions" }}>
      <SourcesSection active />
    </PageContext.Provider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useSourcesStore.setState({ sources: null, error: null });
  answer(false);
  vi.mocked(installed.fetchInstalledExtensions).mockResolvedValue([
    view("one", "acme/tools"),
    view("two", "acme/tools"),
    view("loose", "From a file"),
  ]);
  vi.mocked(api.fetchSources).mockResolvedValue([
    source({ repo: "acme/tools", extension_count: 3 }),
    source({ repo: "acme/private", access: "private", extension_count: 0, error: "GitHub refused the token (401): replace it" }),
    source({ repo: "https://mirror.example.org/pdo/index.json", extension_count: 2 }),
    source({ repo: "acme/defaults", default: true }),
  ]);
});

describe("the table", () => {
  it("lists each Source with its access and its extensions", async () => {
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/tools");
    expect(within(row).getByText("Public")).toBeInTheDocument();
    expect(within(row).getByText("3")).toBeInTheDocument();
    expect(within(screen.getByTestId("extension-source-acme/private")).getByText("Private")).toBeInTheDocument();
  });

  it("says why an unreadable Source cannot be read, under its row, and keeps the others", async () => {
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/private");
    expect(within(row).getByText(/refused the token \(401\)/)).toBeInTheDocument();
    expect(within(row).getByRole("button", { name: "Replace the token" })).toBeInTheDocument();
    expect(within(screen.getByTestId("extension-source-acme/tools")).queryByText(/refused/)).not.toBeInTheDocument();
  });

  it("shows a Source given by an address without its https://, with the globe, and the column is named Source", async () => {
    renderSection();
    const row = await screen.findByTestId("extension-source-https://mirror.example.org/pdo/index.json");
    expect(within(row).getByText("mirror.example.org/pdo/index.json")).toBeInTheDocument();
    expect(within(row).getByTestId("source-globe")).toBeInTheDocument();
    expect(within(row).getByText("mirror.example.org/pdo/index.json")).toHaveTextContent(/^mirror/);
    expect(screen.getByText("Source", { selector: ".set-src--head span" })).toBeInTheDocument();
  });
});

describe("a Source par défaut", () => {
  it("is marked Default after its name, with what removing it means; the others are not", async () => {
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/defaults");
    const mark = within(row).getByText("Default");
    expect(mark.closest(".d-chip")).toHaveAttribute("title", "Listed by PDO from the first start. Removing it is for good.");
    expect(within(screen.getByTestId("extension-source-acme/tools")).queryByText("Default")).not.toBeInTheDocument();
  });

  it("says, before it is removed, that it will not come back by itself", async () => {
    vi.mocked(api.removeSource).mockResolvedValue(undefined);
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/defaults");
    await userEvent.click(within(row).getByRole("button", { name: "acme/defaults actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(await screen.findByText("Remove this default Source?")).toBeInTheDocument();
    expect(
      screen.getByText(
        "PDO lists it by default. Removed, it does not come back after a restart or an update; add it again by hand to get it back.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("No installed extension came from it.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(api.removeSource).toHaveBeenCalledWith("acme/defaults"));
  });

  it("an ordinary Source keeps the ordinary confirmation", async () => {
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/tools");
    await userEvent.click(within(row).getByRole("button", { name: "acme/tools actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(await screen.findByText("Remove this Source?")).toBeInTheDocument();
    expect(screen.queryByText(/PDO lists it by default/)).not.toBeInTheDocument();
  });
});

describe("adding a Source", () => {
  async function open() {
    renderSection();
    await screen.findByTestId("extension-source-acme/tools");
    await userEvent.click(screen.getByRole("button", { name: "Add a Source…" }));
    return screen.findByTestId("add-source-modal");
  }

  it("adds a public Source by its repository, without a token", async () => {
    vi.mocked(api.addSource).mockResolvedValue(source({ repo: "acme/new" }));
    const modal = await open();
    expect(within(modal).queryByPlaceholderText("Paste the token")).not.toBeInTheDocument();
    await userEvent.type(within(modal).getByPlaceholderText(/owner\/name/), "acme/new");
    await userEvent.click(within(modal).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(api.addSource).toHaveBeenCalledWith("acme/new", undefined));
  });

  it("asks for a token, masked, for a private Source", async () => {
    vi.mocked(api.addSource).mockResolvedValue(source({ repo: "acme/new", access: "private" }));
    const modal = await open();
    await userEvent.click(within(modal).getByRole("radio", { name: "Private, with a token" }));
    const token = within(modal).getByPlaceholderText("Paste the token");
    expect(token).toHaveAttribute("type", "password");
    await userEvent.type(within(modal).getByPlaceholderText(/owner\/name/), "acme/new");
    expect(within(modal).getByRole("button", { name: "Add" })).toBeDisabled();
    await userEvent.type(token, "s3cret");
    await userEvent.click(within(modal).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(api.addSource).toHaveBeenCalledWith("acme/new", "s3cret"));
  });

  it("keeps the dialog and says why when the daemon refuses", async () => {
    vi.mocked(api.addSource).mockRejectedValue(new Error("The Source answered 500"));
    const modal = await open();
    await userEvent.type(within(modal).getByPlaceholderText(/owner\/name/), "acme/new");
    await userEvent.click(within(modal).getByRole("button", { name: "Add" }));
    expect(await within(modal).findByText(/The Source answered 500/)).toBeInTheDocument();
  });

  it("adds a Source by the https address of its index, and says which form it recognised", async () => {
    vi.mocked(api.addSource).mockResolvedValue(source({ repo: "https://mirror.example.org/pdo/index.json" }));
    const modal = await open();
    const field = within(modal).getByPlaceholderText(/owner\/name/);
    await userEvent.type(field, "https://github.com/acme/new");
    expect(within(modal).getByTestId("add-source-form")).toHaveTextContent("GitHub repository acme/new");
    await userEvent.clear(field);
    await userEvent.type(field, "https://mirror.example.org/pdo/index.json");
    expect(within(modal).getByTestId("add-source-form")).toHaveTextContent("Index address");
    await userEvent.click(within(modal).getByRole("radio", { name: "Private, with a token" }));
    expect(within(modal).getByText("Token")).toBeInTheDocument();
    await userEvent.click(within(modal).getByRole("radio", { name: "Public" }));
    await userEvent.click(within(modal).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(api.addSource).toHaveBeenCalledWith("https://mirror.example.org/pdo/index.json", undefined));
  });

  it("refuses http and an unknown form as the field's error, and Add stays disabled", async () => {
    const modal = await open();
    const field = within(modal).getByPlaceholderText(/owner\/name/);
    await userEvent.type(field, "http://mirror.example.org/index.json");
    await userEvent.tab();
    expect(await within(modal).findByText("Only https addresses: the index is read over https.")).toBeInTheDocument();
    expect(within(modal).getByRole("button", { name: "Add" })).toBeDisabled();
    expect(within(modal).queryByTestId("add-source-form")).not.toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, "nope");
    await userEvent.tab();
    expect(await within(modal).findByText(/Give owner\/name for a GitHub repository/)).toBeInTheDocument();
    expect(within(modal).getByRole("button", { name: "Add" })).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
  });
});

describe("the other gestures", () => {
  it("replaces the token of a Source", async () => {
    vi.mocked(api.replaceSourceToken).mockResolvedValue(source({ repo: "acme/private", access: "private" }));
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/private");
    await userEvent.click(within(row).getByRole("button", { name: "Replace the token" }));
    const modal = await screen.findByTestId("replace-token-modal");
    await userEvent.type(within(modal).getByPlaceholderText("Paste the new token"), "fresh");
    await userEvent.click(within(modal).getByRole("button", { name: "Replace" }));
    await waitFor(() => expect(api.replaceSourceToken).toHaveBeenCalledWith("acme/private", "fresh"));
  });

  it("names how many installed extensions keep running when a Source is removed", async () => {
    vi.mocked(api.removeSource).mockResolvedValue(undefined);
    renderSection();
    const row = await screen.findByTestId("extension-source-acme/tools");
    await userEvent.click(within(row).getByRole("button", { name: "acme/tools actions" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    expect(await screen.findByText("2 installed extensions will keep running, without updates.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(api.removeSource).toHaveBeenCalledWith("acme/tools"));
  });
});

describe("the rights", () => {
  it("greys every gesture with the reason and keeps the table visible", async () => {
    answer(true);
    renderSection();
    expect(await screen.findByTestId("extension-source-acme/tools")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Add a Source…" })).toHaveAttribute("aria-disabled", "true"));
    await userEvent.click(screen.getByRole("button", { name: "Add a Source…" }));
    expect(screen.queryByTestId("add-source-modal")).not.toBeInTheDocument();
  });
});
