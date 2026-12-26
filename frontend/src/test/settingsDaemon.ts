import { brandName } from "../shared/ui/brand/brand";
import type { AgentProfile } from "../shared/generated/AgentProfile";
import type { ExtensionView } from "../shared/generated/ExtensionView";
import type { SandboxProfile, SandboxProfileDiff } from "../sandbox/model/sandbox";
import type { HarnessDescriptorsView } from "../harness/model/harness";
import type { InstanceSettings } from "../settings/model/settings";
import type { SkillBank } from "../skill/model/skill";
import type { UpdateStatus } from "../platform/model/update";
import { Refusal, workspaceDaemon, type Sent } from "./workspaceDaemon";

/**
 * The daemon in memory of the Settings scenarios: on top of the workspace's, the instance
 * settings with their tiers (stored, env, default: the first one set is in force), the
 * agent and staging profiles, the skills, the extensions, the update and the telemetry.
 */

interface Tier<T> {
  stored: T | null;
  env: T | null;
  default: T;
}
const tier = <T,>(fallback: T): Tier<T> => ({ stored: null, env: null, default: fallback });
const inForce = <T,>(t: Tier<T>) => ({
  effective: t.stored ?? t.env ?? t.default,
  source: t.stored !== null ? "stored" : t.env !== null ? "env" : "default",
  ...t,
});

export const agentProfile = (id: string, harness: string, model?: string, effort?: string): AgentProfile =>
  ({ id, name: id, harness, model, effort, created_at: "", updated_at: "" }) as AgentProfile;

const HARNESSES: HarnessDescriptorsView = {
  path: "/home/me/.pdo/harnesses/descriptors.yaml",
  names: ["claude", "opencode"],
  harnesses: [
    { name: "claude", source: "builtin", installed: true, models: ["opus", "sonnet"], efforts: ["low", "high"], has_effort: true, version: "2.4.1" },
    { name: "opencode", source: "builtin", installed: true, models: [], efforts: [], has_effort: false, version: null },
  ],
  rejected: [],
  reason: null,
};

/** A staging profile over the default entries `.claude/skills` and `.claude/plugins`. */
export function stagingProfile(name: string, diff: Partial<SandboxProfileDiff> = {}, virtual = false): SandboxProfile {
  const { disabled = [], extras = [], env = {}, image = null } = diff;
  const entry = (path: string, from_default: boolean) => ({
    path,
    kind: "dir" as const,
    from_default,
    enabled: !disabled.includes(path),
    resynthesised: false,
    note: null,
    sensitive: path.startsWith(".ssh"),
    exists: true,
  });
  const entries = [...[".claude/skills", ".claude/plugins"].map((p) => entry(p, true)), ...extras.map((p) => entry(p, false))];
  return {
    name,
    virtual,
    materialised: !virtual,
    disabled,
    extras,
    resolved: entries.filter((e) => e.enabled).map((e) => e.path),
    entries,
    redundant_extras: [],
    inactive_disabled: [],
    floor: [{ id: "credentials", label: "Valid credentials", path: ".claude/.credentials.json" }],
    sensitive_prefixes: [".ssh", ".aws", ".gnupg"],
    env,
    reserved_env_keys: ["HOME", "PDO_DAEMON_URL", "PDO_RUN_ID"],
    image,
    updated_at: null,
  };
}

const UP_TO_DATE: UpdateStatus = {
  channel_name: brandName(),
  installed_version: "1.58.1",
  core_version: "1.58.1",
  latest_version: "1.58.1",
  newer_available: false,
  checked_at: null,
  source: "GitHub Releases",
  source_url: "https://releases.example.org/latest",
  source_page_url: null,
  check_enabled: true,
  install_method: "homebrew",
  manual_command: "brew upgrade pdo",
  supervision: "systemd",
  reason: null,
  last_error: null,
  active_runs: 0,
  can_apply: false,
  apply_blocked_reason: null,
  last_attempt: null,
};

export function settingsDaemon(seed: Parameters<typeof workspaceDaemon>[0] = {}) {
  const daemon = workspaceDaemon(seed);
  const state = Object.assign(daemon.state, {
    knobs: {
      session_cap: tier(20),
      reaper_ttl_secs: tier(3600),
      guard_timeout_secs: tier(60),
      support_idle_timeout_secs: tier(1800),
      max_attachments_mb: tier(50),
      public_url: tier("http://localhost:5272"),
      pages_domain: tier("pages.localhost"),
      clones_folder: tier("~/pdo/repos"),
      runs_root: tier<string | null>(null),
      default_model: tier<string | null>(null),
      default_harness: tier<string | null>(null),
      default_sandbox: tier("off"),
      autocomplete_turn_end: tier(false),
      default_auto_name: tier(true),
      update_check: tier(true),
      review_agent_can_resolve: tier(false),
      manager_enabled: tier(false),
      manager_profile: tier<string | null>(null),
      telemetry_otlp: tier(false),
      telemetry_otlp_endpoint: tier<string | null>(null),
      telemetry_prometheus: tier(false),
      telemetry_include_actor: tier(false),
    } as Record<string, Tier<unknown>>,
    harnessModels: {} as Record<string, string>,
    agentChoice: null as unknown,
    instanceSkills: [] as { id: string; name: string }[],
    headers: [] as string[],
    harnesses: structuredClone(HARNESSES),
    prices: { manual_path: "/home/me/.pdo/prices/models.yaml", fetched_path: "/home/me/.pdo/prices/fetched.json", source: null, fetched_at: null, fetched_rows: 0, manual_keys: [], reason: null } as Record<string, unknown>,
    agentProfiles: [agentProfile("default", "claude")],
    agentDefault: null as string | null,
    appearance: null as Record<string, unknown> | null,
    staging: { full: stagingProfile("full", {}, true), minimal: stagingProfile("minimal", { disabled: [".claude/plugins"] }, true) } as Record<string, SandboxProfile>,
    skills: { skills: [], folders: [], root_path: "/home/me/.pdo/skills" } as unknown as SkillBank,
    extensions: [] as ExtensionView[],
    update: structuredClone(UP_TO_DATE),
    absorptions: [] as Record<string, unknown>[],
    telemetry: { exporting: false, metrics_endpoint: false, include_actor: false, interval_secs: 30, last_export: null, sent: { resource: ["service.name"], run_attributes: ["pdo.pipeline"], trace_only: ["pdo.run_id"], with_actor: ["pdo.actor"], metrics: ["pdo.runs"], traces: ["run"] } } as Record<string, unknown>,
    disk: { level: "ok", thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null } as Record<string, unknown>,
  });

  const settings = () => ({
    ...Object.fromEntries(Object.entries(state.knobs).map(([name, t]) => [name, inForce(t)])),
    default_sandbox: { ...inForce(state.knobs.default_sandbox), reason: danglingSandbox() },
    default_harness_model: { effective: state.harnessModels, stored: state.harnessModels },
    agent_choice: state.agentChoice,
    skills: state.instanceSkills,
    sandbox_docker: { available: true, reason: null, checked_at: "2026-07-01T10:00:00.000Z" },
    sandbox_profiles: Object.values(state.staging).map(({ name, virtual }) => ({ name, virtual })),
    home: "/home/me",
    host_os: "linux",
    price_table: state.prices,
    harness_descriptors: state.harnesses,
    telemetry_otlp_headers: state.headers.map((name) => ({ name, set: true })),
    updated_at: "2026-07-01T10:00:00.000Z",
  });
  const danglingSandbox = () => {
    const { effective, source } = inForce(state.knobs.default_sandbox);
    return effective === "off" || state.staging[effective as string] ? null : `${source}: no staging profile named \`${effective}\``;
  };

  /** `PUT /settings`: an empty string clears the stored value, an address is stored normalized. */
  function write(patch: Record<string, unknown>) {
    for (const [name, raw] of Object.entries(patch)) {
      const value = name === "public_url" ? String(raw).replace(/\/+$/, "") : name === "pages_domain" ? String(raw).replace(/\.+$/, "").toLowerCase() : raw;
      if (state.knobs[name]) state.knobs[name].stored = value === "" ? null : value;
      else if (name === "default_harness_model") state.harnessModels = value as Record<string, string>;
      else if (name === "agent_choice") state.agentChoice = value;
      else if (name === "skills") state.instanceSkills = value as typeof state.instanceSkills;
      else if (name === "telemetry_otlp_headers") state.headers = (value as { name: string }[]).map((h) => h.name);
      else return new Refusal(400, { message: `unknown field ${name}` });
    }
    return settings();
  }

  const found = <T extends { id: string }>(list: T[], id: string) => list.find((item) => item.id === id) ?? new Refusal(404, { message: `no ${id}` });
  const without = <T extends { id: string }>(list: T[], id: string) => list.filter((item) => item.id !== id);

  daemon.serve(({ method, path, body }: Sent) => {
    const b = body as Record<string, unknown>;
    const [, id] = path.match(/^\/(?:settings\/(?:agent-profiles|sandbox-profiles)|installed-extensions)\/([^/]+)/) ?? [];
    switch (`${method} ${path.replace(/^(\/(?:settings\/(?:agent-profiles|sandbox-profiles)|installed-extensions))\/(?!contract$)[^/]+/, "$1/:id")}`) {
      case "GET /settings":
        return settings();
      case "PUT /settings":
        return write(b);
      case "GET /settings/agent-profiles":
        return { profiles: state.agentProfiles };
      case "POST /settings/agent-profiles": {
        const made = { ...agentProfile(`agp-${state.agentProfiles.length}`, ""), ...b } as AgentProfile;
        state.agentProfiles = [...state.agentProfiles, made];
        return made;
      }
      case "PUT /settings/agent-profiles/:id":
        state.agentProfiles = state.agentProfiles.map((p) => (p.id === id ? ({ ...p, ...b } as AgentProfile) : p));
        return found(state.agentProfiles, id);
      case "DELETE /settings/agent-profiles/:id":
        state.agentProfiles = without(state.agentProfiles, id);
        return null;
      case "GET /settings/agent-profiles/:id/referents":
        return { profile_id: id, instance: false, pipelines: [], runs: [], projects: [], triggers: [], actor_defaults: 0 };
      case "GET /actors/me/agent-default":
        return { profile_id: state.agentDefault };
      case "PUT /actors/me/agent-default":
        return { profile_id: (state.agentDefault = b.profile_id as string | null) };
      case "GET /actors/me/appearance":
        return { appearance: state.appearance };
      case "PUT /actors/me/appearance":
        return { appearance: (state.appearance = b) };
      case "GET /settings/sandbox-profiles":
        return { profiles: Object.values(state.staging), home: "/home/me" };
      case "PUT /settings/sandbox-profiles/:id":
        return (state.staging[id] = stagingProfile(id, b as Partial<SandboxProfileDiff>));
      case "DELETE /settings/sandbox-profiles/:id":
        delete state.staging[id];
        return null;
      case "GET /settings/sandbox-profiles/:id/referents":
        return { name: id, instance_default: state.knobs.default_sandbox.stored === id, triggers: [], runs: [] };
      case "GET /settings/skills":
        return state.skills;
      case "GET /installed-extensions":
        return state.extensions;
      case "GET /installed-extensions/contract":
        return { contract: "3.0", oldest_major: 2 };
      case "POST /installed-extensions/:id/restart":
        return found(state.extensions, id);
      case "DELETE /installed-extensions/:id":
        state.extensions = without(state.extensions, id);
        return null;
      case "GET /ext":
      case "GET /extension-sources":
        return [];
      case "GET /marketplace":
        return { extensions: [] };
      case "GET /update":
        return state.update;
      case "GET /stats/absorptions":
        return { absorptions: state.absorptions };
      case "GET /telemetry/status":
        return state.telemetry;
      case "GET /disk/health":
        return state.disk;
      case "GET /presences":
        return { runs: [] };
      default:
        return undefined;
    }
  });
  /** `settings` is `GET /settings` as the daemon answers it now. */
  return Object.assign(daemon, { state, settings: settings as unknown as () => InstanceSettings });
}
export type SettingsDaemon = ReturnType<typeof settingsDaemon>;
