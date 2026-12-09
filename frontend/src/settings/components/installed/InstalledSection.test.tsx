/**
 * Settings › Extensions › Installed: the table of the instance's extensions, the
 * gestures on installed ones, and the rights of the caller (greyed with the reason).
 */
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Decision } from "../../../shared/authorization/api";
import type { ExtensionView } from "../../../shared/generated/ExtensionView";
import { PageContext } from "../settingsSurface/search";

vi.mock("../../../shared/authorization/api", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  askAuthorization: vi.fn(),
}));
vi.mock("../../api/installedExtensions", () => ({
  fetchInstalledExtensions: vi.fn(),
  fetchExtensionContract: vi.fn(),
  installExtensionFromFile: vi.fn(),
  restartExtension: vi.fn(),
  removeExtension: vi.fn(),
}));

const { askAuthorization } = await import("../../../shared/authorization/api");
const api = await import("../../api/installedExtensions");
const { default: InstalledSection } = await import("./InstalledSection");
const { powers } = await import("../../../marketplace/testing");

const WHY = "You can't change the extensions. Ask an administrator.";
const VIEWS: ExtensionView[] = [
  { id: "core", name: "Core", version: "2.0.0", kind: "compiled", state: "running", source: "PDO" },
  { id: "notes", name: "Notes", version: "0.3.0", kind: "installed", state: "running", source: "From a file", pid: 42 },
  { id: "broken", name: "Broken", version: "0.1.0", kind: "installed", state: "failed", source: "From a file", detail: "It exited with 1." },
  {
    id: "flaky",
    name: "Flaky",
    version: "0.2.0",
    kind: "installed",
    state: "restarting",
    source: "From a file",
    detail: "the process exited (exit status: 7)",
    restart: { attempt: 2, max: 5, next_try_in_ms: 2000 },
  },
  {
    id: "dead",
    name: "Dead",
    version: "0.2.0",
    kind: "installed",
    state: "failed",
    source: "From a file",
    detail: "the process exited (exit status: 7)",
    restart: { attempt: 5, max: 5 },
  },
  { id: "booting", name: "Booting", version: "0.1.0", kind: "installed", state: "starting", source: "From a file" },
];

function answer(refused: boolean) {
  vi.mocked(askAuthorization).mockImplementation(async (questions) =>
    questions.map((): Decision => (refused ? { decision: "deny", reason: "the test rules", sentence: WHY } : { decision: "allow" })),
  );
}

function mount(extra: Partial<Parameters<typeof InstalledSection>[0]> = {}) {
  const page = { dirty: new Set<string>(), category: "Extensions" };
  return render(
    <PageContext.Provider value={page}>
      <InstalledSection active pages={[]} onOpenPage={() => {}} {...extra} />
    </PageContext.Provider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(api.fetchInstalledExtensions).mockResolvedValue(VIEWS);
  vi.mocked(api.fetchExtensionContract).mockResolvedValue({ contract: "3.0", oldest_major: 2 });
  answer(false);
});

describe("Settings › Extensions › Installed", () => {
  it("lists the compiled and the installed extensions with their kind, version, source and state", async () => {
    mount();
    const notes = await screen.findByTestId("installed-extension-notes");
    expect(within(notes).getByText("Installed")).toBeInTheDocument();
    expect(within(notes).getByText("0.3.0")).toBeInTheDocument();
    expect(within(notes).getByText("From a file")).toBeInTheDocument();
    expect(notes.querySelector("[data-state]")).toHaveAttribute("data-state", "running");
    const core = screen.getByTestId("installed-extension-core");
    expect(within(core).getByText("Compiled")).toBeInTheDocument();
    expect(within(core).queryByRole("button", { name: /actions/ })).toBeNull();
    expect(within(screen.getByTestId("installed-extension-broken")).getByText("It exited with 1.")).toBeInTheDocument();
  });

  it("shows the instance's contract version in the header of the section", async () => {
    mount();
    expect(await screen.findByTestId("extension-contract")).toHaveTextContent("Extension API 3.0");
  });

  it("shows a crashing extension restarting, then stopped after too many crashes", async () => {
    mount();
    const flaky = await screen.findByTestId("installed-extension-flaky");
    expect(within(flaky).getByLabelText("Restarting (2 of 5)")).toBeInTheDocument();
    expect(flaky.querySelector("[data-state]")).toHaveAttribute("data-state", "restarting");
    const dead = screen.getByTestId("installed-extension-dead");
    expect(within(dead).getByLabelText("Stopped after 5 crashes")).toBeInTheDocument();
    expect(within(screen.getByTestId("installed-extension-booting")).getByLabelText("Starting…")).toBeInTheDocument();
  });

  it("restarts an extension that stopped after its crashes, from its menu", async () => {
    vi.mocked(api.restartExtension).mockResolvedValue(VIEWS[1]);
    const user = userEvent.setup();
    mount();
    await user.click(await screen.findByRole("button", { name: "Dead actions" }));
    await user.click(await screen.findByRole("menuitem", { name: /Restart/ }));
    await waitFor(() => expect(api.restartExtension).toHaveBeenCalledWith("dead"));
  });

  it("removes an installed extension after a confirmation that says its data is kept", async () => {
    vi.mocked(api.removeExtension).mockResolvedValue(undefined);
    const user = userEvent.setup();
    mount();
    await user.click(await screen.findByRole("button", { name: "Notes actions" }));
    await user.click(await screen.findByRole("menuitem", { name: /Remove/ }));
    expect(await screen.findByText("Remove Notes?")).toBeInTheDocument();
    expect(screen.getByText("Its data is kept.")).toBeInTheDocument();
    expect(api.removeExtension).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(api.removeExtension).toHaveBeenCalledWith("notes", true));
  });

  it("restarts an installed extension", async () => {
    vi.mocked(api.restartExtension).mockResolvedValue(VIEWS[1]);
    const user = userEvent.setup();
    mount();
    await user.click(await screen.findByRole("button", { name: "Notes actions" }));
    await user.click(await screen.findByRole("menuitem", { name: /Restart/ }));
    await waitFor(() => expect(api.restartExtension).toHaveBeenCalledWith("notes"));
  });

  it("installs from a file: sends the path, and says the daemon's reason when it refuses", async () => {
    vi.mocked(api.installExtensionFromFile).mockRejectedValueOnce(new Error("No executable named `extension`."));
    const user = userEvent.setup();
    mount();
    await user.click(await screen.findByRole("button", { name: "Install from a file…" }));
    await user.type(screen.getByRole("textbox"), "/tmp/notes");
    await user.click(screen.getByRole("button", { name: "Install" }));
    expect(await screen.findByText("No executable named `extension`.")).toBeInTheDocument();
    expect(api.installExtensionFromFile).toHaveBeenCalledWith("/tmp/notes");

    vi.mocked(api.installExtensionFromFile).mockResolvedValueOnce(VIEWS[1]);
    await user.click(screen.getByRole("button", { name: "Install" }));
    await waitFor(() => expect(screen.queryByTestId("install-extension-modal")).toBeNull());
  });

  it("greys the gestures the caller may not make, saying why, and sends nothing", async () => {
    answer(true);
    const user = userEvent.setup();
    mount();
    const install = await screen.findByRole("button", { name: "Install from a file…" });
    await waitFor(() => expect(install).toHaveAttribute("aria-disabled", "true"));
    await user.click(install);
    expect(screen.queryByTestId("install-extension-modal")).toBeNull();
    expect(vi.mocked(askAuthorization).mock.lastCall?.[0]).toEqual([
      { resource: "installed_extension", verb: "create" },
      { resource: "installed_extension", verb: "update" },
      { resource: "installed_extension", verb: { action: "restart" } },
      { resource: "installed_extension", verb: "delete" },
    ]);
  });

  it("leads to the settings page of an extension that has one", async () => {
    const onOpenPage = vi.fn();
    const user = userEvent.setup();
    mount({ pages: [{ extensionId: "notes", key: "notes:main" }], onOpenPage });
    await user.click(await screen.findByRole("button", { name: "Notes settings" }));
    expect(onOpenPage).toHaveBeenCalledWith("notes:main");
    expect(screen.queryByRole("button", { name: "Core settings" })).toBeNull();
  });

  it("shows what a compiled and an installed extension will do in PDO, in the same block", async () => {
    const rights = powers([
      { group: "rights", label: "Decides who may do what in every Projet", origin: "authorize" },
      { group: "adds", label: "Answers its own web addresses, under /ext/", origin: "routes" },
    ]);
    vi.mocked(api.fetchInstalledExtensions).mockResolvedValue([
      { ...VIEWS[0], powers: rights },
      { ...VIEWS[1], powers: rights },
    ]);
    const user = userEvent.setup();
    mount();
    for (const name of ["Core", "Notes"]) {
      await user.click(await screen.findByRole("button", { name: `${name} actions` }));
      await user.click(await screen.findByRole("menuitem", { name: "Capabilities…" }));
      const modal = await screen.findByTestId("extension-capabilities-modal");
      expect(within(modal).getByRole("heading", { name: `Capabilities of ${name}` })).toBeInTheDocument();
      expect(within(within(modal).getByTestId("marketplace-rights")).getByText("authorize")).toBeInTheDocument();
      expect(within(modal).getByText("Runs with PDO's rights, unconfined")).toBeInTheDocument();
      await user.click(within(modal).getAllByRole("button", { name: "Close" }).at(-1)!);
      await waitFor(() => expect(screen.queryByTestId("extension-capabilities-modal")).toBeNull());
    }
    // A compiled extension has no other gesture.
    await user.click(screen.getByRole("button", { name: "Core actions" }));
    expect(screen.queryByRole("menuitem", { name: "Restart" })).toBeNull();
  });
});
