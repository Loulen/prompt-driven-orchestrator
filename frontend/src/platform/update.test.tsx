/** The product's own update: what is installed, what is new, and the update itself, from the button to the page that reloads. */
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import UpdateModals from "../app/UpdateModals";
import { SETTINGS_CATEGORIES } from "../settings/model/settingsCategories";
import { resetModalFrameMemory } from "../shared/ui/kit/modalFrameMemory";
import { resetToasts } from "../shared/ui/toast";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import { type FakeDaemon, fakeDaemon, later, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import { why } from "../test/steps";
import ServiceHealthIndicator from "./components/ServiceHealthIndicator";
import VersionBadge from "./components/VersionBadge";
import VersionUpdateSection from "./components/VersionUpdateSection";
import type { UpdateStatus } from "./model/update";
import { coreLabel, installedVersionLabel } from "./model/updateStatus";
import { useUpdateFlow } from "./store/useUpdateFlow";
import { useUpdateStatus } from "./store/useUpdateStatus";

const NOW = "2026-12-01T12:00:00Z";
const behind: UpdateStatus = {
  channel_name: "PDO", installed_version: "2.140.0", core_version: "2.140.0", latest_version: "2.142.0", newer_available: true, checked_at: "2026-12-01T09:00:00Z",
  source: "GitHub Releases", source_url: "https://api.example.net/latest", source_page_url: "https://example.net/releases", check_enabled: true,
  install_method: "homebrew", manual_command: "brew upgrade pdo", supervision: "systemd", reason: null, last_error: null, active_runs: 2, can_apply: true, apply_blocked_reason: null, last_attempt: null,
};
const current = { latest_version: "2.140.0", newer_available: false };
const distribution = { channel_name: "acme-pdo", installed_version: "0.3.0", latest_version: "0.4.0", install_method: "declared" as const };
const attempt = (more: object = {}) => ({ schema: "1", attempt_id: "a1", status: "running", started_at: "2026-12-01T11:00:00Z", finished_at: null, exit_code: null, method: "homebrew", command: "brew upgrade pdo", supervision: "systemd", log_path: "/tmp/a1.log", from_version: "2.140.0", to_version: "2.142.0", reason: null, rolled_back: false, verify_timeout_secs: null, ...more }) as NonNullable<UpdateStatus["last_attempt"]>;

let daemon: FakeDaemon;
let status: UpdateStatus;
beforeEach(() => {
  status = behind;
  daemon = fakeDaemon({
    "GET /update": () => status,
    "GET /update/changelog": () => ({ installed_version: status.installed_version, latest_version: status.latest_version, missed_versions: status.newer_available ? ["2.142.0", "2.141.0"] : [], source: "remote", fallback_reason: null, markdown: "## 2.142.0\n\nFaster." }),
    "POST /authorize": ({ body }: { body: { operations: unknown[] } }) => ({ decisions: body.operations.map(() => ({ decision: "allow" })) }),
  });
  vi.setSystemTime(new Date(NOW));
});
afterEach(() => {
  cleanup();
  resetToasts();
  localStorage.clear();
  resetModalFrameMemory();
  delete document.documentElement.dataset.brand;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
const deny = (what: string, sentence: string) =>
  daemon.on("POST /authorize", ({ body }: { body: { operations: { resource: string; verb: unknown }[] } }) => ({
    decisions: body.operations.map(({ resource, verb }) => (`${resource} ${typeof verb === "string" ? verb : (verb as { action: string }).action}` === what ? { decision: "deny", reason: "r", sentence } : { decision: "allow" })),
  }));
const press = async (target: string | Element) => {
  fireEvent.click(typeof target === "string" ? screen.getByTestId(target) : target);
  await settle();
};
const part = (id: string) => (screen.queryByTestId(id) ? seen(screen.getByTestId(id), { titles: true }) : null);

const SECTION = SETTINGS_CATEGORIES.flatMap((c) => c.sections).find((s) => s.id === "version-update")!;
const settings: unknown[] = [];
/** The app around an update: its badge, its windows, and the section of the Settings. */
function App({ section = false }: { section?: boolean }) {
  const { status: link } = useDaemonSocket();
  const { status: update } = useUpdateStatus();
  const flow = useUpdateFlow(update, link);
  return (
    <>
      <VersionBadge version="2.140.0" label={update ? installedVersionLabel(update) : undefined} update={update} onClick={() => flow.setChangelogOpen(true)} />
      <UpdateModals updateStatus={update} flow={flow} openSettings={(at) => settings.push(at)} />
      {section && <div data-testid="settings"><VersionUpdateSection section={SECTION} active onOpenChangelog={() => flow.setChangelogOpen(true)} onRequestUpdate={() => flow.setUpdateConfirmOpen(true)} onToggleCheck={(on) => toggled(on)} /></div>}
    </>
  );
}
let toggled: (on: boolean) => Promise<void> = async () => {};
const badge = () => part("statusbar-version");

it("the badge names what is installed, and what is newer only when it is known", async () => {
  const cases: [string, Partial<UpdateStatus>][] = [
    ["a newer one", {}], ["the last one", current], ["a build ahead", { latest_version: "2.139.0", newer_available: false }], ["unknown", { latest_version: null, newer_available: false }], ["the check is off", { check_enabled: false }],
    ["a distribution", distribution],
  ];
  const got: Record<string, unknown> = {};
  render(<App />);
  got["not read yet"] = badge();
  cleanup();
  for (const [name, over] of cases) {
    status = { ...behind, ...over };
    render(<App />);
    await settle();
    got[name] = badge();
    cleanup();
  }
  expect(got).toEqual({
    "not read yet": ["[v2.140.0]‹What's new in this build›"],
    "a newer one": ["[v2.140.0→ 2.142.0]‹v2.142.0 is available — see what's new›"],
    "the last one": ["[v2.140.0]‹What's new in this build›"],
    "a build ahead": ["[v2.140.0]‹What's new in this build›"],
    unknown: ["[v2.140.0]‹What's new in this build›"],
    "the check is off": ["[v2.140.0]‹What's new in this build›"],
    "a distribution": ["[acme-pdo 0.3.0 (core PDO 2.140.0)→ 0.4.0]‹v0.4.0 is available — see what's new›"],
  });
  const services = [undefined, { persistent: true }, { persistent: null }, { persistent: false }].map((service) => {
    const { container, unmount } = render(<ServiceHealthIndicator service={service as never} />);
    const said = [seen(container), container.querySelector(".text-st-await")?.getAttribute("aria-label")];
    unmount();
    return said;
  });
  expect(services).toEqual([[[], undefined], [[], undefined], [[], undefined], [["<triangle-alert>"], "Ephemeral daemon: pdo service install"]]);
});

it("the Settings tell the version, its source and its command, and offer the update only when there is one to run", async () => {
  const blocked = { can_apply: false, manual_command: null, apply_blocked_reason: "acme-pdo declares no update command." };
  const cases: [string, Partial<UpdateStatus>, string?][] = [
    ["behind", {}],
    ["up to date", current],
    ["a build ahead of the last release", { latest_version: "2.139.0", newer_available: false }],
    ["never checked", { latest_version: null, newer_available: false, checked_at: null, reason: "Not checked yet." }],
    ["the check is off", { check_enabled: false, latest_version: null, newer_available: false, checked_at: null, reason: "The update check is off." }],
    ["the check was turned off since", { ...current, check_enabled: false }],
    ["no release source", { source: null, source_url: null, source_page_url: null, latest_version: null, newer_available: false, checked_at: null, reason: "No release source is declared." }],
    ["installed nobody knows how", { install_method: "unknown", can_apply: false, supervision: "none", apply_blocked_reason: "The install method was not detected." }],
    ["a distribution", { ...distribution, supervision: "launchd", source_page_url: null }],
    ["a distribution without a command", { ...distribution, ...blocked }],
    ["the product under another name", {}, "acogni-driver"],
  ];
  const got: Record<string, unknown> = {};
  render(<App section />);
  got["not read yet"] = part("settings");
  cleanup();
  for (const [name, over, brand] of cases) {
    if (brand) document.documentElement.dataset.brand = brand;
    status = { ...behind, ...over };
    render(<App section />);
    await settle();
    got[name] = part("settings");
    cleanup();
  }
  expect(got).toEqual({
    "not read yet": ["Version & update", "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <refresh-cw> Check now]", "<loader-circle> Loading"],
    behind: [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [<download>Update to v2.142.0]‹Update to v2.142.0› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest v2.142.0 [What's new]‹What changed since your version›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "up to date": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0 up to date",
      "Latest v2.140.0 [What's new]‹The changelog of this build›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "a build ahead of the last release": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0 up to date",
      "Latest v2.139.0 [What's new]‹The changelog of this build›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "never checked": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest — Not checked yet.‹Not checked yet.› [What's new]‹The changelog of this build›",
      "Checked — · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "the check is off": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [off <refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[ Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest — The update check is off.‹The update check is off.› [What's new]‹The changelog of this build›",
      "Checked — · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "the check was turned off since": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [off <refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[ Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest v2.140.0 [What's new]‹The changelog of this build›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "no release source": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [off <refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest — No release source is declared.‹No release source is declared.› [What's new]‹The changelog of this build›",
      "Checked —",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "installed nobody knows how": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v2.142.0]‹The install method was not detected.› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> PDO 2.140.0",
      "Latest v2.142.0 [What's new]‹What changed since your version›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Unknown · manual (no service)",
      "Command brew upgrade pdo‹Install method not detected: no update from here; to update, run›",
      "<triangle-alert> The install method was not detected.‹The install method was not detected.›",
    ],
    "a distribution": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [<download>Update to v0.4.0]‹Update to v0.4.0› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed acme-pdo 0.3.0 (core PDO 2.140.0)‹acme-pdo 0.3.0 (core PDO 2.140.0)›",
      "Latest v0.4.0 [What's new]‹What changed since your version›",
      "Checked 3 h ago · GitHub Releases‹https://api.example.net/latest›",
      "Method Declared by the distribution · launchd agent",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
    "a distribution without a command": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v0.4.0]‹acme-pdo declares no update command.› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed acme-pdo 0.3.0 (core PDO 2.140.0)‹acme-pdo 0.3.0 (core PDO 2.140.0)›",
      "Latest v0.4.0 [What's new]‹What changed since your version›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Declared by the distribution · systemd service",
      "Command none‹acme-pdo declares no update command: update it the way it was installed›",
      "<triangle-alert> acme-pdo declares no update command.‹acme-pdo declares no update command.›",
    ],
    "the product under another name": [
      "Version & update",
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [<download>Update to v2.142.0]‹Update to v2.142.0› [<refresh-cw> Check now]",
      "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon› At start, every 6 h and on demand; off, no request ever leaves the daemon",
      "[on Update check]‹Update check›",
      "<zap: Saved at once>‹Saved at once›",
      "Installed <icon> Acogni Driver 2.140.0",
      "Latest v2.142.0 [What's new]‹What changed since your version›",
      "Checked 3 h ago · GitHub Releases‹https://example.net/releases›",
      "Method Homebrew · systemd service",
      "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
    ],
  });
  expect(daemon.unknown).toEqual([]); // no log is asked for without an update
  expect([coreLabel({ ...behind, ...distribution }), coreLabel(behind)]).toEqual(["core PDO 2.140.0", null]);
});

it("the last update is told in the Settings: how it ended, in a few words, and its log", async () => {
  const cases: [string, Parameters<typeof attempt>[0]][] = [
    ["running", {}], ["done", { status: "succeeded" }], ["failed", { status: "failed", exit_code: 2, reason: "Checksum mismatch. The archive was thrown away." }], ["failed without a code", { status: "failed" }],
    ["rolled back", { status: "failed", rolled_back: true, reason: "v2.142.0 did not answer within 60 s. v2.140.0 and its data were restored." }],
  ];
  const got: Record<string, unknown> = {};
  for (const [name, over] of cases) {
    status = { ...behind, last_attempt: attempt(over) };
    render(<App section />);
    await settle();
    got[name] = [part("setting-version-last-attempt"), screen.getByTestId("setting-version-last-attempt-row").dataset.tone ?? null];
    if (name !== "rolled back") cleanup();
  }
  expect(got).toEqual({
    running: [["Last update <circle-question-mark> running 1 h ago · from v2.140.0 · Homebrew [View log]‹/tmp/a1.log›"], null],
    done: [["Last update <circle-check> succeeded 1 h ago · from v2.140.0 · Homebrew [View log]‹/tmp/a1.log›"], null],
    failed: [["Last update <circle-x> failed (exit 2) 1 h ago · Checksum mismatch‹Checksum mismatch. The archive was thrown away.› [View log]‹/tmp/a1.log›"], "failed"],
    "failed without a code": [["Last update <circle-x> failed 1 h ago · from v2.140.0 · Homebrew [View log]‹/tmp/a1.log›"], "failed"],
    "rolled back": [["Last update <circle-x> rolled back 1 h ago · did not answer within 60 s‹v2.142.0 did not answer within 60 s. v2.140.0 and its data were restored.› [View log]‹/tmp/a1.log›"], "failed"],
  });
  const slow = later("line 1\nline 2");
  daemon.on("GET /update/attempts/a1/log", slow.answer);
  const log = () => screen.queryByTestId("setting-version-attempt-log")?.textContent ?? null;
  expect(daemon.asked(/attempts/)).toEqual([]);
  expect(document.querySelector(".set-sec__by")?.textContent).toMatch(/^by /); // in the small letters of a signature
  await press("setting-version-attempt-log-toggle");
  const logs = [log()];
  slow.release();
  await settle();
  logs.push(log());
  await press("setting-version-attempt-log-toggle");
  logs.push(log());
  daemon.on("GET /update/attempts/a1/log", new Status(404));
  await press("setting-version-attempt-log-toggle");
  logs.push(log());
  expect(logs).toEqual(["Loading…", "line 1\nline 2", null, "Could not load the log: GET /update/attempts/a1/log failed: 404"]);
});

it("« Check now » asks the release source at once and tells everyone; the check can be turned off", async () => {
  status = { ...behind, ...current };
  render(<App section />);
  await settle();
  const slow = later({ ...behind, checked_at: NOW });
  daemon.on("POST /update/check", slow.answer);
  await press("setting-version-check-now");
  const during = [screen.getByTestId("setting-version-check-now").getAttribute("aria-label"), (screen.getByTestId("setting-version-check-now") as HTMLButtonElement).disabled || screen.getByTestId("setting-version-check-now").getAttribute("aria-disabled")];
  status = { ...behind, checked_at: NOW };
  slow.release();
  await settle();
  expect([during, part("setting-version-latest"), part("setting-version-checked-at"), badge()]).toEqual([
    ["Checking…", true],
    ["Latest v2.142.0 [What's new]‹What changed since your version›"],
    ["Checked just now · GitHub Releases‹https://example.net/releases›"],
    ["[v2.140.0→ 2.142.0]‹v2.142.0 is available — see what's new›"],
  ]);
  daemon.on("POST /update/check", new Status(502, { error: "rate limited" }));
  await press("setting-version-check-now");
  const failed = part("setting-version-check-error");

  const asked: boolean[] = [];
  const wait = later(undefined);
  toggled = async (on) => {
    asked.push(on);
    await wait.answer();
    status = { ...status, check_enabled: on, latest_version: null, newer_available: false, reason: on ? "Never checked." : "The update check is off." };
  };
  const box = () => screen.getByRole<HTMLInputElement>("switch");
  await press(box());
  const held = [box().disabled, part("setting-version-check-error")];
  wait.release();
  await settle();
  const off = [box().getAttribute("aria-checked") ?? box().checked, part("setting-version-latest"), badge()];
  await press(box());
  const on = part("setting-version-latest");
  status = behind; // the daemon's own check, a moment later
  await settle(1500);
  expect([failed, held, off, on, part("setting-version-latest"), asked]).toEqual([
    ["Check failed rate limited‹rate limited›"],
    [true, null],
    ["false", ["Latest — The update check is off.‹The update check is off.› [What's new]‹The changelog of this build›"], ["[v2.140.0]‹What's new in this build›"]],
    ["Latest — Not checked yet since re-enabling.‹Not checked yet since re-enabling.› [What's new]‹The changelog of this build›"],
    ["Latest v2.142.0 [What's new]‹What changed since your version›"],
    [false, true],
  ]);
  toggled = () => Promise.reject(new Error("settings.toml is read-only"));
  await press(box());
  expect(part("setting-version-check-error")).toEqual(["Check failed settings.toml is read-only‹settings.toml is read-only›"]);
  toggled = async () => {};
});

it("its command is copied, « Copied » for a moment; what the rules refuse is greyed with the reason", async () => {
  const copied: string[] = [];
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: async (text: string) => void copied.push(text) } });
  render(<App section />);
  await settle();
  const names = () => ["setting-version-copy-command", "changelog-copy-command"].map((id) => screen.queryByTestId(id)?.getAttribute("aria-label") ?? null);
  await press("setting-version-whats-new");
  await press("setting-version-copy-command");
  await settle(1000);
  await press("changelog-copy-command");
  const now = names();
  await settle(500);
  const later1 = names();
  // The version is read again under the window: its notes are not.
  status = { ...behind, checked_at: NOW };
  await daemon.emit({ type: "resync" });
  await press("setting-version-check-now");
  expect(daemon.asked(/changelog/)).toHaveLength(1);
  await settle(1000);
  expect([copied, now, later1, names()]).toEqual([["brew upgrade pdo", "brew upgrade pdo"], ["Copied", "Copied"], ["Copy command", "Copied"], ["Copy command", "Copy command"]]);
  cleanup();
  const sentence = "Only a Maintainer updates this instance.";
  for (const [what, id] of [["update apply", "setting-version-update-button"], ["update check", "setting-version-check-now"]]) {
    deny(what, sentence);
    render(<App section />);
    await settle();
    expect([what, screen.getByTestId(id).getAttribute("aria-disabled"), (await why(id))?.includes(sentence)]).toEqual([what, "true", true]);
    if (what === "update apply") {
      await press("statusbar-version");
      expect([screen.getByTestId("changelog-update").getAttribute("aria-disabled"), (await why("changelog-update"))?.includes(sentence)]).toEqual(["true", true]);
      cleanup();
      // Nothing to update either: it is the refusal that is told, in both places.
      status = { ...behind, ...current };
      render(<App section />);
      await settle();
      await press("statusbar-version");
      for (const button of [id, "changelog-update"]) expect([button, (await why(button))?.includes(sentence)]).toEqual([button, true]);
      status = behind;
    }
    cleanup();
  }
  deny("instance_settings update", sentence);
  render(<App section />);
  await settle();
  expect([screen.getByRole<HTMLInputElement>("switch").disabled, part("setting-row-update-check")]).toEqual([true, ["Update check‹Only a Maintainer updates this instance.› Only a Maintainer updates this instance.", "[off on Update check]‹Update check›", "<zap: Saved at once>‹Saved at once›"]]);
});

it("What's new: the versions missed and their notes, or why only the ones of this build show", async () => {
  type Notes = { latest_version?: string | null; missed_versions?: string[]; fallback_reason?: string | null };
  const cases: [string, Partial<UpdateStatus>, Notes | Status][] = [
    ["two versions behind", {}, {}],
    ["up to date", current, { missed_versions: [] }],
    ["the notes cannot be reached", {}, { fallback_reason: "timeout after 5 s" }],
    ["the check is off", { check_enabled: false }, { fallback_reason: "check off", latest_version: null, missed_versions: [] }],
    ["no release source", { source_url: null, source: null, latest_version: null, newer_available: false }, { fallback_reason: "no source", latest_version: null, missed_versions: [] }],
    ["the daemon fails", {}, new Status(500, { error: "no changelog" })],
    ["a distribution", distribution, { latest_version: "0.4.0", missed_versions: ["0.4.0"] }],
    // What to type to update, before why the app does not: the reason alone helps nobody.
    ["installed nobody knows how", { install_method: "unknown", manual_command: "Build from source, then restart the daemon.", can_apply: false, apply_blocked_reason: "The install method was not detected." }, {}],
    ["no command", { ...distribution, manual_command: null, can_apply: false, apply_blocked_reason: "Update it by hand." }, {}],
    ["an update already runs", { can_apply: false, apply_blocked_reason: "An update is already running." }, {}],
  ];
  const got: Record<string, unknown> = {};
  for (const [name, over, notes] of cases) {
    status = { ...behind, ...over };
    daemon.on("GET /update/changelog", notes instanceof Status ? notes : { installed_version: status.installed_version, latest_version: "2.142.0", missed_versions: ["2.142.0", "2.141.0"], source: "remote", fallback_reason: null, markdown: "## 2.142.0\n\nFaster.", ...notes });
    render(<App />);
    await settle();
    await press("statusbar-version");
    await settle(100);
    got[name] = part("changelog-modal");
    cleanup();
  }
  expect(got).toEqual({
    "two versions behind": [
      "What's new v2.140.0 → v2.142.0 · 2 behind [100%] [<maximize2> Expand] [<x> Close]",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [<download>Update]‹Update PDO from the app›",
    ],
    "up to date": [
      "What's new v2.140.0 <check>up to date [100%] [<maximize2> Expand] [<x> Close]",
      "<check>Latest release · embedded changelog",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹Nothing to update. Reinstall manually›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [off <download>Update]‹No newer version is known: nothing to update.›",
    ],
    "the notes cannot be reached": [
      "What's new v2.140.0 → v2.142.0 · 2 behind [100%] [<maximize2> Expand] [<x> Close]",
      "<wifi-off> Release notes offline · embedded changelog‹Release notes unreachable: timeout after 5 s›",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [<download>Update]‹Update PDO from the app›",
    ],
    "the check is off": [
      "What's new v2.140.0 [100%] [<maximize2> Expand] [<x> Close]",
      "<bell-off> Update check off · embedded changelog‹check off›",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [off <download>Update]‹No newer version is known: nothing to update.›",
    ],
    "no release source": [
      "What's new v2.140.0 [100%] [<maximize2> Expand] [<x> Close]",
      "<bell-off> No release source · embedded changelog‹no source›",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [off <download>Update]‹No newer version is known: nothing to update.›",
    ],
    "the daemon fails": [
      "What's new v2.140.0 [100%] [<maximize2> Expand] [<x> Close]",
      "<triangle-alert>Changelog unavailable: no changelog",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [<download>Update]‹Update PDO from the app›",
    ],
    "a distribution": [
      "What's new acme-pdo 0.3.0 (core PDO 2.140.0) → v0.4.0 · 1 behind [100%] [<maximize2> Expand] [<x> Close]",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [<download>Update]‹Update acme-pdo from the app›",
    ],
    "installed nobody knows how": [
      "What's new v2.140.0 → v2.142.0 · 2 behind [100%] [<maximize2> Expand] [<x> Close]",
      "2.142.0",
      "Faster.",
      "<triangle-alert> Install method not detected‹Build from source, then restart the daemon.›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update›",
    ],
    "no command": [
      "What's new acme-pdo 0.3.0 (core PDO 2.140.0) → v2.142.0 · 2 behind [100%] [<maximize2> Expand] [<x> Close]",
      "2.142.0",
      "Faster.",
      "<triangle-alert> acme-pdo declares no update command‹Update it by hand.›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update›",
    ],
    "an update already runs": [
      "What's new v2.140.0 → v2.142.0 · 2 behind [100%] [<maximize2> Expand] [<x> Close]",
      "2.142.0",
      "Faster.",
      "brew upgrade pdo [<copy> Copy command]‹To update, run in a terminal: the daemon restarts, tmux sessions survive›",
      "[<sliders-horizontal>Version & update]‹Settings › General › Version & update› [off <download>Update]‹An update is already running.›",
    ],
  });
  settings.length = 0;
  const slow = later({ installed_version: "2.140.0", latest_version: null, missed_versions: [], source: "embedded", fallback_reason: null, markdown: "Notes" });
  daemon.on("GET /update/changelog", slow.answer);
  daemon.on("GET /update", new Status(500));
  render(<App />);
  await settle();
  await press("statusbar-version");
  const reading = part("changelog-modal");
  slow.release();
  await settle(100);
  expect([reading, part("changelog-modal")]).toEqual([
    ["What's new [100%] [<maximize2> Expand] [<x> Close]", "Loading...", "Loading the version state…", "[<sliders-horizontal>Version & update]‹Settings › General › Version & update›"],
    ["What's new v2.140.0 [100%] [<maximize2> Expand] [<x> Close]", "Notes", "Loading the version state…", "[<sliders-horizontal>Version & update]‹Settings › General › Version & update›"],
  ]);
  cleanup();
  daemon.on("GET /update", () => status);
  render(<App />);
  await settle();
  await press("statusbar-version");
  await press("changelog-open-settings");
  const there = () => screen.queryByTestId("changelog-modal") !== null;
  const closed = [there()];
  for (const close of [() => press(screen.getByRole("button", { name: "Close" })), async () => (fireEvent.keyDown(document.activeElement!, { key: "Escape" }), await settle())]) {
    await press("statusbar-version");
    closed.push(there());
    await close();
    closed.push(there());
  }
  expect([settings, closed]).toEqual([[{ category: "general", section: "version-update" }], [false, true, false, true, false]]);
});

/** From the badge to the press of « Update now ». */
async function start(section = false) {
  render(<App section={section} />);
  await settle();
  await press("statusbar-version");
  await press("changelog-update");
}
const waiting = () => (screen.queryByTestId("update-waiting") ? [screen.getByTestId("update-waiting").dataset.phase, ...seen(screen.getByTestId("update-waiting"), { titles: true })] : null);
const applied = { attempt_id: "a1", status: "running", method: "homebrew", command: "brew upgrade pdo", supervision: "systemd", log_path: "/tmp/a1.log", started_at: NOW, from_version: "2.140.0" };

it("an update is confirmed with what it does to the Runs, then followed until the new version answers, and the page reloads", async () => {
  const confirms = [];
  for (const over of [{}, { active_runs: 1, supervision: "none" as const }, { active_runs: 0, supervision: "launchd" as const, ...distribution }]) {
    status = { ...behind, ...over };
    await start();
    confirms.push(seen(screen.getByTestId("update-confirm"), { titles: true }).filter((line) => !/Zoom|Expand/.test(line)));
    if (confirms.length < 3) cleanup();
  }
  const asked = () => screen.queryByRole("dialog", { name: "Update acme-pdo to v0.4.0?" }) !== null;
  const left = [asked()];
  await press(within(screen.getByTestId("update-confirm")).getByRole("button", { name: "Expand" }));
  const kept = Object.keys(localStorage);
  for (const leave of [() => press("update-confirm-cancel"), () => press(within(screen.getByTestId("update-confirm")).getByRole("button", { name: "Close" })), async () => (fireEvent.keyDown(document.activeElement!, { key: "Escape" }), await settle())]) {
    if (!asked()) await press("changelog-update");
    left.push(asked());
    await leave();
    left.push(asked());
  }
  expect([confirms, left, kept, daemon.asked(/^POST .update/)]).toEqual([
    [
      [
        "<download>",
        "Update PDO to v2.142.0?‹Update PDO to v2.142.0?›",
        "brew upgrade pdo‹Runs detached from the daemon›",
        "<rotate-cw>systemd service reinstalled and restarted <triangle-alert>2 active Runs · tmux sessions survive, Runs resume with the daemon",
        "[Cancel] [<download>Update now]",
      ],
      [
        "<download>",
        "Update PDO to v2.142.0?‹Update PDO to v2.142.0?›",
        "brew upgrade pdo‹Runs detached from the daemon›",
        "<rotate-cw>Daemon stopped and relaunched with its current arguments <triangle-alert>1 active Run · tmux sessions survive, Runs resume with the daemon",
        "[Cancel] [<download>Update now]",
      ],
      [
        "<download>",
        "Update acme-pdo to v0.4.0?‹Update acme-pdo to v0.4.0?›",
        "brew upgrade pdo‹Runs detached from the daemon›",
        "<rotate-cw>launchd agent reinstalled and restarted No active Run · the page reconnects on its own",
        "[Cancel] [<download>Update now]",
      ],
    ],
    [true, true, false, true, false, true, false],
    ["pdo.modal.update-confirm"],
    [],
  ]);
  cleanup();

  status = behind;
  await start();
  const reload = vi.fn();
  vi.stubGlobal("location", { ...window.location, host: location.host, origin: location.origin, protocol: location.protocol, hash: "", reload });
  const slow = later(applied);
  daemon.on("POST /update/apply", slow.answer);
  await press("update-confirm-ok");
  const pending = seen(screen.getByTestId("update-confirm")).at(-1);
  slow.release();
  await settle();
  const steps = [pending, screen.queryByTestId("changelog-modal"), waiting()];
  status = { ...behind, last_attempt: attempt({ verify_timeout_secs: 60 }) };
  await settle(1500);
  daemon.down = true;
  daemon.socket("/ws").end(1006);
  await settle(1500);
  steps.push(waiting());
  daemon.down = false;
  await settle(30_000);
  steps.push(waiting());
  status = { ...behind, installed_version: "2.142.0", newer_available: false };
  await settle(1500);
  steps.push(waiting());
  const early = reload.mock.calls.length;
  await settle(600);
  expect([steps, early, reload.mock.calls.length]).toEqual([
    [
      "[Cancel] [off <loader-circle>Starting…]",
      null,
      [
        "applying",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <loader-circle>Running the update command… Reloads by itself · agent sessions keep running",
      ],
      [
        "restarting",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <check>Update command ran <loader-circle>The daemon is restarting — reconnecting… Reloads by itself · agent sessions keep running",
      ],
      [
        "verifying",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <check>Update command ran <loader-circle>Reconnected — checking the version… Reloads by itself · agent sessions keep running",
      ],
      [
        "reload",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <check>Update command ran <check>Updated — reloading the page… Reloads by itself · agent sessions keep running",
      ],
    ],
    0,
    1,
  ]);
});

it("the page reloads as soon as the new version answers, whether its line dropped, came back or not", async () => {
  daemon.on("POST /update/apply", applied);
  vi.stubGlobal("location", { ...window.location, host: location.host, origin: location.origin, protocol: location.protocol, hash: "", reload: vi.fn() });
  const phases = [];
  for (const dropped of [false, true]) {
    status = behind;
    await start();
    await press("update-confirm-ok");
    if (dropped) {
      daemon.refuses = () => true;
      daemon.socket("/ws").end(1006);
    }
    await settle(1500);
    phases.push(waiting()![0]);
    status = { ...behind, installed_version: "2.142.0", newer_available: false };
    await settle(1500);
    phases.push(waiting()![0]);
    cleanup();
  }
  expect(phases).toEqual(["applying", "reload", "restarting", "reload"]);
});

it("an update that goes wrong says how: refused, failed, back on the old version, or no change at all", async () => {
  const ends: Record<string, unknown> = {};
  const go = async (name: string, then: () => unknown) => {
    status = behind;
    daemon.down = false;
    daemon.on("POST /update/apply", applied);
    settings.length = 0;
    await start();
    if (name === "refused") daemon.on("POST /update/apply", new Status(409, { error: "An update is already running." }));
    await press("update-confirm-ok");
    await then();
    ends[name] = waiting();
  };
  await go("refused", () => {});
  await press("update-waiting-dismiss");
  const closed = waiting();
  cleanup();
  await go("another attempt's end changes nothing", async () => {
    status = { ...behind, last_attempt: attempt({ attempt_id: "older", status: "failed", reason: "old" }) };
    await settle(1500);
  });
  cleanup();
  await go("the command failed", async () => {
    status = { ...behind, last_attempt: attempt({ status: "failed", exit_code: 1 }) };
    await settle(1500);
  });
  await press("update-waiting-open-settings");
  const opened = [settings.slice(), waiting()];
  cleanup();
  await go("the same version came back", async () => {
    status = { ...behind, last_attempt: attempt({ status: "succeeded" }) };
    await settle(1500);
    daemon.socket("/ws").end(1006);
    await settle(3000);
  });
  cleanup();
  await go("the same version came back at once, with no word of the attempt", async () => {
    daemon.socket("/ws").end(1006);
    await settle(3000);
  });
  cleanup();
  await go("the new version is silent", async () => {
    status = { ...behind, last_attempt: attempt({ verify_timeout_secs: 60 }) };
    await settle(1500);
    daemon.down = true;
    daemon.socket("/ws").end(1006);
    await settle(61_000);
  });
  await settle(1000);
  const restoring = waiting();
  status = { ...behind, last_attempt: attempt({ status: "failed", rolled_back: true, reason: "v2.142.0 did not answer within 60 s. v2.140.0 and its data were restored." }) };
  daemon.down = false;
  await settle(1500);
  expect([ends, closed, opened, restoring, waiting()]).toEqual([
    {
      refused: ["failed", "<triangle-alert>", "Update failed", "An update is already running.", "[Open the log]‹Settings › General › Version & update› [Close]"],
      "another attempt's end changes nothing": [
        "applying",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <loader-circle>Running the update command… Reloads by itself · agent sessions keep running",
      ],
      "the command failed": [
        "failed",
        "<triangle-alert>",
        "Update failed",
        "The update command exited with code 1.",
        "attempt a1 · brew upgrade pdo‹brew upgrade pdo›",
        "[Open the log]‹Settings › General › Version & update› [Close]",
      ],
      "the same version came back": [
        "same-version",
        "<triangle-alert>",
        "Update did not take effect",
        "The daemon came back on v2.140.0 — the binary did not change.",
        "attempt a1 · brew upgrade pdo‹brew upgrade pdo›",
        "[Open the log]‹Settings › General › Version & update› [Close]",
      ],
      "the same version came back at once, with no word of the attempt": [
        "same-version",
        "<triangle-alert>",
        "Update did not take effect",
        "The daemon came back on v2.140.0 — the binary did not change.",
        "[Open the log]‹Settings › General › Version & update› [Close]",
      ],
      "the new version is silent": [
        "rolling-back",
        "<loader-circle>",
        "Updating from v2.140.0…",
        "<check>Snapshot of the data and the binary <check>Update command ran <x>v2.142.0 did not answer within 60 s <loader-circle>Restoring v2.140.0 and its data… Reloads by itself · agent sessions keep running",
      ],
    },
    null,
    [[{ category: "general", section: "version-update" }], null],
    [
      "rolling-back",
      "<loader-circle>",
      "Updating from v2.140.0…",
      "<check>Snapshot of the data and the binary <check>Update command ran <x>v2.142.0 did not answer within 60 s <loader-circle>Restoring v2.140.0 and its data… Reloads by itself · agent sessions keep running",
    ],
    [
      "rolled-back",
      "<triangle-alert>",
      "Update failed · back on v2.140.0",
      "v2.142.0 did not answer within 60 s.",
      "v2.140.0 and its data were restored.",
      "[Open the log]‹Settings › General › Version & update› [Close]",
    ],
  ]);
});

it("an update that lasts says so past a minute and a half, more when it has to verify and restore, and can be let go", async () => {
  daemon.on("POST /update/apply", applied);
  const slow = () => screen.queryByTestId("update-waiting-slow") !== null;
  const got = [];
  for (const verify of [null, 60]) {
    status = { ...behind, last_attempt: attempt({ verify_timeout_secs: verify }) };
    await start();
    await press("update-confirm-ok");
    const limit = 90_000 + (verify ?? 0) * 2000;
    await settle(limit);
    const before = slow();
    await settle(1500);
    got.push([before, slow()]);
    if (verify === null) cleanup();
  }
  const last = waiting();
  await press(screen.getByRole("button", { name: "Keep using the old version" }));
  expect([got, last, waiting()]).toEqual([
    [[false, true], [false, true]],
    [
      "applying",
      "<loader-circle>",
      "Updating from v2.140.0…",
      "<check>Snapshot of the data and the binary <loader-circle>Running the update command… Reloads by itself · agent sessions keep running",
      "<triangle-alert> Taking longer than expected · restart the daemon by hand if it does not come back",
      "[Keep using the old version]",
    ],
    null,
  ]);
});
