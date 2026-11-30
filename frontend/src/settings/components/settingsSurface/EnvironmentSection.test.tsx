import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import EnvironmentSection, { INSTANCE_ENV_NOTE } from "./EnvironmentSection";
import { SETTINGS_CATEGORIES } from "../../model/settingsCategories";

const SECTION = SETTINGS_CATEGORIES.flatMap((c) => c.sections).find((s) => s.id === "environment-variables")!;

// Settings › General › Environment variables (CORE-382): the instance layer, its own
// resource, written at once.
const { fetchMock, saveMock } = vi.hoisted(() => ({ fetchMock: vi.fn(), saveMock: vi.fn() }));
vi.mock("../../../workspace/api/envVars", () => ({
  fetchInstanceEnv: () => fetchMock(),
  saveInstanceEnv: (vars: unknown) => saveMock(vars),
}));

beforeEach(() => {
  fetchMock.mockReset().mockResolvedValue([
    { name: "RUSTC_WRAPPER", value: "sccache", secret: false },
    { name: "GITHUB_TOKEN", value: null, secret: true },
  ]);
  saveMock.mockReset().mockImplementation((vars: unknown) => Promise.resolve(vars));
});

async function renderSection() {
  render(<EnvironmentSection section={SECTION} />);
  await waitFor(() => expect(screen.getByTestId("settings-env-name-0")).toHaveValue("RUSTC_WRAPPER"));
}

describe("Settings › General › Environment variables", () => {
  it("lists the instance layer, From instance, a stored secret blank and masked, under the Instance chip", async () => {
    await renderSection();
    const body = screen.getByTestId("settings-section-body-environment-variables");
    expect(within(body).getByText("Instance")).toBeInTheDocument();
    expect(within(body).getAllByText("instance")).toHaveLength(2);
    const secret = screen.getByTestId("settings-env-value-1");
    expect(secret).toHaveValue("");
    expect(secret).toHaveAttribute("type", "password");
    expect(secret).toHaveAttribute("placeholder", "••••••••");
    expect(screen.getByTestId("settings-env-note")).toHaveTextContent(INSTANCE_ENV_NOTE);
  });

  it("writes the whole layer after an edit, the stored secret re-sent with a null value", async () => {
    await renderSection();
    fireEvent.change(screen.getByTestId("settings-env-value-0"), { target: { value: "ccache" } });
    await waitFor(() => expect(saveMock).toHaveBeenCalledTimes(1), { timeout: 2000 });
    expect(saveMock).toHaveBeenCalledWith([
      { name: "RUSTC_WRAPPER", value: "ccache", secret: false },
      { name: "GITHUB_TOKEN", value: null, secret: true },
    ]);
    await screen.findByTestId("settings-env-saved");
  });

  it("refuses a reserved name in red, with the daemon's reason, and writes nothing", async () => {
    await renderSection();
    fireEvent.click(screen.getByTestId("settings-env-add"));
    const name = screen.getByTestId("settings-env-name-2");
    fireEvent.change(name, { target: { value: "PDO_NODE_ID" } });
    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByTestId("settings-env-error-2")).toHaveTextContent(
      "`PDO_NODE_ID` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared",
    );
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(saveMock).not.toHaveBeenCalled();
  });

  it("types a token at the caret of the value last focused", async () => {
    await renderSection();
    fireEvent.click(screen.getByTestId("settings-env-add"));
    const value = screen.getByTestId("settings-env-value-2") as HTMLInputElement;
    fireEvent.change(screen.getByTestId("settings-env-name-2"), { target: { value: "CARGO_TARGET_DIR" } });
    fireEvent.change(value, { target: { value: "/target" } });
    value.focus();
    value.setSelectionRange(0, 0);
    fireEvent.click(screen.getByTestId("settings-env-token-run_dir"));
    expect(screen.getByTestId("settings-env-value-2")).toHaveValue("{run_dir}/target");
  });

  it("never empties a stored secret: unmarked it asks for a value, marked again it is unchanged", async () => {
    await renderSection();
    fireEvent.click(screen.getByTestId("settings-env-secret-1"));
    expect(screen.getByTestId("settings-env-error-1")).toHaveTextContent("Type a value to unmark the secret");
    fireEvent.click(screen.getByTestId("settings-env-secret-1"));
    expect(screen.queryByTestId("settings-env-error-1")).toBeNull();
    expect(screen.getByTestId("settings-env-value-1")).toHaveAttribute("placeholder", "••••••••");
    fireEvent.change(screen.getByTestId("settings-env-value-0"), { target: { value: "ccache" } });
    await waitFor(() => expect(saveMock).toHaveBeenCalledTimes(1), { timeout: 2000 });
    expect(saveMock.mock.calls[0][0][1]).toEqual({ name: "GITHUB_TOKEN", value: null, secret: true });
  });

  it("keeps the editor greyed and writes nothing when the layer failed to load", async () => {
    fetchMock.mockRejectedValue(new Error("daemon unreachable"));
    render(<EnvironmentSection section={SECTION} />);
    await waitFor(() => expect(screen.getByTestId("setting-row-env")).toHaveTextContent("daemon unreachable"));
    expect(screen.getByTestId("settings-env-add")).toBeDisabled();
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(saveMock).not.toHaveBeenCalled();
  });

  it("says why a write failed", async () => {
    saveMock.mockRejectedValue(new Error("`PATH` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared"));
    await renderSection();
    fireEvent.click(screen.getByTestId("settings-env-remove-0"));
    await screen.findByTestId("settings-env-save-error", undefined, { timeout: 2000 });
    expect(screen.getByTestId("setting-row-env")).toHaveTextContent("`PATH` is reserved by PDO");
  });
});
