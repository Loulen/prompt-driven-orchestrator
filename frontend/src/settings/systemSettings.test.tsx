import { act } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { announceUpdateStatus, UPDATE_STATUS_CHANGED } from "../platform/model/updateStatus";
import { useBugReport } from "../platform/store/bugReport";
import { playChime } from "../run/store/soundAdapter";
import { disposeWaitingAlertSettings, initWaitingAlertSettings } from "../run/store/waitingAlertSettings";
import type { Project } from "../workspace/model/project";
import type { SettingsDaemon } from "../test/settingsDaemon";
import { flip, footer, go, help, marks, openSettings, row, section, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look, settle, shown, type, why } from "../test/steps";
import { held, refuse } from "../test/workspaceDaemon";

vi.mock("../run/store/soundAdapter", { spy: true });

/**
 * What Settings says of the instance itself: its telemetry (ADR-0090), its version and
 * update (ADR-0099), its disk, its diagnostics, and the alerts of this browser.
 */

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
});
afterEach(stopSettings);

const open = async (category: string, over: object = {}) => {
  const app = await openSettings(over);
  await go(category);
  await settle(100);
  return app;
};

describe("the telemetry", () => {
  it("is off: nothing leaves, and the page says what would", async () => {
    await open("telemetry");
    expect(["otlp-export", "prometheus-metrics", "identity", "what-is-sent"].map(section)).toEqual([
      [
        "OTLP export",
        "Export over OTLP‹Metrics and traces; off by default; logs are never exported⏎Source: built-in default (off). Nothing leaves this instance.›",
        "[ Export over OTLP]‹Export over OTLP›",
        "Collector endpoint‹OTLP over HTTP (protobuf); /v1/metrics and /v1/traces are added⏎Source: none set.›",
        "{https://otel.example.org:4318: (https://otel.example.org:4318)}",
        "Headers‹Sent with every export (an API key); stored on the daemon, the value is never shown again›",
        "[<plus>Header]",
        "Export off‹Nothing leaves this instance› [off <play>Test]‹Turn the export on and save first›",
      ],
      [
        "Prometheus /metrics",
        "Expose /metrics‹Same metrics as OTLP, no traces; anyone who reaches this instance reads it⏎Source: built-in default (off).›",
        "http://localhost:5272/metrics‹http://localhost:5272/metrics› [ Expose /metrics]‹Expose /metrics›",
      ],
      [
        "Identity",
        "Include the Actor‹Who launched, who answered: adds the person's identifier to the traces and the run metrics⏎Source: built-in default (off).›",
        "[ Include the Actor]‹Include the Actor›",
      ],
      [
        "What is sent",
        "read-only",
        "Every measure service.name",
        "Run and node metrics‹The repository is its remote URL without credentials, or its folder name; never a local path› pdo.pipeline",
        "Traces only‹Run and node ids go on the traces, never on the metrics› pdo.run_id",
        "With the Actoroff‹Never sent unless you include the Actor› pdo.actor",
        "Metrics pdo.runs",
        "Traces run",
      ],
    ]);
  });

  it("exports to a collector with headers never read back, and refuses what the daemon could not use", async () => {
    daemon.state.headers = ["Authorization", "X-Team"];
    await open("telemetry");
    const save = async () => {
      await click("settings-save");
      return [daemon.sent(), look("settings-footer")];
    };
    const headers = () => look("setting-row-telemetry-headers")!.slice(1);
    const steps: unknown[] = [headers()];
    expect(at("telemetry-header-value-0").getAttribute("type")).toBe("password");
    const before = row("telemetry-otlp");
    await flip("telemetry-otlp");
    // The switch follows the hand before the Save.
    expect([before, row("telemetry-otlp")]).toEqual(["[ Export over OTLP]", "[on Export over OTLP]"]);
    for (const endpoint of ["otel.example.org:4318", "ftp://otel.example.org", "http://"]) {
      await type("setting-telemetry-endpoint", endpoint);
      steps.push([endpoint, await save()]);
    }
    await type("setting-telemetry-endpoint", " https://otel.example.org:4318 ");
    await click("telemetry-header-add");
    steps.push(["an empty header is no change", marks()]);
    await type("telemetry-header-value-2", "s3cret");
    steps.push(["no name", await save()]);
    await type("telemetry-header-name-2", "X Key");
    steps.push(["a space", await save()]);
    await type("telemetry-header-name-2", " X-Key ");
    await type("telemetry-header-value-2", "");
    steps.push(["no value", await save()]);
    await type("telemetry-header-value-2", "s3cret");
    await click("telemetry-header-remove-1");
    expect([...document.querySelectorAll(".set-row[data-dirty=true] .set-row__name")].map((name) => name.textContent)).toEqual(["Export over OTLP", "Collector endpoint", "Headers"]);
    steps.push(marks(), await save(), headers());
    await type("telemetry-header-value-0", "again");
    steps.push(await save());
    expect(steps).toEqual([
      [
        "{Header name: Authorization} {Header value: (•••••••• set)} [<x> Remove header Authorization]",
        "{Header name: X-Team} {Header value: (•••••••• set)} [<x> Remove header X-Team]",
        "[<plus>Header]",
      ],
      [
        "otel.example.org:4318",
        [
          [],
          [
            "2 unsaved <circle-x>The collector endpoint must be an http:// or https:// address.‹The collector endpoint must be an http:// or https:// address.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›",
          ],
        ],
      ],
      [
        "ftp://otel.example.org",
        [
          [],
          [
            "2 unsaved <circle-x>The collector endpoint must be an http:// or https:// address.‹The collector endpoint must be an http:// or https:// address.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›",
          ],
        ],
      ],
      [
        "http://",
        [
          [],
          [
            "2 unsaved <circle-x>The collector endpoint must be an http:// or https:// address.‹The collector endpoint must be an http:// or https:// address.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›",
          ],
        ],
      ],
      ["an empty header is no change", ["category telemetry", "section otlp-export"]],
      [
        "no name",
        [[], ["3 unsaved <circle-x>`(empty)` is not a valid header name.‹`(empty)` is not a valid header name.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"]],
      ],
      [
        "a space",
        [[], ["3 unsaved <circle-x>`X Key` is not a valid header name.‹`X Key` is not a valid header name.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"]],
      ],
      ["no value", [[], ["3 unsaved <circle-x>The header `X-Key` needs a value.‹The header `X-Key` needs a value.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"]]],
      ["category telemetry", "section otlp-export"],
      [
        [
          "PUT /settings {\"telemetry_otlp\":true,\"telemetry_otlp_endpoint\":\"https://otel.example.org:4318\",\"telemetry_otlp_headers\":[{\"name\":\"Authorization\",\"value\":null},{\"name\":\"X-Key\",\"value\":\"s3cret\"}]}",
        ],
        ["Saved [off SaveCtrl S]‹Save (Ctrl+S)›"],
      ],
      [
        "{Header name: Authorization} {Header value: (•••••••• set)} [<x> Remove header Authorization]",
        "{Header name: X-Key} {Header value: (•••••••• set)} [<x> Remove header X-Key]",
        "[<plus>Header]",
      ],
      [
        ["PUT /settings {\"telemetry_otlp_headers\":[{\"name\":\"Authorization\",\"value\":\"again\"},{\"name\":\"X-Key\",\"value\":null}]}"],
        ["Saved [off SaveCtrl S]‹Save (Ctrl+S)›"],
      ],
    ]);
  });

  it("says how the last export went, and sends one on demand", async () => {
    await open("telemetry");
    // An address given up leaves the field as it is stored.
    await type("setting-telemetry-endpoint", "https://otel.example.org");
    await click("settings-discard");
    expect(at("setting-telemetry-endpoint")).toHaveValue("");
    const line = () => look("telemetry-export-status");
    const steps: unknown[] = [];
    daemon.state.telemetry = { ...daemon.state.telemetry, exporting: true };
    await settle(5000);
    steps.push(line());
    daemon.state.telemetry = { ...daemon.state.telemetry, last_export: { ok: true, at: "2026-01-02T09:58:00Z", detail: "HTTP 200" } as never };
    await settle(5000);
    steps.push([line(), at("telemetry-export-status").dataset.st]);
    const test = held({ ...daemon.state.telemetry, last_export: { ok: false, at: "2026-01-02T10:00:10Z", detail: "connection refused" } });
    daemon.on("POST /telemetry/test-export", test.answer);
    await click("telemetry-test-export");
    steps.push(line());
    test.release();
    await settle();
    steps.push([line(), at("telemetry-export-status").dataset.st]);
    daemon.on("POST /telemetry/test-export", refuse("no collector is set"));
    await click("telemetry-test-export");
    steps.push([look("telemetry-test-error"), look("telemetry-test-export"), daemon.sent()]);
    expect(steps).toEqual([
      ["No export yet‹No export yet› every 30 s [<play>Test]‹Send a test export›"],
      [["Last export 2 min ago · HTTP 200‹Last export 2 min ago · HTTP 200› every 30 s [<play>Test]‹Send a test export›"], "done"],
      ["Last export 2 min ago · HTTP 200‹Last export 2 min ago · HTTP 200› every 30 s [off <play>Sending…]‹Send a test export›"],
      [["Last export just now · connection refused‹Last export just now · connection refused› every 30 s [<play>Test]‹Send a test export›"], "failed"],
      [["no collector is set‹no collector is set›"], ["[<play>Test]‹Send a test export›"], ["POST /telemetry/test-export", "POST /telemetry/test-export"]],
    ]);
  });

  it("reads its status again shortly after a save", async () => {
    await open("telemetry");
    await flip("telemetry-otlp");
    daemon.sent();
    await click("settings-save");
    daemon.state.telemetry = { ...daemon.state.telemetry, exporting: true };
    const before = look("telemetry-export-status");
    await settle(400);
    expect([before, look("telemetry-export-status")]).toEqual([
      ["Export off‹Nothing leaves this instance› [off <play>Test]‹Turn the export on and save first›"],
      ["No export yet‹No export yet› every 30 s [<play>Test]‹Send a test export›"],
    ]);
  });

  it("may be read on /metrics, at the public address", async () => {
    daemon.state.knobs.public_url.stored = "https://pdo.example.org";
    const app = await open("telemetry");
    await flip("telemetry-prometheus");
    expect(document.querySelector(".set-row[data-dirty=true] .set-row__name")!.textContent).toBe("Expose /metrics");
    expect([look("telemetry-metrics-url"), marks()]).toEqual([["https://pdo.example.org/metrics‹https://pdo.example.org/metrics›"], ["category telemetry", "section prometheus-metrics"]]);
    await click("settings-save");
    expect(daemon.sent()).toEqual(["PUT /settings {\"telemetry_prometheus\":true}"]);
    // The form opens on what is stored, and off is a value to store too.
    app.unmount();
    daemon.state.knobs.telemetry_include_actor.stored = true;
    await open("telemetry");
    const stored = [row("telemetry-prometheus"), row("telemetry-include-actor"), marks()];
    await flip("telemetry-prometheus");
    await flip("telemetry-include-actor");
    await click("settings-save");
    expect([stored, daemon.sent()]).toEqual([
      ["https://pdo.example.org/metrics [on Expose /metrics]", "[on Include the Actor]", []],
      [`PUT /settings {"telemetry_prometheus":false,"telemetry_include_actor":false}`],
    ]);
  });

  it("names the person only once the law has been read, and says so in what is sent", async () => {
    await open("telemetry");
    const sent = () => look("telemetry-what-is-sent")!.filter((l) => l.startsWith("With the Actor"));
    const before = [shown("telemetry-actor-warning"), sent()];
    await flip("telemetry-include-actor");
    expect([before, look("telemetry-actor-warning"), daemon.sent()]).toEqual([
      [false, ["With the Actoroff‹Never sent unless you include the Actor› pdo.actor"]],
      [
        "<shield-alert> Records each person's activity local law · inform · consult‹Before you switch it on, check the law where you work: measuring each person's activity is employee monitoring in many countries. It usually requires informing the people concerned beforehand, consulting their representatives, and a data-protection basis (the GDPR in the EU) entered in your record of processing. In France: Code du travail, art. L1222-4 (information) and art. L2312-38 (CSE). This instance cannot meet these obligations for you.›",
      ],
      [],
    ]);
    daemon.state.telemetry = { ...daemon.state.telemetry, include_actor: true };
    await click("settings-save");
    await settle(400);
    expect([daemon.sent(), sent(), shown("telemetry-actor-warning")]).toEqual([["PUT /settings {\"telemetry_include_actor\":true}"], ["With the Actoron‹Sent: Include the Actor is on› pdo.actor"], true]);
    await flip("telemetry-include-actor");
    expect(shown("telemetry-actor-warning")).toBe(false);
  });

  it("does not let everyone send a test export", async () => {
    daemon.state.denied["instance_settings test_telemetry_export"] = "Ask an administrator.";
    daemon.state.telemetry = { ...daemon.state.telemetry, exporting: true };
    await open("telemetry");
    expect(await why("telemetry-test-export")).toEqual("Ask an administrator.");
    await click("telemetry-test-export");
    expect(daemon.sent()).toEqual([]);
  });
});

describe("the version and its update", () => {
  const body = () => section("version-update");
  const rows = () => look("setting-version-update");
  const NEWER = { latest_version: "1.60.0", newer_available: true, checked_at: "2026-01-02T08:00:00Z", can_apply: true };
  const told: unknown[] = [];
  beforeEach(() => {
    told.length = 0;
    window.addEventListener(UPDATE_STATUS_CHANGED, tell);
  });
  afterEach(() => window.removeEventListener(UPDATE_STATUS_CHANGED, tell));
  const tell = (event: Event) => void told.push((event as CustomEvent).detail.latest_version);

  it("says what is installed, what is the latest and how it was found, whatever the source and the method", async () => {
    const wait = held(null);
    daemon.on("GET /update", () => wait.answer().then(() => daemon.state.update));
    const app = await openSettings();
    const reading = body();
    wait.release();
    await settle();
    expect([reading, body()]).toEqual([
      ["Version & update", "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <refresh-cw> Check now]", "<loader-circle> Loading"],
      [
        "Version & update",
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
        "Update check‹At start, every 6 h and on demand; off, no request ever leaves the daemon›",
        "[on Update check]‹Update check›",
        "<zap: Saved at once>‹Saved at once›",
        "Installed <icon> PDO 1.58.1 up to date",
        "Latest v1.58.1 [What's new]‹The changelog of this build›",
        "Checked — · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
    ]);
    app.unmount();
    const said: unknown[] = [];
    const base = daemon.state.update;
    for (const over of [
      NEWER,
      { checked_at: "2026-01-02T09:59:30Z", source_page_url: "https://releases.example.org" },
      { latest_version: null, reason: "the source did not answer (503)", checked_at: "2026-01-01T10:00:00Z", last_error: "503" },
      { ...NEWER, can_apply: false, install_method: "unknown", supervision: "none", apply_blocked_reason: "the install method was not detected" },
      { ...NEWER, can_apply: false, manual_command: null, apply_blocked_reason: "this build declares no update command" },
      { latest_version: null, source: null, source_url: null, reason: "this build has no release source" },
      { check_enabled: false, latest_version: null, reason: "the update check is off" },
      { ...NEWER, can_apply: false, active_runs: 2, apply_blocked_reason: "an update is running (upd-1)" },
      { channel_name: "Acme", core_version: "1.58.0" },
    ]) {
      daemon.state.update = { ...base, ...over } as never;
      const { unmount } = await openSettings();
      said.push([body()![1], ...rows()!]);
      // Amber: something is waiting.
      expect(at("setting-version-latest").querySelector(".text-st-await")?.textContent ?? null).toBe(over === NEWER || over.latest_version === "1.60.0" ? "v1.60.0" : null);
      unmount();
    }
    expect(said).toEqual([
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [<download>Update to v1.60.0]‹Update to v1.60.0› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest v1.60.0 [What's new]‹What changed since your version›",
        "Checked 2 h ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1 up to date",
        "Latest v1.58.1 [What's new]‹The changelog of this build›",
        "Checked just now · GitHub Releases‹https://releases.example.org›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest — the source did not answer (503)‹the source did not answer (503)› [What's new]‹The changelog of this build›",
        "Checked 1 d ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v1.60.0]‹the install method was not detected› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest v1.60.0 [What's new]‹What changed since your version›",
        "Checked 2 h ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Unknown · manual (no service)",
        "Command brew upgrade pdo‹Install method not detected: no update from here; to update, run›",
        "<triangle-alert> the install method was not detected‹the install method was not detected›",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v1.60.0]‹this build declares no update command› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest v1.60.0 [What's new]‹What changed since your version›",
        "Checked 2 h ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command none‹PDO declares no update command: update it the way it was installed›",
        "<triangle-alert> this build declares no update command‹this build declares no update command›",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [off <refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest — this build has no release source‹this build has no release source› [What's new]‹The changelog of this build›",
        "Checked —",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [off <refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest — the update check is off‹the update check is off› [What's new]‹The changelog of this build›",
        "Checked — · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v1.60.0]‹an update is running (upd-1)› [<refresh-cw> Check now]",
        "Installed <icon> PDO 1.58.1",
        "Latest v1.60.0 [What's new]‹What changed since your version›",
        "Checked 2 h ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
      [
        "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update]‹No newer version is known: nothing to update.› [<refresh-cw> Check now]",
        "Installed Acme 1.58.1 (core PDO 1.58.0)‹Acme 1.58.1 (core PDO 1.58.0)› up to date",
        "Latest v1.58.1 [What's new]‹The changelog of this build›",
        "Checked — · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
      ],
    ]);
  });

  it("starts an update or opens the changelog once Settings is closed", async () => {
    daemon.state.update = { ...daemon.state.update, ...NEWER } as never;
    const app = await openSettings();
    await click("setting-version-update-button");
    const first = app.asked();
    await click("setting-version-whats-new");
    expect([first, app.asked()]).toEqual([["closed", "update"], ["closed", "open the changelog"]]);
    // With an unsaved change, the person is asked first.
    await type("setting-session-cap", "7");
    await click("setting-version-whats-new");
    expect([app.asked(), look("settings-confirm-close")]).toEqual([
      [],
      [
        "Close settings?‹Close settings?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "1 unsaved change",
        "General › Runtime limits",
        "[Keep editing] [Discard] [Save & close]",
      ],
    ]);
    await click("settings-confirm-keep");
    expect(app.asked()).toEqual(["stays open"]);
    await click("setting-version-update-button");
    await click("settings-confirm-discard");
    expect([app.asked(), daemon.sent()]).toEqual([["closed", "update"], []]);
  });

  it("tells the last attempt, and opens its log", async () => {
    const attempt = { attempt_id: "upd-7", status: "failed", from_version: "1.58.1", method: "homebrew", started_at: "2026-01-02T09:00:00Z", reason: "brew exited with 1", log_path: "/home/me/.pdo/updates/upd-7.log" };
    const base = daemon.state.update;
    const seenOf: unknown[] = [];
    for (const over of [{}, { status: "succeeded", reason: null }, { status: "running", reason: null }, { reason: null, exit_code: 3 }, { rolled_back: true, exit_code: 3, reason: "1.60.0 did not answer within 90 s. PDO went back to 1.58.1." }]) {
      daemon.state.update = { ...base, ...NEWER, last_attempt: { ...attempt, ...over } } as never;
      const { unmount } = await openSettings();
      seenOf.push([look("setting-version-last-attempt"), look("setting-version-update-button")]);
      unmount();
    }
    expect(seenOf).toEqual([
      [
        ["Last update <circle-x> failed 1 h ago · brew exited with 1‹brew exited with 1› [View log]‹/home/me/.pdo/updates/upd-7.log›"],
        ["[<download>Update to v1.60.0]‹Update to v1.60.0›"],
      ],
      [
        ["Last update <circle-check> succeeded 1 h ago · from v1.58.1 · Homebrew [View log]‹/home/me/.pdo/updates/upd-7.log›"],
        ["[<download>Update to v1.60.0]‹Update to v1.60.0›"],
      ],
      [
        ["Last update <circle-question-mark> running 1 h ago · from v1.58.1 · Homebrew [View log]‹/home/me/.pdo/updates/upd-7.log›"],
        ["[<download>Update to v1.60.0]‹Update to v1.60.0›"],
      ],
      [
        ["Last update <circle-x> failed (exit 3) 1 h ago · from v1.58.1 · Homebrew [View log]‹/home/me/.pdo/updates/upd-7.log›"],
        ["[<download>Update to v1.60.0]‹Update to v1.60.0›"],
      ],
      [
        [
          "Last update <circle-x> rolled back 1 h ago · did not answer within 90 s‹1.60.0 did not answer within 90 s. PDO went back to 1.58.1.› [View log]‹/home/me/.pdo/updates/upd-7.log›",
        ],
        ["[<download>Update to v1.60.0]‹Update to v1.60.0›"],
      ],
    ]);
    daemon.on("GET /update/attempts/upd-7/log", refuse("the log is gone", 404));
    await openSettings();
    const log = () => at("setting-version-attempt-log").textContent;
    const wait = held(new Response("==> Upgrading pdo\n==> Error 1"));
    await click("setting-version-attempt-log-toggle");
    const steps: unknown[] = [log(), look("setting-version-attempt-log-toggle")];
    await click("setting-version-attempt-log-toggle");
    steps.push(shown("setting-version-attempt-log"));
    daemon.on("GET /update/attempts/upd-7/log", wait.answer);
    await click("setting-version-attempt-log-toggle");
    steps.push(log());
    wait.release();
    await settle();
    steps.push(log());
    expect(steps).toEqual([
      "Could not load the log: GET /update/attempts/upd-7/log failed: 404",
      ["[Hide log]‹/home/me/.pdo/updates/upd-7.log›"],
      false,
      "Loading…",
      "==> Upgrading pdo\n==> Error 1",
    ]);
  });

  it("copies the command", async () => {
    const copied: string[] = [];
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText: async (text: string) => void copied.push(text) } }));
    await openSettings();
    await click("setting-version-copy-command");
    const during = look("setting-version-copy-command");
    await settle(1500);
    expect([copied, during, look("setting-version-copy-command")]).toEqual([["brew upgrade pdo"], ["[<check> Copied]"], ["[<copy> Copy command]"]]);
  });

  it("checks now, for every part of the page that shows it; a failure keeps what was known", async () => {
    await openSettings();
    const button = () => [look("setting-version-check-now"), at("setting-version-check-now").className.includes("animate-spin")];
    const check = held({ ...daemon.state.update, ...NEWER });
    daemon.on("POST /update/check", check.answer);
    await click("setting-version-check-now");
    const during = button();
    check.release();
    await settle();
    expect([during, button(), rows()!.slice(1, 3), [...told]]).toEqual([
      [["[off <refresh-cw> Checking…]"], true],
      [["[<refresh-cw> Check now]"], false],
      ["Latest v1.60.0 [What's new]‹What changed since your version›", "Checked 2 h ago · GitHub Releases‹https://releases.example.org/latest›"],
      ["1.60.0"],
    ]);
    daemon.on("POST /update/check", refuse("the source did not answer", 502));
    daemon.state.update = { ...daemon.state.update, ...NEWER, checked_at: "2026-01-02T09:59:00Z" } as never;
    await click("setting-version-check-now");
    expect([rows(), daemon.sent()]).toEqual([
      [
        "Installed <icon> PDO 1.58.1",
        "Latest v1.60.0 [What's new]‹What changed since your version›",
        "Checked 1 min ago · GitHub Releases‹https://releases.example.org/latest›",
        "Method Homebrew · systemd service",
        "Command brew upgrade pdo‹The Update button runs exactly this, detached from the daemon› [<copy> Copy command]",
        "Check failed the source did not answer‹the source did not answer›",
      ],
      ["POST /update/check", "POST /update/check"],
    ]);
    // The badge of the app checked.
    act(() => announceUpdateStatus({ ...daemon.state.update, latest_version: "1.61.0" }));
    expect(rows()![1]).toEqual("Latest v1.61.0 [What's new]‹What changed since your version›");
  });

  it("turns the check off and on at once, without the form", async () => {
    await openSettings();
    const steps: unknown[] = [];
    daemon.state.update = { ...daemon.state.update, check_enabled: false, latest_version: null, reason: "the update check is off" } as never;
    await flip("update-check");
    // The badge of the app is told.
    steps.push([daemon.sent(), row("update-check"), rows()![1], look("setting-version-check-now"), footer(), marks(), told.splice(0)]);
    daemon.state.update = { ...daemon.state.update, check_enabled: true, reason: null } as never;
    await flip("update-check");
    steps.push([daemon.sent(), rows()![1]]);
    daemon.state.update = { ...daemon.state.update, latest_version: "1.58.1" } as never;
    await settle(1500);
    steps.push(rows()![1]);
    const write = held(null);
    daemon.on("PUT /settings", () => write.answer().then(() => refuse("the store is busy", 500)));
    await flip("update-check");
    steps.push(row("update-check"));
    write.release();
    await settle();
    steps.push([rows()!.at(-1), row("update-check"), toasts()]);
    expect(steps).toEqual([
      [
        ["PUT /settings {\"update_check\":false}"],
        "[ Update check]",
        "Latest — the update check is off‹the update check is off› [What's new]‹The changelog of this build›",
        ["[off <refresh-cw> Check now]"],
        null,
        [],
        [null],
      ],
      [
        ["PUT /settings {\"update_check\":true}"],
        "Latest — Not checked yet since re-enabling.‹Not checked yet since re-enabling.› [What's new]‹The changelog of this build›",
      ],
      "Latest v1.58.1 [What's new]‹The changelog of this build›",
      "[off on Update check]",
      ["Check failed the store is busy‹the store is busy›", "[on Update check]", ["error: Saving settings failed: the store is busy"]],
    ]);
  });

  it("is only read by a person who may not touch it, and does not need the settings of the instance", async () => {
    Object.assign(daemon.state.denied, { "update apply": "Ask an administrator.", "update check": "You may not check.", "instance_settings update": "You may not change the instance." });
    daemon.state.update = { ...daemon.state.update, ...NEWER } as never;
    daemon.on("GET /settings", refuse("no", 500));
    const app = await openSettings();
    await settle(100);
    expect([body()![1], rows()!.length, await why("setting-version-update-button"), await why("setting-version-check-now"), row("update-check"), help("update-check")]).toEqual([
      "<zap: Saved at once>‹Saved at once› <icon> by Acogni [off <download>Update to v1.60.0] [off <refresh-cw> Check now]",
      5,
      "Ask an administrator.",
      "Check nowYou may not check.",
      "[off on Update check]",
      "You may not change the instance.",
    ]);
    await click("setting-version-update-button");
    await click("setting-version-check-now");
    expect([app.asked(), daemon.sent()]).toEqual([[], []]);
  });
});

describe("the disk", () => {
  const GB = 1024 ** 3;
  const run = (id: string, gb: number, over: object = {}) => ({ run_id: `20261201-155306-${id}`, pipeline_name: "implement", status: "completed", effective_repo: "/repos/shop", footprint_bytes: gb * GB, build_cache_bytes: 0, ...over });
  const fs = (mount: string, used_pct: number, level: string) => ({ mount, total_bytes: 300 * GB, available_bytes: 140 * GB, used_pct, level });

  it("shows the level to everyone, the figures to an administrator", async () => {
    const wait = held(null);
    daemon.on("GET /disk/health", () => wait.answer().then(() => daemon.state.disk));
    await open("system");
    const reading = section("disk");
    wait.release();
    await settle();
    const alone = section("disk");
    daemon.state.disk = {
      ...daemon.state.disk,
      level: "critical",
      measured_at: "2026-01-02T09:58:00Z",
      filesystems: [fs("/home", 94.2, "critical"), fs("/var", 82, "warn"), fs("/srv", 52.4, "ok")],
      runs: [run("small", 1), run("big", 50, { build_cache_bytes: 48 * GB }), run("live", 3, { status: "running" }), run("r4", 2), run("r5", 4), run("r6", 5), run("r7", 6)],
      runners: [
        { runner: "gpu", level: "warn", lost: false, age_secs: 42, filesystems: [fs("/data", 81, "warn")], runs: [run("gpu1", 3)] },
        // The Runner inside the daemon is on the disk read above.
        { runner: "here", embedded: true, level: "critical", lost: false, age_secs: 0, filesystems: [fs("/home", 94.2, "critical")], runs: [run("big", 50)] },
        { runner: "mac", level: "ok", lost: false, age_secs: 180, filesystems: [], runs: [] },
        { runner: "old", level: "ok", lost: true, age_secs: 7300, filesystems: [], runs: [] },
        { runner: "new", level: "ok", lost: false, age_secs: null, filesystems: [], runs: [] },
        { runner: "gone", level: "ok", lost: true, age_secs: null, filesystems: [], runs: [] },
      ],
    } as never;
    await settle(120_000);
    const gauges = [...document.querySelectorAll<HTMLElement>("[data-testid*=gauge]")].map((g) => `${g.dataset.testid} ${g.style.width} ${g.style.background} ${["aria-valuenow", "aria-label"].map((a) => g.closest("[role=meter]")!.getAttribute(a)).join(" ")}`);
    // `section` parts two elements by a space of its own: this one is the page's.
    expect(at("setting-disk-run-20261201-155306-small").textContent).toContain("6-small · implement");
    expect([reading, alone, section("disk"), gauges]).toEqual([
      ["Disk", "read-only", "Level Reading…"],
      ["Disk", "read-only", "Level <circle-check: Healthy> Healthy", "Figures Shown to administrators only"],
      [
        "Disk",
        "read-only",
        "Level <circle-x: Critical> Critical",
        "/home 140 GB free of 300 GB · 94 % used‹140 GB free of 300 GB · 94 % used›",
        "/var 140 GB free of 300 GB · 82 % used‹140 GB free of 300 GB · 82 % used›",
        "/srv 140 GB free of 300 GB · 52 % used‹140 GB free of 300 GB · 52 % used›",
        "Thresholds warning at 80 % · critical at 90 %",
        "Runs measured 4 min ago",
        "Largest runs <circle-check: Completed> shop 6-small · implement 1.0 GB‹shop 20261201-155306-small · implement · 1.0 GB›",
        "<circle-check: Completed> shop 306-big · implement · 48 GB build caches 50 GB‹shop 20261201-155306-big · implement · 48 GB build caches · 50 GB›",
        "<loader-circle: Running> shop 06-live · implement 3.0 GB‹shop 20261201-155306-live · implement · 3.0 GB›",
        "Runner gpu <circle-question-mark: Warning> Warning · reported 42 s ago‹reported 42 s ago›",
        "/data 140 GB free of 300 GB · 81 % used‹140 GB free of 300 GB · 81 % used›",
        "Largest runs <circle-check: Completed> shop 06-gpu1 · implement 3.0 GB‹shop 20261201-155306-gpu1 · implement · 3.0 GB›",
        "Runner mac <circle-check: Healthy> Healthy · reported 3 min ago‹reported 3 min ago›",
        "Runner old <circle-check: Healthy> Healthy · lost, last reported 2 h ago‹lost, last reported 2 h ago›",
        "Runner new <circle-check: Healthy> Healthy · no disk report yet‹no disk report yet›",
        "Runner gone <circle-check: Healthy> Healthy · lost, no disk report‹lost, no disk report›",
        "Every run Caches are purged when a run ends. pdo disk lists every run.‹Caches are purged when a run ends. pdo disk lists every run.›",
      ],
      [
        "setting-disk-gauge-/home 94.2% var(--color-st-failed) 94.2 Disk used on /home",
        "setting-disk-gauge-/var 82% var(--color-st-await) 82 Disk used on /var",
        "setting-disk-gauge-/srv 52.4% var(--text-3) 52.4 Disk used on /srv",
        "setting-disk-runner-gauge-gpu-/data 81% var(--color-st-await) 81 Disk used on /data",
      ],
    ]);
  });
});

describe("the diagnostics", () => {
  it("lead to a bug report and to the prices, and say what the daemon read", async () => {
    const app = await open("diagnostics");
    const empty = ["bug-report", "price-table"].map(section);
    await click([...at("settings-section-body-bug-report").querySelectorAll("button")].at(-1)!);
    expect(useBugReport.getState().opened).toEqual({ runId: null, pipeline: null });
    useBugReport.setState(useBugReport.getInitialState());
    await click("settings-open-stats-pricing");
    const asked = app.asked();
    app.unmount();
    daemon.state.prices = { ...daemon.state.prices, manual_path: null, manual_keys: ["opus", "glm-5"], fetched_rows: 1, fetched_at: "2026-01-01T00:00:00Z", source: "litellm", reason: "models.yaml: line 3 is not a price" };
    const without = await open("diagnostics", { onOpenStats: undefined });
    expect(at("setting-price-table-manual-path").querySelector<HTMLElement>(".set-kv__v")!.title).toBe("opus, glm-5");
    expect([empty, asked, section("price-table")]).toEqual([
      [
        ["Bug report", "Report a bug‹Opens a prefilled issue on the public tracker, with the selected run and pipeline›", "[<bug>Report a bug…]"],
        [
          "Price table",
          "read-only [<external-link> Stats › Cost › Pricing details]",
          "Manual overrides /home/me/.pdo/prices/models.yaml‹Wins over the other tiers›",
          "Fetched table /home/me/.pdo/prices/fetched.json 0 models",
          "Last sync Never‹Only the built-in prices apply›",
        ],
      ],
      ["open Stats {\"tab\":\"cost\",\"pricingOpen\":true}"],
      [
        "Price table",
        "read-only [off <external-link> Stats › Cost › Pricing details]",
        "Manual overrides — (HOME unset) 2 models‹opus, glm-5›",
        "Fetched table /home/me/.pdo/prices/fetched.json 1 model",
        "Last sync 2026-01-01T00:00:00Z · litellm",
        "Refused models.yaml: line 3 is not a price‹models.yaml: line 3 is not a price›",
      ],
    ]);
    // One price set by hand is said like two.
    without.unmount();
    daemon.state.prices = { ...daemon.state.prices, manual_keys: ["opus"] };
    await open("diagnostics");
    expect(section("price-table")!.find((l) => l.startsWith("Manual"))).toBe("Manual overrides — (HOME unset) 1 model‹opus›");
  });

  it("list the harnesses, installed or not, refused or silent, and probe one again", async () => {
    Object.assign(daemon.state.harnesses, {
      path: null,
      reason: "descriptors.yaml: line 9",
      rejected: [{ name: "bad", why: "no command" }],
      harnesses: [
        { name: "claude", source: "builtin", installed: true, models: ["opus"], efforts: [], has_effort: true, version: "2.4.1", probed_at: "2026-01-01T10:00:00Z" },
        { name: "opencode", source: "builtin", installed: true, models: [], efforts: [], has_effort: false, version: null },
        { name: "copilot", source: "builtin", installed: false, models: [], efforts: [], has_effort: true, version: null },
      ],
    });
    await open("diagnostics");
    /** The row, and the tone of its probe. */
    const line = () => [look("setting-harness-row-claude"), (document.querySelector("[data-testid=setting-harness-probed-claude], [data-testid=setting-harness-failed-claude]") as HTMLElement | null)?.className];
    const steps: unknown[] = [section("harness-descriptors")];
    expect([at("setting-harness-failed-opencode").className, at("setting-harness-descriptor-rejected-bad").querySelectorAll(".set-bad").length]).toEqual(["set-bad", 2]);
    const probe = held(null);
    daemon.on("POST /settings/harnesses/claude/refresh", probe.answer);
    await click("setting-harness-refresh-claude");
    // The others can be probed meanwhile.
    steps.push([...line(), look("setting-harness-row-opencode")]);
    Object.assign(daemon.state.harnesses.harnesses![0], { models: ["opus", "sonnet"], probed_at: "2026-01-02T10:00:00Z" });
    probe.release();
    await settle();
    steps.push(line());
    daemon.on("POST /settings/harnesses/claude/refresh", refuse("claude: exited with 1", 502));
    await click("setting-harness-refresh-claude");
    steps.push(line());
    expect(steps).toEqual([
      [
        "Harness descriptors",
        "read-only",
        "Descriptor file — (HOME unset)",
        "Harness Version Models Probed",
        "<check: loaded> claude 2.4.1 1 model probed 1 d ago [<refresh-cw> Refresh models]",
        "<circle-x: failed> opencode — no model listed probe failed [<refresh-cw> Refresh models]",
        "copilot not installed [off <refresh-cw> Refresh models]",
        "<circle-x: refused> bad refused: no command‹no command›",
        "Refused descriptors.yaml: line 9‹descriptors.yaml: line 9›",
      ],
      [["<check: loaded> claude 2.4.1 1 model probed 1 d ago [off <refresh-cw> Probing…]"], "set-faint", ["<circle-x: failed> opencode — no model listed probe failed [<refresh-cw> Refresh models]"]],
      [["<check: loaded> claude 2.4.1 2 models probed just now [<refresh-cw> Refresh models]"], "set-ok"],
      [["<circle-x: failed> claude 2.4.1 2 models claude: exited with 1‹claude: exited with 1› [<refresh-cw> Refresh models]"], "set-bad"],
    ]);
  });

  it("name the harnesses an older daemon only names", async () => {
    daemon.state.harnesses = { ...daemon.state.harnesses, harnesses: undefined, rejected: undefined } as never;
    await open("diagnostics");
    expect(section("harness-descriptors")).toEqual([
      "Harness descriptors",
      "read-only",
      "Descriptor file /home/me/.pdo/harnesses/descriptors.yaml",
      "Harness Version Models Probed",
      "<check: loaded> claude — no model listed not probed [<refresh-cw> Refresh models]",
      "<check: loaded> opencode — no model listed not probed [<refresh-cw> Refresh models]",
    ]);
  });

  it("do not let everyone probe a harness", async () => {
    daemon.state.denied["instance_settings refresh_catalogue"] = "Ask an administrator.";
    await open("diagnostics");
    expect(await why("setting-harness-refresh-claude")).toEqual("Refresh modelsAsk an administrator.");
    await click("setting-harness-refresh-claude");
    expect(daemon.sent()).toEqual([]);
  });
});

describe("the alerts of this browser", () => {
  let notified: string[];
  let answer: NotificationPermission;
  class Browser {
    static permission: NotificationPermission = "default";
    static requestPermission = async () => (Browser.permission = answer);
    constructor(title: string, options: NotificationOptions) {
      notified.push(`${title} | ${options.body}`);
    }
  }
  beforeEach(() => {
    notified = [];
    Browser.permission = "default";
    vi.stubGlobal("Notification", Browser);
    initWaitingAlertSettings();
  });
  afterEach(disposeWaitingAlertSettings);
  const kept = () => JSON.parse(localStorage.getItem("pdo.ui.waitingAlerts") ?? "null");
  const line = () => row("browser-notification");
  const projects = [{ id: "p1", name: "Shop" }, { id: "p2", name: "Bank" }].map((p) => ({ members: [], ...p })) as unknown as Project[];
  const offered = (some: Project[]) => ({ projects: some, runs: [], onChanged: () => {} });

  it("ask the browser once, then notify; a refusal leaves the sound", async () => {
    await open("notifications");
    const steps: unknown[] = [line(), await why("setting-browser-notification-test"), await why("setting-sound-test")];
    let decide!: () => void;
    Browser.requestPermission = () => new Promise((resolve) => (decide = () => resolve((Browser.permission = answer))));
    answer = "granted";
    await flip("browser-notification");
    steps.push(line());
    act(() => decide());
    await settle();
    steps.push([line(), kept()]);
    await click("setting-browser-notification-test");
    steps.push(notified);
    await flip("browser-notification");
    steps.push([line(), kept()]);
    Browser.permission = "default";
    act(() => void window.dispatchEvent(new Event("focus")));
    answer = "denied";
    await flip("browser-notification");
    act(() => decide());
    await settle();
    steps.push([line(), kept()]);
    await flip("sound");
    vi.mocked(playChime).mockClear();
    await click("setting-sound-test");
    steps.push([row("sound"), kept(), vi.mocked(playChime).mock.calls], section("waiting-alerts"));
    expect(steps).toEqual([
      "[ Browser notification] [off <send>Test] Asks your browser's permission",
      "Turn on the browser notification to test it",
      "Turn on the sound to test it",
      "[off Browser notification] [off <send>Test] Waiting for your browser's answer…",
      ["[on Browser notification] [<send>Test] Allowed by this browser.", { notification: true, sound: false, scope: "launched", projects: [] }],
      ["PDO · test notification | This is how PDO tells you a node is waiting for you."],
      ["[ Browser notification] [off <send>Test] Allowed by this browser.", { notification: false, sound: false, scope: "launched", projects: [] }],
      [
        "[off Browser notification] [off <send>Test] <triangle-alert>Blocked by this browser for this site. Allow notifications in the site settings, then come back: the switch unlocks on its own. Sound still works.",
        { notification: false, sound: false, scope: "launched", projects: [] },
      ],
      ["[on Sound] [<volume2>Test]", { notification: false, sound: true, scope: "launched", projects: [] }, [["rising"]]],
      [
        "Waiting alerts",
        "<monitor: This device, saved at once>‹This device, saved at once›",
        "Browser notification‹A system notification when a node of a Run in your scope starts waiting for you (a question, a completion to approve, a Run paused on an incident) and no PDO tab is in view. Clicking it opens the Run on the node.›",
        "[off Browser notification]‹Browser notification› [off <send>Test]",
        "<monitor: This device, saved at once>‹This device, saved at once›",
        "<triangle-alert>Blocked by this browser for this site. Allow notifications in the site settings, then come back: the switch unlocks on its own. Sound still works.‹Blocked by this browser for this site. Allow notifications in the site settings, then come back: the switch unlocks on its own. Sound still works.›",
        "Sound‹A short chime under the same conditions, a different one per reason. At most one every 10 seconds, however many nodes start waiting. Needs no permission.›",
        "[on Sound]‹Sound› [<volume2>Test]",
        "<monitor: This device, saved at once>‹This device, saved at once›",
        "Alert me for‹Which Runs may alert this browser. It only narrows what your rights let you see; a Run launched by another Run follows the Run at the top.›",
        "[on Runs I launched] [Projects] [All I can see]",
        "<monitor: This device, saved at once>‹This device, saved at once›",
      ],
    ]);
    expect(daemon.sent()).toEqual([]);
  });

  it("follow the permission, the address and the other tabs", async () => {
    Browser.permission = "granted";
    localStorage.setItem("pdo.ui.waitingAlerts", JSON.stringify({ notification: true, sound: false, scope: "all", projects: [] }));
    initWaitingAlertSettings();
    await open("notifications");
    const steps: unknown[] = [[line(), row("alert-scope")]];
    // Withdrawn in the browser while the page was behind another.
    Browser.permission = "denied";
    act(() => void window.dispatchEvent(new Event("focus")));
    steps.push([line(), kept().notification]);
    localStorage.setItem("pdo.ui.waitingAlerts", JSON.stringify({ notification: false, sound: true, scope: "launched", projects: [] }));
    act(() => void window.dispatchEvent(new StorageEvent("storage", { key: "pdo.ui.waitingAlerts" })));
    steps.push([row("sound"), row("alert-scope")]);
    vi.stubGlobal("isSecureContext", false);
    act(() => void window.dispatchEvent(new Event("focus")));
    steps.push(line());
    expect(steps).toEqual([
      ["[on Browser notification] [<send>Test] Allowed by this browser.", "[Runs I launched] [Projects] [on All I can see]"],
      [
        "[off Browser notification] [off <send>Test] <triangle-alert>Blocked by this browser for this site. Allow notifications in the site settings, then come back: the switch unlocks on its own. Sound still works.",
        false,
      ],
      ["[on Sound] [<volume2>Test]", "[on Runs I launched] [Projects] [All I can see]"],
      "[off Browser notification] [off <send>Test] <lock>Browsers only allow notifications on https or localhost. You opened PDO at http://localhost:3000. Sound still works.",
    ]);
  });

  it("cover the runs one launched, those of chosen projects, or all", async () => {
    const app = await open("notifications", { projects: offered(projects) });
    const scope = (label: string) => click([...at("setting-row-alert-scope").querySelectorAll("button")].find((b) => b.textContent === label)!);
    await scope("Projects");
    const steps: unknown[] = [[row("alert-scope"), row("alert-projects"), kept()]];
    const box = (n: number) => click(at("setting-alert-projects").querySelectorAll("[role=checkbox], input")[n]);
    await box(1);
    await box(0);
    await box(1);
    steps.push([row("alert-projects"), kept()]);
    await scope("All I can see");
    steps.push([shown("setting-row-alert-projects"), kept()]);
    await scope("Projects");
    await app.set({ projects: offered([]) });
    steps.push(row("alert-projects"));
    expect(steps).toEqual([
      ["[Runs I launched] [on Projects] [All I can see]", "{}Shop {}Bank", { notification: false, sound: false, scope: "projects", projects: [] }],
      ["{on }Shop {}Bank", { notification: false, sound: false, scope: "projects", projects: ["p1"] }],
      [false, { notification: false, sound: false, scope: "all", projects: ["p1"] }],
      "No Project you can see.",
    ]);
  });
});
