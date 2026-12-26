import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EditNodeData } from "../pipeline/components/EditNode";
import type { AgentChoice } from "../shared/generated/AgentChoice";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import type { RunListEntry } from "../shared/generated/RunListEntry";
import type { TriggerListEntry } from "../shared/generated/TriggerListEntry";
import { agentProfile, settingsDaemon } from "../test/settingsDaemon";
import * as agents from "./model/agentProfiles";
import { buildPatch, computeDirty, invalidAddress, isPublicUrl, isRunsRoot, seedFrom, type DraftValues } from "./model/draft";
import { exampleMountOrigin, isPagesDomain } from "./model/pagesDomain";
import { pipelinesListPreview } from "./model/pipelinesListPreview";
import * as names from "./model/profileNames";
import { canvasPreviewRows, recentRootRun, SAMPLE_CARDS } from "./model/runCanvasPreview";
import { mostRecentRun, runsListPreview } from "./model/runsListPreview";
import { previewRepoName, runsRootPreview } from "./model/runsRootPreview";
import type { InstanceSettings } from "./model/settings";
import { categoryOf, findCategory, type SettingsSectionId } from "./model/settingsCategories";
import { rollupDirty } from "./model/settingsFields";
import * as notes from "./model/sourceNotes";
import { triggersListPreview } from "./model/triggersListPreview";

/**
 * The pure rules of Settings, one table each: a row is `[what goes in, what comes out]`,
 * and the whole table is compared at once, so a broken rule prints every row it gets wrong.
 */
function table<I, O>(rule: (input: I) => O, rows: [I, O][]) {
  expect(rows.map(([input]) => [input, rule(input)])).toEqual(rows);
}

afterEach(() => vi.unstubAllGlobals());

describe("the draft of the instance form", () => {
  type Tiers = Record<string, { stored?: unknown; env?: unknown }>;
  type Edit = [stored: Tiers, typed: Partial<DraftValues>];
  let daemon: ReturnType<typeof settingsDaemon>;
  beforeEach(() => {
    daemon = settingsDaemon();
  });

  const loaded = (tiers: Tiers): InstanceSettings => {
    daemon = settingsDaemon();
    for (const [name, tier] of Object.entries(tiers)) Object.assign(daemon.state.knobs[name], tier);
    return daemon.settings();
  };
  /** What is marked as changed, then what Save sends (or the sentence it refuses with). */
  const saved = (settings: InstanceSettings, typed: Partial<DraftValues>) => {
    const values = { ...seedFrom(settings), ...typed };
    const dirty = computeDirty(values, settings);
    const built = buildPatch(values, settings, dirty);
    return [[...dirty].join(" "), "error" in built ? built.error : built.patch];
  };
  const edited = ([tiers, typed]: Edit) => saved(loaded(tiers), typed);

  it("sends only what changed, as the daemon stores it", () => {
    const none: Tiers = {};
    table(edited, [
      [[none, {}], ["", {}]],
      [[none, { capStr: "20", ttlStr: " 3600 " }], ["", {}]],
      [[none, { capStr: "4", ttlStr: "1", guardStr: "600", supportIdleStr: "1", attachmentsStr: "4096" }], [
        "session-cap reaper-ttl guard-timeout support-idle-timeout max-attachments-mb",
        { session_cap: 4, reaper_ttl_secs: 1, guard_timeout_secs: 600, support_idle_timeout_secs: 1, max_attachments_mb: 4096 },
      ]],
      [[none, { guardStr: "1", attachmentsStr: "1" }], ["guard-timeout max-attachments-mb", { guard_timeout_secs: 1, max_attachments_mb: 1 }]],
      // A switch turned off is stored as off: it is not a return to the default.
      [[none, { autocompleteTurnEnd: true, defaultAutoName: false, reviewAgentCanResolve: true, managerEnabled: true }], [
        "autocomplete-turn-end default-auto-name review-agent-can-resolve manager-enabled",
        { autocomplete_turn_end: true, default_auto_name: false, review_agent_can_resolve: true, manager_enabled: true },
      ]],
      [[{ manager_enabled: { stored: true } }, { managerEnabled: false }], ["manager-enabled", { manager_enabled: false }]],
      [[none, { model: "opus", defaultHarness: "opencode", defaultSandbox: "minimal", managerProfile: " Reviewer " }], [
        "default-model default-harness default-sandbox manager-profile",
        { default_model: "opus", default_harness: "opencode", default_sandbox: "minimal", manager_profile: "Reviewer" },
      ]],
      [[{ default_model: { stored: "opus" }, default_harness: { stored: "opencode" }, manager_profile: { stored: "Reviewer" } }, { model: null, defaultHarness: "", managerProfile: "" }], [
        "default-model default-harness manager-profile",
        { default_model: "", default_harness: "", manager_profile: "" },
      ]],
      [[none, { agentChoice: { mode: "profile", profile_id: "p1" } }], ["agent-choice", { agent_choice: { mode: "profile", profile_id: "p1" } }]],
      [[none, { instanceSkills: [{ id: "s1", name: "tdd" }] }], ["skills", { skills: [{ id: "s1", name: "tdd" }] }]],
      // The map of models goes out whole, without its blank entries.
      [[none, { harnessModels: { claude: " opus ", opencode: " " } }], ["harness-models", { default_harness_model: { claude: "opus" } }]],
      [[none, { harnessModels: { claude: "  " } }], ["", {}]],
    ]);
  });

  it("compares with the stored lists, whatever is loaded", () => {
    daemon.state.instanceSkills = [{ id: "s1", name: "tdd" }, { id: "s2", name: "review" }];
    daemon.state.harnessModels = { claude: "opus", opencode: "gpt" };
    daemon.state.agentChoice = { mode: "profile", profile_id: "p1" };
    const settings = daemon.settings();
    table((typed: Partial<DraftValues>) => saved(settings, typed), [
      [{}, ["", {}]],
      [{ harnessModels: { opencode: "gpt", claude: "opus" } }, ["", {}]],
      [{ harnessModels: { claude: "opus", pi: "gpt" } }, ["harness-models", { default_harness_model: { claude: "opus", pi: "gpt" } }]],
      [{ harnessModels: { claude: "sonnet", opencode: "gpt" } }, ["harness-models", { default_harness_model: { claude: "sonnet", opencode: "gpt" } }]],
      [{ harnessModels: {} }, ["harness-models", { default_harness_model: {} }]],
      [{ instanceSkills: [{ id: "s2", name: "review" }, { id: "s1", name: "tdd" }] }, ["skills", { skills: [{ id: "s2", name: "review" }, { id: "s1", name: "tdd" }] }]],
      [{ instanceSkills: [] }, ["skills", { skills: [] }]],
      [{ agentChoice: null }, ["agent-choice", { agent_choice: null }]],
    ]);
  });

  it("refuses a number out of its range by the name of the field, an emptied one too", () => {
    const cap = "Session cap must be a whole number ≥ 1.";
    const ttl = "Reaper TTL must be a whole number ≥ 1 second.";
    const guard = "Guard timeout must be a whole number between 1 and 600 seconds.";
    const idle = "Support agent idle timeout must be a whole number ≥ 1 second.";
    const attachments = "Max attachments per run must be a whole number between 1 and 4096 MB.";
    const refused = (typed: Partial<DraftValues>) => saved(daemon.settings(), typed)[1];
    table(refused, [
      ...["0", "-1", "1.5", "x", "", " "].flatMap((typed): [Partial<DraftValues>, unknown][] => [
        [{ capStr: typed }, cap],
        [{ ttlStr: typed }, ttl],
        [{ guardStr: typed }, guard],
        [{ supportIdleStr: typed }, idle],
        [{ attachmentsStr: typed }, attachments],
      ]),
      [{ guardStr: "601" }, guard],
      [{ attachmentsStr: "4097" }, attachments],
      [{ capStr: "601", ttlStr: "601", supportIdleStr: "4097" }, { session_cap: 601, reaper_ttl_secs: 601, support_idle_timeout_secs: 4097 }],
    ]);
    expect([...computeDirty({ ...seedFrom(daemon.settings()), capStr: "", ttlStr: " ", guardStr: "", supportIdleStr: "", attachmentsStr: "" }, daemon.settings())]).toEqual([
      "session-cap",
      "reaper-ttl",
      "guard-timeout",
      "support-idle-timeout",
      "max-attachments-mb",
    ]);
  });

  it("takes an address as an origin or a domain only, and clears it when emptied", () => {
    const url = "Public URL must be an http:// or https:// origin (host and port, no path).";
    const domain = "Pages domain must be a domain only, like pages.example.net: no scheme, port or path.";
    const stored: Tiers = { public_url: { stored: "https://a.example" }, pages_domain: { stored: "pages.example.net" } };
    table(edited, [
      [[{}, { publicUrl: " https://pdo.example.net " }], ["public-url", { public_url: "https://pdo.example.net" }]],
      [[{}, { publicUrl: "pdo.example.net" }], ["public-url", url]],
      [[stored, { publicUrl: " https://a.example " }], ["", {}]],
      [[stored, { publicUrl: "", pagesDomain: "" }], ["public-url pages-domain", { public_url: "", pages_domain: "" }]],
      [[{}, { pagesDomain: "pages.example.net" }], ["pages-domain", { pages_domain: "pages.example.net" }]],
      [[stored, { pagesDomain: " Pages.Example.NET. " }], ["", {}]],
      [[{}, { pagesDomain: "https://x" }], ["pages-domain", domain]],
    ]);
    const settings = daemon.settings();
    expect([{}, { publicUrl: "x" }, { pagesDomain: "a/b" }].map((typed) => invalidAddress({ ...seedFrom(settings), ...typed }, settings))).toEqual([null, url, domain]);
    const public_ = (raw: string) => isPublicUrl(raw);
    table(public_, [
      ["http://10.0.0.4:5272/", true],
      [" HTTPS://pdo.example.net ", true],
      ["pdo.example.net", false],
      ["see http://x", false],
      ["ftp://x", false],
      ["https://x/?a=1", false],
      ["https://x/#y", false],
      ["https:// x", false],
      ["https://x/pdo", false],
      ["https://me@x", false],
      ["https://:80", false],
      ["", false],
    ]);
  });

  it("keeps a folder absolute or under ~/, trimmed, without its last slash", () => {
    const stored: Tiers = { clones_folder: { stored: "/srv/clones" }, runs_root: { stored: "~/pdo-runs" } };
    table(edited, [
      // The default typed again changes nothing; a blank goes back to it.
      [[{}, { clonesFolder: " ~/pdo/repos/ ", runsRoot: "  " }], ["", {}]],
      [[{}, { clonesFolder: "" }], ["", {}]],
      [[{}, { clonesFolder: " /srv/clones/ ", runsRoot: " /mnt/fast/pdo-runs// " }], ["clones-folder runs-root", { clones_folder: "/srv/clones", runs_root: "/mnt/fast/pdo-runs" }]],
      [[stored, { clonesFolder: "/srv/clones/", runsRoot: "~/pdo-runs/" }], ["", {}]],
      [[stored, { clonesFolder: "", runsRoot: "" }], ["clones-folder runs-root", { clones_folder: "", runs_root: "" }]],
      [[{}, { clonesFolder: "~/clones" }], ["clones-folder", { clones_folder: "~/clones" }]],
      [[{}, { clonesFolder: "clones" }], ["clones-folder", "Clones folder must be an absolute path or start with ~/."]],
      [[{}, { runsRoot: "./runs" }], ["runs-root", "Runs root must be an absolute path or start with ~/."]],
    ]);
    table(isRunsRoot, [["", true], ["/", true], ["~", true], ["~/runs", true], ["/srv/runs/", true], ["runs", false], ["./runs", false], ["~me/runs", false]]);
  });

  it("starts on what is stored or in force, and leaves alone what an older daemon does not know", () => {
    const seeded = (tiers: Tiers) => seedFrom(loaded(tiers));
    expect(seeded({ session_cap: { env: 8 }, public_url: { env: "https://env" }, runs_root: { env: "/env" }, clones_folder: { stored: "/srv" }, manager_profile: { stored: "Reviewer" } })).toEqual({
      capStr: "8",
      ttlStr: "3600",
      guardStr: "60",
      supportIdleStr: "1800",
      attachmentsStr: "50",
      model: null,
      defaultHarness: "",
      agentChoice: null,
      instanceSkills: [],
      harnessModels: {},
      defaultSandbox: "off",
      autocompleteTurnEnd: false,
      defaultAutoName: true,
      managerEnabled: false,
      managerProfile: "Reviewer",
      reviewAgentCanResolve: false,
      telemetryOtlp: false,
      telemetryEndpoint: "",
      telemetryHeaders: [],
      telemetryPrometheus: false,
      telemetryIncludeActor: false,
      // The address of the environment is a placeholder: only a stored one fills the field.
      publicUrl: "",
      pagesDomain: "",
      clonesFolder: "/srv",
      runsRoot: "",
    });
    const older = { ...daemon.settings(), default_harness_model: { effective: {}, stored: {} } } as Partial<InstanceSettings>;
    for (const name of ["support_idle_timeout_secs", "pages_domain", "clones_folder", "runs_root", "agent_choice", "skills", "telemetry_otlp", "telemetry_otlp_endpoint", "telemetry_otlp_headers", "telemetry_prometheus", "telemetry_include_actor"] as const) delete older[name];
    expect(seedFrom(older as InstanceSettings)).toMatchObject({ supportIdleStr: "", pagesDomain: "", clonesFolder: "~/pdo/repos", runsRoot: "", agentChoice: null, instanceSkills: [], telemetryHeaders: [] });
    expect(saved(older as InstanceSettings, {})).toEqual(["", {}]);
    expect(saved(older as InstanceSettings, { clonesFolder: "/x", runsRoot: "/y", telemetryPrometheus: true })).toEqual([
      "telemetry-prometheus clones-folder runs-root",
      { clones_folder: "/x", runs_root: "/y", telemetry_prometheus: true },
    ]);
  });

  it("refuses a default sandbox whose staging profile is gone, even unchanged", () => {
    const gone = "No staging profile named `team` any more. Pick another one (or `off`) — a Run that falls back to a missing profile fails at launch.";
    table(edited, [
      [[{}, { defaultSandbox: "team" }], ["default-sandbox", gone]],
      [[{ default_sandbox: { stored: "team" } }, {}], ["", gone]],
      [[{ default_sandbox: { stored: "team" } }, { defaultSandbox: "off" }], ["default-sandbox", { default_sandbox: "off" }]],
    ]);
  });

  it("sends the telemetry with its headers whole, a stored value never read again", () => {
    const at = (headers: string[], telemetryHeaders: DraftValues["telemetryHeaders"]) => {
      daemon.state.headers = headers;
      return saved(daemon.settings(), { telemetryHeaders });
    };
    const sent = (...headers: [string, string | null][]) => ["telemetry-headers", { telemetry_otlp_headers: headers.map(([name, value]) => ({ name, value })) }];
    expect(at(["Authorization"], [{ name: "Authorization", value: null }])).toEqual(["", {}]);
    // A blank row is not a header, an emptied value leaves the stored one.
    expect(at([], [{ name: " ", value: null }])).toEqual(["", {}]);
    expect(at(["Authorization"], [{ name: "Authorization", value: "" }])).toEqual(["", {}]);
    expect(at(["Authorization"], [{ name: "authorization", value: null }, { name: " X-Team ", value: "core" }])).toEqual(sent(["authorization", null], ["X-Team", "core"]));
    expect(at(["A", "B"], [{ name: "B", value: null }, { name: "A", value: null }])).toEqual(sent(["B", null], ["A", null]));
    expect(at(["A"], [{ name: "A", value: "new" }])).toEqual(sent(["A", "new"]));
    expect(at(["A"], [])).toEqual(sent());
    expect(at(["Authorization"], [{ name: "X-Key", value: null }])).toEqual(["telemetry-headers", "The header `X-Key` needs a value."]);
    expect(at([], [{ name: "Bad Name", value: "v" }])).toEqual(["telemetry-headers", "`Bad Name` is not a valid header name."]);
    expect(at([], [{ name: "", value: "v" }])).toEqual(["telemetry-headers", "`(empty)` is not a valid header name."]);
    const collector = "The collector endpoint must be an http:// or https:// address.";
    const on: Tiers = { telemetry_otlp: { stored: true }, telemetry_otlp_endpoint: { stored: "https://otel" }, telemetry_include_actor: { stored: true } };
    table(edited, [
      [[{}, { telemetryOtlp: true, telemetryEndpoint: " https://otel:4318/x ", telemetryPrometheus: true, telemetryIncludeActor: true }], [
        "telemetry-otlp telemetry-endpoint telemetry-prometheus telemetry-include-actor",
        { telemetry_otlp: true, telemetry_otlp_endpoint: "https://otel:4318/x", telemetry_prometheus: true, telemetry_include_actor: true },
      ]],
      [[on, {}], ["", {}]],
      [[on, { telemetryEndpoint: " https://otel " }], ["", {}]],
      [[on, { telemetryOtlp: false, telemetryEndpoint: " ", telemetryIncludeActor: false }], [
        "telemetry-otlp telemetry-endpoint telemetry-include-actor",
        { telemetry_otlp: false, telemetry_otlp_endpoint: "", telemetry_include_actor: false },
      ]],
      [[{}, { telemetryEndpoint: "otel:4318" }], ["telemetry-endpoint", collector]],
      [[{}, { telemetryEndpoint: "see https://otel" }], ["telemetry-endpoint", collector]],
      [[{}, { telemetryEndpoint: "https://" }], ["telemetry-endpoint", collector]],
    ]);
  });

  it("rolls the changes up to their sections and categories", () => {
    const { sections, categories, perCategory } = rollupDirty(new Set(["session-cap", "reaper-ttl", "runs-root", "pages-domain", "telemetry-include-actor"]));
    expect([[...sections], [...categories], [...perCategory]]).toEqual([
      ["runtime-limits", "runs-root", "public-url", "identity"],
      ["general", "sandbox", "telemetry"],
      [["general", 3], ["sandbox", 1], ["telemetry", 1]],
    ]);
    expect(() => categoryOf("nowhere" as SettingsSectionId)).toThrow("unknown settings section nowhere");
    expect(() => findCategory("nowhere" as "general")).toThrow("unknown settings category nowhere");
  });
});

describe("where a value comes from", () => {
  const from = (note: (f: never) => string) => ([stored, env, fallback]: [unknown, unknown, unknown]) =>
    note({ stored, env, default: fallback, effective: stored ?? env ?? fallback, source: stored !== null ? "stored" : env !== null ? "env" : "default" } as never);

  it("says the tier in force and an environment variable it hides", () => {
    const seconds = from((f) => notes.sourceNote(f, "PDO_X", " s"));
    table(seconds, [
      [[4, null, 20], "Source: stored value (overrides env and default)."],
      [[4, 8, 20], "Source: stored value (wins). Env PDO_X=8 s is set but overridden."],
      [[null, 8, 20], "Source: env PDO_X=8 s."],
      [[null, null, 20], "Source: built-in default (20 s)."],
    ]);
    const milliseconds = from((f) => notes.sourceNote(f, "PDO_X", " ms", true));
    table(milliseconds, [
      [[null, 1500, 60], "Source: env PDO_X=1500 ms. (Saving stores it in seconds.)"],
      [[null, null, 60], "Source: built-in default (60 s)."],
    ]);
    const switches: [(f: never) => string, string, string][] = [
      [notes.autocompleteSourceNote, "PDO_AUTOCOMPLETE_TURN_END", "Source: built-in default (off)."],
      [notes.defaultAutoNameSourceNote, "PDO_DEFAULT_AUTO_NAME", "Source: built-in default (off)."],
      [notes.reviewAgentCanResolveSourceNote, "PDO_REVIEW_AGENT_CAN_RESOLVE", "Source: built-in default (off). Set PDO_REVIEW_AGENT_CAN_RESOLVE=true in the daemon's environment to change it; a stored value wins over both."],
      [notes.managerEnabledSourceNote, "PDO_MANAGER_ENABLED", "Source: built-in default (off) — runs start managerless."],
    ];
    for (const [note, env, fallback] of switches) {
      table(from(note), [
        [[true, null, false], "Source: stored value (on). Overrides env and default."],
        [[false, true, false], `Source: stored value (off). Env ${env}=on is set but overridden.`],
        [[null, false, true], `Source: env ${env}=off.`],
        [[null, null, false], fallback],
      ]);
    }
    const unset: [(f: never) => string, string, string, string][] = [
      [notes.modelSourceNote, "PDO_DEFAULT_MODEL", "env and account default", "Source: your Claude account default (no --model)."],
      [notes.harnessSourceNote, "PDO_DEFAULT_HARNESS", "env and the claude floor", "Source: unset (the claude floor)."],
      [notes.defaultSandboxSourceNote, "PDO_DEFAULT_SANDBOX", "env and default", "Source: built-in default (off)."],
    ];
    for (const [note, env, overrides, fallback] of unset) {
      table(from(note), [
        [["a", null, null], `Source: stored value (overrides ${overrides}).`],
        [["a", "b", null], `Source: stored value (wins). Env ${env}=b is set but overridden.`],
        [[null, "b", null], `Source: env ${env}=b.`],
        [[null, null, null], fallback],
      ]);
    }
    table(from(notes.defaultSandboxSourceNote), [[[null, null, "full"], "Source: built-in default (full)."]]);
  });

  it("says it for the telemetry, the addresses, the folders and the manager's profile", () => {
    table(from(notes.telemetryOtlpSourceNote), [
      [[true, null, false], "Source: stored setting (on)."],
      [[false, true, false], "Source: stored setting (off). Env PDO_TELEMETRY_OTLP=on is set but overridden."],
      [[null, true, false], "Source: env PDO_TELEMETRY_OTLP=on."],
      [[null, null, false], "Source: built-in default (off). Nothing leaves this instance."],
    ]);
    table(from((f) => notes.telemetryFlagSourceNote(f, "PDO_X")), [
      [[true, null, false], "Source: stored setting. Off by default."],
      [[true, false, false], "Source: stored setting. Env PDO_X=off is set but overridden. Off by default."],
      [[null, true, false], "Source: env PDO_X=on. Off by default."],
      [[null, null, false], "Source: built-in default (off)."],
    ]);
    table(from(notes.telemetryEndpointSourceNote), [
      [["https://a", null, null], "Source: stored setting."],
      [["https://a", "https://b", null], "Source: stored setting. Env PDO_TELEMETRY_OTLP_ENDPOINT=https://b is set but overridden."],
      [[null, "https://b", null], "Source: env PDO_TELEMETRY_OTLP_ENDPOINT=https://b."],
      [[null, null, null], "Source: none set."],
    ]);
    table(from(notes.publicUrlSourceNote), [
      [["https://a", null, "d"], "Source: stored setting (overrides PDO_PUBLIC_URL and the default)."],
      [["https://a", "https://b", "d"], "Source: stored setting (overrides PDO_PUBLIC_URL and the default). Env PDO_PUBLIC_URL=https://b is set but overridden."],
      [[null, "https://b", "d"], "Source: environment variable PDO_PUBLIC_URL."],
      [[null, null, "d"], "Source: default, this machine's address and port."],
    ]);
    table(from(notes.managerProfileSourceNote), [
      [["Reviewer", null, null], "Source: stored value (pins the manager to « Reviewer »)."],
      [[null, null, null], "Source: unset — the manager follows the Run."],
    ]);
    const folder = from(notes.clonesFolderSourceNote);
    expect([folder(["/srv", null, "~/x"]), folder([null, null, "~/x"]), notes.clonesFolderSourceNote(undefined)]).toEqual([
      "Source: stored setting.",
      "Source: built-in default (~/x).",
      "Source: built-in default (~/pdo/repos).",
    ]);
    const root = from(notes.runsRootSourceNote);
    expect([root(["/srv", null, null]), root([null, null, null]), notes.runsRootSourceNote(undefined)]).toEqual([
      "Source: stored setting.",
      "Source: none set (each Run in its repository).",
      "Source: none set (each Run in its repository).",
    ]);
  });
});

describe("addresses and folders shown as examples", () => {
  it("takes a Pages domain as the daemon does, and gives a mount the scheme and port of the Public URL", () => {
    table(isPagesDomain, [
      ["pages.example.net", true],
      [" Pages.Example.NET. ", true],
      ["pages.localhost", true],
      ["a-b.c1", true],
      ["a".repeat(63), true],
      ["a".repeat(64), false],
      ["", false],
      ["https://x", false],
      ["pages.example.net:443", false],
      ["pages.example.net/x", false],
      ["-a.net", false],
      ["a-.net", false],
      ["a..net", false],
      ["a_b.net", false],
    ]);
    const mount = ([url, domain]: [string, string]) => exampleMountOrigin(url, domain);
    table(mount, [
      [["https://pdo.example.net", "pages.pdo.example.net"], "https://my-app.pages.pdo.example.net"],
      [[" HTTP://localhost:5272 ", "pages.localhost"], "http://my-app.pages.localhost:5272"],
      [["http://[::1]:5272", "p.net"], "http://my-app.p.net:5272"],
      [["not an address", "p.net"], "https://my-app.p.net"],
    ]);
  });

  it("previews where the next Run goes, in a repository and without one", () => {
    const preview = ([root, repo]: [string, string]) => Object.values(runsRootPreview(root, repo));
    table(preview, [
      [["/mnt/fast/pdo-runs", "demo-app"], ["/mnt/fast/pdo-runs/demo-app/<run id>/", "/mnt/fast/pdo-runs/<run id>/work/"]],
      [["  ~/runs/ ", "shop"], ["~/runs/shop/<run id>/", "~/runs/<run id>/work/"]],
      [["/", "shop"], ["/shop/<run id>/", "/<run id>/work/"]],
      [["  ", "shop"], ["shop/.pdo/runs/<run id>/", "~/.pdo/runs/<run id>/work/"]],
    ]);
    table(previewRepoName, [
      [[{ primary_repo: null, members: ["/code/a"] }, { primary_repo: "/code/demo-app/", members: ["/code/demo-app"] }], "demo-app"],
      [[{ primary_repo: null, members: [] }, { primary_repo: null, members: ["/code/shop"] }], "shop"],
      [[], "<repo>"],
    ]);
  });
});

describe("the combination an execution inherits (ADR-0057, ADR-0118)", () => {
  const PROFILES = [
    agentProfile("default", "claude", "sonnet", "high"),
    agentProfile("cheap", "claude", "haiku", "low"),
    agentProfile("bare", "opencode"),
  ];
  const profile = (profile_id: string): AgentChoice => ({ mode: "profile", profile_id });
  const custom = (harness: string, model?: string, effort?: string) => ({ mode: "custom", harness, model, effort }) as AgentChoice;

  it("is the instance's: its choice, else its default harness, else the Default profile, else claude", () => {
    const floor = ([instance, node]: [agents.InstanceFloor, agents.NodeHarnessEntries?]) => agents.combinationLabel(agents.inheritedFloor(PROFILES, instance, node));
    const entries = { harnesses: { claude: { model: "own", effort: "low" }, opencode: { model: "gpt" } } };
    table(floor, [
      [[{}], "claude · sonnet · high"],
      [[{ choice: profile("cheap"), defaultHarness: "opencode" }], "claude · haiku · low"],
      [[{ choice: profile("bare") }], "opencode · — · —"],
      [[{ choice: profile("gone"), defaultHarness: "opencode" }], "opencode · — · —"],
      [[{ choice: custom("pi", "m", "max") }], "pi · m · max"],
      [[{ choice: custom("pi") }], "pi · — · —"],
      [[{ choice: custom(" ") }], "claude · sonnet · high"],
      [[{ choice: { mode: "inherit" } }], "claude · sonnet · high"],
      [[{ defaultHarness: "opencode", defaultModels: { opencode: "gpt-5" } }], "opencode · gpt-5 · —"],
      // A node's own entries of before the profiles complete the floor, never an explicit choice.
      [[{}, entries], "claude · own · low"],
      [[{}, { harnesses: { claude: { effort: "low" } } }], "claude · sonnet · low"],
      [[{ defaultHarness: "opencode", defaultModels: { opencode: "gpt-5" } }, entries], "opencode · gpt · —"],
      [[{ defaultHarness: "opencode", defaultModels: { opencode: "gpt-5" } }, { harnesses: { opencode: { effort: "high" } } }], "opencode · gpt-5 · high"],
      [[{ choice: profile("cheap") }, entries], "claude · haiku · low"],
      [[{ choice: profile("cheap"), defaultModels: { opencode: "gpt-5" } }, { pin_harness: "opencode" }], "opencode · gpt-5 · —"],
      [[{ choice: profile("cheap") }, { ...entries, pin_harness: "claude" }], "claude · own · low"],
    ]);
    expect(agents.inheritedFloor([])).toEqual({ harness: "claude", model: null, effort: null });
    const daemon = settingsDaemon();
    daemon.state.knobs.default_harness.env = "opencode";
    daemon.state.harnessModels = { opencode: "gpt-5" };
    daemon.state.agentChoice = profile("cheap");
    expect(agents.instanceFloor(daemon.settings())).toEqual({ choice: profile("cheap"), defaultHarness: "opencode", defaultModels: { opencode: "gpt-5" } });
    expect(agents.instanceFloor(null)).toEqual({ choice: undefined, defaultHarness: undefined, defaultModels: undefined });
  });

  it("goes from the Project to the person's default, then the instance, and says which one", () => {
    const cheap = agentProfile("cheap", "claude", "haiku", "low");
    const chain = ([project, mine, instance]: [agents.ProjectTier | null, string | null, agents.InstanceFloor?]) => {
      const { combination, tier, profileName, actorDeleted, actorProfileName } = agents.inheritedChain(PROFILES, instance, project, mine);
      return [tier, agents.combinationLabel(combination), profileName, actorProfileName, actorDeleted];
    };
    table(chain, [
      [[null, "cheap"], ["actor", "claude · haiku · low", "cheap", "cheap", false]],
      [[null, "bare"], ["actor", "opencode · — · —", "bare", "bare", false]],
      [[null, null], ["instance", "claude · sonnet · high", undefined, undefined, false]],
      [[null, null, { choice: profile("cheap") }], ["instance", "claude · haiku · low", "cheap", undefined, false]],
      [[null, "gone", { choice: custom("pi") }], ["instance", "pi · — · —", undefined, undefined, true]],
      // The Project wins; the person's default stays named, beaten.
      [[{ choice: profile("bare") }, "cheap"], ["project", "opencode · — · —", "bare", "cheap", false]],
      [[{ choice: profile("bare") }, "gone"], ["project", "opencode · — · —", "bare", undefined, true]],
      [[{ choice: custom("pi", "m", "max") }, "cheap"], ["project", "pi · m · max", undefined, "cheap", false]],
      [[{ choice: custom("pi") }, null], ["project", "pi · — · —", undefined, undefined, false]],
      [[{ choice: custom(" ") }, "cheap"], ["actor", "claude · haiku · low", "cheap", "cheap", false]],
      [[{ choice: profile("gone"), harness: "opencode" }, "cheap", { defaultModels: { opencode: "gpt-5" } }], ["project", "opencode · gpt-5 · —", undefined, "cheap", false]],
      [[{ choice: null, harness: null }, "cheap"], ["actor", "claude · haiku · low", "cheap", "cheap", false]],
      // A Project of before the profiles names a harness alone.
      [[{ harness: "opencode" }, "cheap"], ["project", "opencode · — · —", undefined, "cheap", false]],
    ]);
    // Before the profiles are read, nobody's default is called deleted.
    expect(agents.inheritedChain([], {}, null, "cheap")).toMatchObject({ tier: "instance", actorDeleted: false });
    const inherited = { harness: "pi", model: null, effort: "medium" };
    expect([null, { mode: "inherit" } as const, profile("cheap"), profile("gone"), custom("x", "y", "z")].map((c) => agents.resolveAgentChoice(c, [cheap], inherited))).toEqual([
      { combination: inherited },
      { combination: inherited },
      { combination: cheap, profile: cheap },
      { combination: inherited, brokenId: "gone" },
      { combination: custom("x", "y", "z") },
    ]);
  });
});

describe("the names of the agent profiles this browser has seen", () => {
  const KEY = "pdo.agentProfiles.names";
  const label = (...ids: string[]) => ids.map(names.profileLabel);
  beforeEach(() => {
    localStorage.clear();
    names.forgetSessionProfileNames();
  });
  afterEach(() => vi.restoreAllMocks());

  it("name a profile once deleted, after a rename and a reload, beside another tab's", () => {
    localStorage.setItem(KEY, JSON.stringify({ planner: "Planner", broken: 3 }));
    names.rememberProfileNames([{ id: "p1", name: "Reviewer" }]);
    names.rememberProfileNames([{ id: "p1", name: "Reviewer fast" }]);
    // One more beside a known one.
    names.rememberProfileNames([{ id: "p1", name: "Reviewer fast" }, { id: "p2", name: "Tester" }]);
    names.rememberProfileNames([]);
    expect(label("p1", "p2", "planner", "broken", "never")).toEqual(["Reviewer fast", "Tester", "Planner", "broken", "never"]);
    names.forgetSessionProfileNames();
    expect(label("p1", "planner")).toEqual(["Reviewer fast", "Planner"]);
    names.rememberProfileNames(undefined as never);
    expect(JSON.parse(localStorage.getItem(KEY)!)).toEqual({ planner: "Planner", p1: "Reviewer fast", p2: "Tester" });
  });

  it("hold for the session when the storage is full, and read a corrupt one as nothing seen", () => {
    localStorage.setItem(KEY, JSON.stringify({ p1: "An old name" }));
    const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("QuotaExceededError");
    });
    names.rememberProfileNames([{ id: "p1", name: "Reviewer" }]);
    names.rememberProfileNames([{ id: "p1", name: "Reviewer" }]);
    // The same names again are not written again.
    expect([label("p1"), write.mock.calls.length]).toEqual([["Reviewer"], 1]);
    write.mockRestore();
    expect(localStorage.getItem(KEY)).toBe(JSON.stringify({ p1: "An old name" }));
    names.forgetSessionProfileNames();
    for (const corrupt of ["[1, 2", '["a"]', "null", '"text"']) {
      localStorage.setItem(KEY, corrupt);
      expect(label("p1", "0")).toEqual(["p1", "0"]);
    }
    names.rememberProfileNames([{ id: "p1", name: "Reviewer" }]);
    expect(JSON.parse(localStorage.getItem(KEY)!)).toEqual({ p1: "Reviewer" });
  });
});

describe("what the previews of Appearance show", () => {
  const NOW = Date.parse("2026-01-02T10:00:00Z");
  const run = (run_id: string, hour: string | null, over: Partial<RunListEntry> = {}) =>
    ({ run_id, pipeline_name: "p", status: "completed", stalled: false, started_at: hour && `2026-01-01T${hour}:00Z`, effective_repo: "/r", ...over }) as RunListEntry;

  it("draws the user's most recent Run, then one of each kind the list marks", () => {
    const provenance = { label: "Demo", link: "#/ext/demo/x", extension: "demo" };
    const shown = (runs: RunListEntry[]) => {
      const { nodes, caption, sample } = runsListPreview(runs, NOW);
      return [caption, sample, nodes.map((n) => `${"  ".repeat(n.depth)}${n.run.run_id}${n.sectionParentLink ? ` of ${n.sectionParentLink}` : ""}`)];
    };
    const family = [run("parent", "10:00"), run("child-1", "10:01", { parent_run_id: "parent" }), run("child-2", "10:05", { parent_run_id: "parent" })];
    const drawn = ["parent", "  child-2 of parent"];
    table(shown, [
      [[run("old", "09:00"), run("new", "10:00")], ["Your most recent run", false, ["new"]]],
      [[run("started", "10:00"), run("queued", null)], ["Your most recent run", false, ["queued"]]],
      [[run("gone", "12:00", { status: "archived" }), run("live", "10:00")], ["Your most recent run", false, ["live"]]],
      [[run("gone", "12:00", { status: "archived" })], ["Your most recent run", false, ["gone"]]],
      [[run("new", "12:00"), ...family], ["Your most recent run, and a parent with its child", false, ["new", ...drawn]]],
      [family, ["Your most recent run, and a parent with its child", false, drawn]],
      [[run("new", "12:00"), run("nightly", "11:00", { triggered_by: "t" })], ["Your most recent run, and a triggered run", false, ["new", "nightly"]]],
      [[run("new", "12:00"), run("nightly-old", "08:00", { triggered_by: "t" }), run("nightly", "11:00", { triggered_by: "t" }), ...family], [
        "Your most recent run, a triggered run, and a parent with its child",
        false,
        ["new", "nightly", ...drawn],
      ]],
      [[run("nightly", "12:00", { triggered_by: "t" }), run("other", "11:00", { triggered_by: "t" })], ["Your most recent run", false, ["nightly"]]],
      [[run("new", "12:00"), run("other", "11:00", { triggered_by: "t" }), { ...family[0], triggered_by: "t" }, family[2]], ["Your most recent run, and a parent with its child", false, ["new", ...drawn]]],
      [[run("new", "12:00"), run("sourced-old", "08:00", { provenance }), run("sourced", "11:00", { provenance })], ["Your most recent run, and a run from an external source", false, ["new", "sourced"]]],
      [[run("sourced", "12:00", { provenance }), run("old", "11:00", { provenance })], ["Your most recent run", false, ["sourced"]]],
    ]);
    expect(runsListPreview(family, NOW).nodes[0].counts).toEqual({ running: 0, failed: 0, stale: 0, finished: 2 });
    expect([mostRecentRun([]), recentRootRun([])]).toEqual([null, null]);
    expect(recentRootRun([run("a", "09:00"), run("b", "10:00", { parent_run_id: "a" })])?.run_id).toBe("a");
    expect(recentRootRun([run("gone", "12:00", { status: "archived" }), run("live", "10:00")])?.run_id).toBe("live");
    expect(recentRootRun([run("a", "09:00", { parent_run_id: "x" }), run("b", "10:00", { parent_run_id: "x" })])?.run_id).toBe("b");
  });

  it("draws the canvas cards as one, a fork, the orchestrator at the join, then one more", () => {
    const counts = { running: 1, failed: 0, stale: 0, finished: 2 };
    const card = (nodeId: string) =>
      ({ nodeId, nodeType: nodeId === "start" || nodeId === "end" ? nodeId : "agent", ...(nodeId.startsWith("orch") ? { childCounts: counts } : {}) }) as EditNodeData;
    const rows = (ids: string) => canvasPreviewRows(ids.split(" ").filter(Boolean).map(card)).map((row) => row.map((c) => c.nodeId).join("+")).join(" > ");
    table(rows, [
      ["start a b c d e f end", "a > b+c > d > e"],
      ["orch a b c d", "a > b+c > orch > d"],
      ["a orch orch2 b c d", "a > b+c > orch > d"],
      ["a b c", "a > b+c"],
      ["a b", "a > b"],
      ["orch a b", "a > b > orch"],
      ["", ""],
    ]);
    expect(canvasPreviewRows(SAMPLE_CARDS).map((row) => row.map((c) => c.nodeId))).toEqual([["plan"], ["tdd", "docs"], ["agentic tests"], ["merge"]]);
  });

  it("draws the two latest Triggers and Pipelines, one with the mark the first lacks", () => {
    const trigger = (id: string, last_fired_at?: string, guard_command?: string) => ({ id, last_fired_at, guard_command }) as TriggerListEntry;
    const triggers = (list: TriggerListEntry[]) => triggersListPreview(list, NOW).triggers.map((t) => t.id).join(" ");
    table(triggers, [
      [[trigger("a")], "a"],
      [[trigger("x"), trigger("y"), trigger("z")], "x y"],
      [[trigger("never"), trigger("old", "1"), trigger("new", "2")], "new old"],
      [[trigger("new", "3"), trigger("mid", "2"), trigger("guarded", undefined, "true")], "new guarded"],
      [[trigger("new", "3", "true"), trigger("mid", "2"), trigger("guarded", "1", "true")], "new mid"],
    ]);
    const pipeline = (id: string, modified: string | null, changes?: number) => ({ id, modified, ...(changes === undefined ? {} : { draft: { changes, nodes: 1, participants: [] } }) }) as PipelineListEntry;
    const pipelines = (list: PipelineListEntry[]) => pipelinesListPreview(list, NOW).pipelines.map((p) => p.id).join(" ");
    table(pipelines, [
      [[pipeline("old", "1", 1), pipeline("x", null), pipeline("new", "2", 2)], "new old"],
      [[pipeline("new", "3"), pipeline("mid", "2", 0), pipeline("drafted", "1", 3)], "new drafted"],
    ]);
    const facts = [runsListPreview([run("a", "09:00")]), triggersListPreview([trigger("a")]), pipelinesListPreview([pipeline("a", null)]), triggersListPreview([]), pipelinesListPreview([])];
    expect(facts.map(({ caption, sample }) => [caption, sample])).toEqual([
      ["Your most recent run", false],
      ["Your triggers", false],
      ["Your pipelines", false],
      ["Sample trigger · you see no trigger yet", true],
      ["Sample pipeline · you see no pipeline yet", true],
    ]);
  });
});
