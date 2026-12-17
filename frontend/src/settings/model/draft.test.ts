import { describe, expect, it } from "vitest";
import { buildPatch, computeDirty, invalidAddress, isClonesFolder, isPublicUrl, isRunsRoot, missingDefaultProfile, seedFrom } from "./draft";
import type { InstanceSettings } from "./settings";

const field = <T,>(effective: T, fallback: T) => ({
  effective,
  source: "default" as const,
  stored: null,
  env: null,
  default: fallback,
});

function settings(): InstanceSettings {
  return {
    session_cap: field(20, 20),
    reaper_ttl_secs: field(3600, 3600),
    guard_timeout_secs: field(60, 60),
    max_attachments_mb: field(50, 50),
    public_url: field("http://localhost:5272", "http://localhost:5272"),
    default_model: field<string | null>(null, null),
    default_harness: field<string | null>(null, null),
    default_harness_model: { effective: {}, stored: {} },
    default_sandbox: { ...field("off", "off"), reason: null },
    sandbox_profiles: [
      { name: "full", virtual: true },
      { name: "minimal", virtual: true },
    ],
    sandbox_docker: { available: true, reason: null, checked_at: "t" },
    home: "/home/user",
    autocomplete_turn_end: field(false, false),
    default_auto_name: field(true, true),
    auto_fail: field(false, false),
    update_check: field(true, true),
    review_agent_can_resolve: field(false, false),
    manager_enabled: field(false, false),
    manager_profile: field<string | null>(null, null),
    updated_at: "t",
  } as unknown as InstanceSettings;
}

describe("the instance form's draft", () => {
  it("says why a Public URL or a Pages domain typed cannot be saved, nothing for an empty one", () => {
    const loaded = settings();
    const seeded = seedFrom(loaded);
    expect(invalidAddress(seeded, loaded)).toBeNull();
    expect(invalidAddress({ ...seeded, publicUrl: "pdo.example.net" }, loaded)).toMatch(/Public URL/);
    expect(invalidAddress({ ...seeded, pagesDomain: "https://x" }, loaded)).toMatch(/domain only/);
    expect(invalidAddress({ ...seeded, pagesDomain: "pages.example.net." }, loaded)).toBeNull();
  });

  it("is clean when seeded from the settings, and sends nothing", () => {
    const loaded = settings();
    const values = seedFrom(loaded);
    const dirty = computeDirty(values, loaded);
    expect(dirty.size).toBe(0);
    expect(buildPatch(values, loaded, dirty)).toEqual({ patch: {} });
  });

  it("sends only what changed, in the wire form the daemon stores", () => {
    const loaded = settings();
    const values = {
      ...seedFrom(loaded),
      capStr: "4",
      defaultAutoName: false,
      managerProfile: " Reviewer ",
      harnessModels: { claude: " opus ", opencode: "" },
    };
    const dirty = computeDirty(values, loaded);
    expect([...dirty].sort()).toEqual(
      ["default-auto-name", "harness-models", "manager-profile", "session-cap"].sort(),
    );
    expect(buildPatch(values, loaded, dirty)).toEqual({
      patch: {
        session_cap: 4,
        default_auto_name: false,
        manager_profile: "Reviewer",
        default_harness_model: { claude: "opus" },
      },
    });
  });

  it("refuses an out-of-range knob by name", () => {
    const loaded = settings();
    const values = { ...seedFrom(loaded), guardStr: "601" };
    expect(buildPatch(values, loaded, computeDirty(values, loaded))).toEqual({
      error: "Guard timeout must be a whole number between 1 and 600 seconds.",
    });
  });

  it("refuses a default sandbox naming a profile that is gone", () => {
    const loaded = settings();
    const values = { ...seedFrom(loaded), defaultSandbox: "team" };
    expect(missingDefaultProfile(values, loaded)).toBe(true);
    const built = buildPatch(values, loaded, computeDirty(values, loaded));
    expect("error" in built && built.error).toMatch(/No staging profile named `team`/);
    expect(missingDefaultProfile({ ...values, defaultSandbox: "minimal" }, loaded)).toBe(false);
  });
});

describe("the Public URL in the draft (CORE-83)", () => {
  it("is dirty against the stored value, sent trimmed, cleared with an empty string", () => {
    const loaded = settings();
    const values = { ...seedFrom(loaded), publicUrl: " https://pdo.example.net " };
    const dirty = computeDirty(values, loaded);
    expect(dirty.has("public-url")).toBe(true);
    expect(buildPatch(values, loaded, dirty)).toEqual({ patch: { public_url: "https://pdo.example.net" } });

    const stored = { ...loaded, public_url: { ...loaded.public_url, stored: "https://a", effective: "https://a" } };
    const cleared = { ...seedFrom(stored), publicUrl: "" };
    expect(buildPatch(cleared, stored, computeDirty(cleared, stored))).toEqual({ patch: { public_url: "" } });
  });

  it("refuses what the daemon would refuse", () => {
    for (const bad of ["pdo.example.net", "ftp://x", "https://x/?a=1", "https://x/#y", "https:// x", "https://x/pdo"]) {
      expect(isPublicUrl(bad)).toBe(false);
      const loaded = settings();
      const values = { ...seedFrom(loaded), publicUrl: bad };
      expect(buildPatch(values, loaded, computeDirty(values, loaded))).toHaveProperty("error");
    }
    expect(isPublicUrl("http://10.0.0.4:5272/")).toBe(true);
  });
});

describe("the clones folder in the draft (CORE-97)", () => {
  it("starts on the folder in force, sends a change trimmed, and goes back to the default when blank", () => {
    const loaded = settings();
    expect(seedFrom(loaded).clonesFolder).toBe("~/pdo/repos");
    expect(computeDirty(seedFrom(loaded), loaded).has("clones-folder")).toBe(false);
    // The default typed again, with a trailing slash, changes nothing.
    const same = { ...seedFrom(loaded), clonesFolder: " ~/pdo/repos/ " };
    expect(computeDirty(same, loaded).has("clones-folder")).toBe(false);

    const values = { ...seedFrom(loaded), clonesFolder: " /srv/clones/ " };
    const dirty = computeDirty(values, loaded);
    expect(dirty.has("clones-folder")).toBe(true);
    expect(buildPatch(values, loaded, dirty)).toEqual({ patch: { clones_folder: "/srv/clones" } });

    const stored = {
      ...loaded,
      clones_folder: { effective: "/srv/clones", source: "stored" as const, stored: "/srv/clones", env: null, default: "~/pdo/repos" },
    };
    expect(seedFrom(stored).clonesFolder).toBe("/srv/clones");
    const cleared = { ...seedFrom(stored), clonesFolder: "" };
    expect(buildPatch(cleared, stored, computeDirty(cleared, stored))).toEqual({ patch: { clones_folder: "" } });
  });

  it("refuses a relative folder", () => {
    expect(isClonesFolder("clones")).toBe(false);
    expect(isClonesFolder("~/x")).toBe(true);
    const loaded = settings();
    const values = { ...seedFrom(loaded), clonesFolder: "clones" };
    expect(buildPatch(values, loaded, computeDirty(values, loaded))).toHaveProperty("error");
  });
});

describe("the support agent's idle timeout in the draft", () => {
  const withIdle = () => ({ ...settings(), support_idle_timeout_secs: field(1800, 1800) }) as InstanceSettings;

  it("starts on the timeout in force, and sends a change", () => {
    const loaded = withIdle();
    const seeded = seedFrom(loaded);
    expect(seeded.supportIdleStr).toBe("1800");
    const values = { ...seeded, supportIdleStr: "60" };
    const dirty = computeDirty(values, loaded);
    expect([...dirty]).toEqual(["support-idle-timeout"]);
    expect(buildPatch(values, loaded, dirty)).toEqual({ patch: { support_idle_timeout_secs: 60 } });
  });

  it("refuses less than a second", () => {
    const loaded = withIdle();
    const values = { ...seedFrom(loaded), supportIdleStr: "0" };
    expect(buildPatch(values, loaded, computeDirty(values, loaded))).toEqual({
      error: "Support agent idle timeout must be a whole number ≥ 1 second.",
    });
  });

  it("is left alone by a daemon without it", () => {
    const loaded = settings();
    const values = seedFrom(loaded);
    expect(values.supportIdleStr).toBe("");
    expect(computeDirty(values, loaded).has("support-idle-timeout")).toBe(false);
    expect(buildPatch(values, loaded, computeDirty(values, loaded))).toEqual({ patch: {} });
  });
});


describe("the Runs root in the draft (CORE-383)", () => {
  it("starts empty when none is stored, sends a change trimmed, and clears when blank", () => {
    const loaded = settings();
    expect(seedFrom(loaded).runsRoot).toBe("");
    expect(computeDirty(seedFrom(loaded), loaded).has("runs-root")).toBe(false);
    // Blank (or spaces) with none stored changes nothing.
    const blank = { ...seedFrom(loaded), runsRoot: "  " };
    expect(computeDirty(blank, loaded).has("runs-root")).toBe(false);

    const values = { ...seedFrom(loaded), runsRoot: " /mnt/fast/pdo-runs/ " };
    const dirty = computeDirty(values, loaded);
    expect(dirty.has("runs-root")).toBe(true);
    expect(buildPatch(values, loaded, dirty)).toEqual({ patch: { runs_root: "/mnt/fast/pdo-runs" } });

    const stored = {
      ...loaded,
      runs_root: { effective: "~/pdo-runs", source: "stored" as const, stored: "~/pdo-runs", env: null, default: null },
    };
    expect(seedFrom(stored).runsRoot).toBe("~/pdo-runs");
    const same = { ...seedFrom(stored), runsRoot: "~/pdo-runs/" };
    expect(computeDirty(same, stored).has("runs-root")).toBe(false);
    const cleared = { ...seedFrom(stored), runsRoot: "" };
    expect(buildPatch(cleared, stored, computeDirty(cleared, stored))).toEqual({ patch: { runs_root: "" } });
  });

  it("refuses a relative root", () => {
    expect(isRunsRoot("runs")).toBe(false);
    expect(isRunsRoot("./runs")).toBe(false);
    expect(isRunsRoot("~/runs")).toBe(true);
    expect(isRunsRoot("/srv/runs/")).toBe(true);
    expect(isRunsRoot("")).toBe(true);
    const loaded = settings();
    const values = { ...seedFrom(loaded), runsRoot: "runs" };
    expect(buildPatch(values, loaded, computeDirty(values, loaded))).toEqual({
      error: "Runs root must be an absolute path or start with ~/.",
    });
  });
});
