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
    source({ repo: "acme/odd", problems: ["v0.2.0: `x.manifest.json` is not a manifest PDO reads"] }),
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

  it("lists the releases it could not understand without hiding the Source", async () => {
    renderSection();
    const problems = await screen.findByTestId("extension-source-problems-acme/odd");
    expect(problems).toHaveTextContent("is not a manifest PDO reads");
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
    vi.mocked(api.addSource).mockRejectedValue(new Error("`nope` is not a GitHub repository"));
    const modal = await open();
    await userEvent.type(within(modal).getByPlaceholderText(/owner\/name/), "nope");
    await userEvent.click(within(modal).getByRole("button", { name: "Add" }));
    expect(await within(modal).findByText(/is not a GitHub repository/)).toBeInTheDocument();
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
