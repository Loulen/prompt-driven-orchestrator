import { fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { announceHarnessCatalogueChanged } from "../harness/store/useHarnessCatalog";
import type { SettingsDaemon } from "../test/settingsDaemon";
import { close, flip, footer, go, help, marks, openSettings, page, row, section, startSettings, stopSettings } from "../test/settingsScreen";
import { at, click, look, pick, press, settle, shown, type, why } from "../test/steps";
import { forbid, held, refuse } from "../test/workspaceDaemon";
import { announcedSettings, announceSettingsWritten, SETTINGS_CHANGED } from "./store/useSettings";

/**
 * The settings of the instance: one form over several categories, read from the daemon,
 * saved in one request, and never lost to a refusal, a close or somebody else's write.
 */

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
});
afterEach(stopSettings);

const writes = () => daemon.sent(/^PUT \/settings /);
const stored = (values: Record<string, unknown>) => {
  for (const [name, value] of Object.entries(values)) daemon.state.knobs[name].stored = value;
};
const focused = () => (document.activeElement as HTMLElement).dataset.testid;
/** The rows edged as changed and not saved yet. */
const edged = () => [...document.querySelectorAll(".set-row[data-dirty=true] .set-row__name")].map((name) => name.textContent);

describe("what the form shows", () => {
  it("names every control, and describes a row only when it has more to say than its name", async () => {
    await openSettings();
    for (const category of ["general", "agents", "sandbox", "projects", "telemetry"]) {
      await go(category);
      const labels = [...document.querySelectorAll<HTMLLabelElement>("label[for]")].filter((label) => !document.getElementById(label.htmlFor));
      const nameless = [...document.querySelectorAll<HTMLInputElement>(".set-row :is(input, textarea)")].filter((field) => !field.labels?.length && !field.getAttribute("aria-label") && !field.getAttribute("aria-labelledby"));
      const misread = [...document.querySelectorAll(".set-row")].filter((row) => {
        const name = row.querySelector<HTMLElement>(".set-row__name")!;
        const more = name.title === name.textContent ? undefined : name.title;
        const by = row.getAttribute("aria-describedby");
        return (by === null ? undefined : (document.getElementById(by)?.textContent ?? "nothing")) !== more || row.querySelector('[id$="-tip"]')?.textContent !== more;
      });
      expect([category, labels.map((label) => label.textContent), nameless.map((field) => field.outerHTML), misread.map((row) => row.getAttribute("data-testid"))]).toEqual([category, [], [], []]);
    }
  });

  it("reads every value in force on opening, with where it comes from", async () => {
    await openSettings({ liveSessions: 3 });
    expect(["public-url", "runtime-limits", "runs"].map(section)).toEqual([
      [
        "Public URL",
        "Public URL‹Agents and pdo page mount print their links with it: http://localhost:5272/#/pages/my-page⏎Source: default, this machine's address and port.›",
        "{http://localhost:5272: (http://localhost:5272)}",
        "Pages domain‹Port mounts are served at their own address, like http://my-app.pages.localhost:5272. It needs a wildcard DNS record and certificate for *.pages.localhost: PDO does not check them.⏎Source: default, derived from the Public URL.›",
        "{pages.localhost: (pages.localhost)}",
        "http://my-app.pages.localhost:5272‹http://my-app.pages.localhost:5272›",
      ],
      [
        "Runtime limits",
        "Concurrent sessions‹Live node sessions on the daemon's machine; nodes on a provided Runner are not counted⏎Source: built-in default (20).›",
        "<bot> 3/20 {: 20}",
        "Reaper TTL‹Seconds after a node completes before its idle tmux session is reaped; the sweep runs every 60 s⏎Source: built-in default (3600 s).›",
        "{: 3600} s",
        "Guard timeout‹Hard timeout of a Trigger guard command⏎Source: built-in default (60 s).›",
        "{: 60} s",
        "Support agent idle timeout‹Seconds without input before the support agent asks “Still there?”; with no answer, it closes 60 s later⏎Source: built-in default (1800 s).›",
        "{: 1800} s",
        "Attachments per run‹Total size of the images and files attached to a Run; one file may use all of it⏎Source: built-in default (50 MB).›",
        "{: 50} MB",
      ],
      [
        "Runs",
        "Auto-name‹The manager names a Run started without a name; New Run and each Trigger can override it⏎Source: built-in default (on).›",
        "[on Auto-name]‹Auto-name›",
        "Auto-complete nodes‹When the agent has clearly finished its turn and the outputs validate⏎Source: built-in default (off).›",
        "[ Auto-complete nodes]‹Auto-complete nodes›",
        "Agent resolves comments‹A reply sent as resolved closes the review comment without a person confirming⏎Source: built-in default (off). Set PDO_REVIEW_AGENT_CAN_RESOLVE=true in the daemon's environment to change it; a stored value wins over both.›",
        "[ Agent resolves comments]‹Agent resolves comments›",
      ],
    ]);
    await go("agents");
    expect(["harness-models", "pipeline-manager", "skills"].map(section)).toEqual([
      [
        "Harness & models",
        "Instance default‹The instance tier: a profile, a custom combination; a node, a Run, a Project or a person's own default choose before it›",
        "[<icon> Inherit claude · — · — <chevron-down>]",
        "Default harness‹Every new node runs on it unless it pins its own; Default leaves it to the claude floor⏎Source: unset (the claude floor).›",
        "[Default (claude floor) <chevron-down>]",
        "Default model · claude‹The model a claude node launches with unless it sets its own; Default leaves it to your Claude account. Other harnesses: their Model rows⏎Source: your Claude account default (no --model).›",
        "[default model <chevron-down>]",
        "Model · claude‹The model a node runs with on this harness when it sets none; empty, the account default›",
        "{account default: (account default)}",
        "Model · opencode‹The model a node runs with on this harness when it sets none; empty, the account default›",
        "{account default: (account default)}",
      ],
      [
        "Pipeline Manager",
        "Start with each run‹Off, a Run starts without its manager; start one from the Manager tab⏎Source: built-in default (off) — runs start managerless.›",
        "[ Start with each run]‹Start with each run›",
        "Manager profile‹Follow the run mirrors the Run's harness; a profile pins the manager to its harness, model and effort⏎Source: unset — the manager follows the Run.›",
        "{setting-manager-profile: (Follow the run) | default}",
      ],
      [
        "Skills",
        "0 skills · 0 folders [<library>Skill bank]",
        "Instance skills‹Every node of every Run receives them›",
        "[<sparkles> Skills — Instance settings No skill <chevron-down>]",
      ],
    ]);
    await go("sandbox");
    expect(["runs-root", "sandbox"].map(section)).toEqual([
      [
        "Runs root",
        "<globe> Instance",
        "Runs root‹Where a new Run's folder goes: <root>/<repository>/<run id>/; empty, in the repository (<repo>/.pdo/runs)⏎Source: none set (each Run in its repository).›",
        "{Empty: in each repository, <repo>/.pdo/runs: (Empty: in each repository, <repo>/.pdo/runs)}",
        "<folder-tree> A new Run of <repo>: <repo>/.pdo/runs/<run id>/‹<repo>/.pdo/runs/<run id>/›",
        "<square-dashed> A Run without repository: ~/.pdo/runs/<run id>/work/‹~/.pdo/runs/<run id>/work/›",
        "<info> New Runs only: existing Runs keep their folder; .pdo/pipelines/ stays in the repository.",
      ],
      [
        "Default sandbox",
        "Default sandbox‹When neither the launch nor a Trigger picks one; off runs on the host, a staging profile in a Docker sandbox⏎Source: built-in default (off).›",
        "{setting-default-sandbox: (off (host)) | full (built-in) | minimal (built-in)}",
      ],
    ]);
    await go("projects");
    expect([section("clones-folder"), footer()]).toEqual([
      [
        "Clones folder",
        "Clones folder‹Each clone goes in <folder>/<repository name>; a URL already cloned reuses its clone⏎Source: built-in default (~/pdo/repos).›",
        "{~/pdo/repos: ~/pdo/repos}",
      ],
      null,
    ]);
  });

  it("names a stored value, an environment variable and the one it hides", async () => {
    const { knobs } = daemon.state;
    stored({ guard_timeout_secs: 90, pages_domain: "p.example", default_model: "opus", manager_profile: "default", autocomplete_turn_end: true, runs_root: "/mnt/runs", clones_folder: "/srv/clones" });
    knobs.guard_timeout_secs.env = 1500;
    knobs.pages_domain.env = "env.example";
    knobs.session_cap.env = 30;
    knobs.public_url.env = "https://env.example";
    knobs.default_harness.env = "opencode";
    knobs.default_auto_name.env = false;
    knobs.default_sandbox.env = "team";
    daemon.state.harnessModels = { claude: "sonnet" };
    const projects = [{ id: "p1", name: "Shop", members: ["/home/me/code/shop"], primary_repo: "/home/me/code/shop" }];
    await openSettings({ projects: { projects, runs: [], onChanged: () => {} } as never });
    expect([section("public-url"), ...["session-cap", "guard-timeout", "default-auto-name", "autocomplete-turn-end"].map((id) => [row(id), help(id)])]).toEqual([
      [
        "Public URL",
        "Public URL‹Agents and pdo page mount print their links with it: https://env.example/#/pages/my-page⏎Source: environment variable PDO_PUBLIC_URL.›",
        "{https://env.example: (https://env.example)}",
        "Pages domain‹Port mounts are served at their own address, like https://my-app.p.example. It needs a wildcard DNS record and certificate for *.p.example: PDO does not check them.⏎Source: stored setting (overrides PDO_PAGES_DOMAIN and the default). Env PDO_PAGES_DOMAIN=env.example is set but overridden.›",
        "{env.example: p.example}",
        "https://my-app.p.example‹https://my-app.p.example›",
      ],
      [
        "<bot> 0/30 {: 30} Above 20: tmux may collapse",
        "Live node sessions on the daemon's machine; nodes on a provided Runner are not counted\nSource: env PDO_SESSION_CAP=30.",
      ],
      ["{: 90} s", "Hard timeout of a Trigger guard command\nSource: stored value (wins). Env PDO_GUARD_TIMEOUT_MS=1500 ms is set but overridden."],
      ["[ Auto-name]", "The manager names a Run started without a name; New Run and each Trigger can override it\nSource: env PDO_DEFAULT_AUTO_NAME=off."],
      [
        "[on Auto-complete nodes]",
        "When the agent has clearly finished its turn and the outputs validate\nSource: stored value (on). Overrides env and default.",
      ],
    ]);
    await go("agents");
    expect(["default-harness", "default-model", "manager-profile"].map((id) => [row(id), help(id)])).toEqual([
      [
        "[opencode <chevron-down>]",
        "Every new node runs on it unless it pins its own; Default leaves it to the claude floor\nSource: env PDO_DEFAULT_HARNESS=opencode.",
      ],
      [
        "[opus <chevron-down>]",
        "The model a claude node launches with unless it sets its own; Default leaves it to your Claude account. Other harnesses: their Model rows\nSource: stored value (overrides env and account default).",
      ],
      [
        "{setting-manager-profile: Follow the run | (default)}",
        "Follow the run mirrors the Run's harness; a profile pins the manager to its harness, model and effort\nSource: stored value (pins the manager to « default »).",
      ],
    ]);
    await go("sandbox");
    expect([section("runs-root"), row("default-sandbox"), help("default-sandbox")]).toEqual([
      [
        "Runs root",
        "<globe> Instance",
        "Runs root‹Where a new Run's folder goes: <root>/<repository>/<run id>/; empty, in the repository (<repo>/.pdo/runs)⏎Source: stored setting.›",
        "{Empty: in each repository, <repo>/.pdo/runs: /mnt/runs}",
        "<folder-tree> A new Run of shop: /mnt/runs/shop/<run id>/‹/mnt/runs/shop/<run id>/›",
        "<square-dashed> A Run without repository: /mnt/runs/<run id>/work/‹/mnt/runs/<run id>/work/›",
        "<info> New Runs only: existing Runs keep their folder; .pdo/pipelines/ stays in the repository.",
      ],
      "{setting-default-sandbox: off (host) | full (built-in) | minimal (built-in) | (team (missing))} env: no staging profile named `team`",
      "When neither the launch nor a Trigger picks one; off runs on the host, a staging profile in a Docker sandbox\nSource: env PDO_DEFAULT_SANDBOX=team.",
    ]);
    await go("projects");
    expect(section("clones-folder")).toEqual([
      "Clones folder",
      "Clones folder‹Each clone goes in <folder>/<repository name>; a URL already cloned reuses its clone⏎Source: stored setting.›",
      "{~/pdo/repos: /srv/clones}",
    ]);
    // The home folder is the daemon's.
    expect(page("projects")!.find((line) => line.includes("<folder-git2>"))!.split(" [")[0]).toBe("<folder-git2> ~/code /shop");
  });

  it("waits for the daemon, then says a refusal in place of the values", async () => {
    const answer = held(daemon.settings());
    daemon.on("GET /settings", answer.answer);
    const settings = await openSettings();
    const places = async () => {
      const seen: unknown[] = [];
      for (const category of ["general", "agents", "sandbox", "projects", "telemetry", "diagnostics"]) {
        await go(category);
        seen.push([category, page(category)!.filter((line) => /Loading|admin/.test(line))]);
      }
      return seen;
    };
    expect(await places()).toEqual([
      ["general", ["<loader-circle> Loading…"]],
      ["agents", ["<loader-circle> Loading…"]],
      ["sandbox", ["<loader-circle> Loading…"]],
      ["projects", ["<loader-circle> Loading…"]],
      ["telemetry", ["<loader-circle> Loading…"]],
      ["diagnostics", ["<loader-circle> Loading…"]],
    ]);
    settings.unmount();
    answer.release();
    await settle();
    daemon.on("GET /settings", forbid("Only an admin reads these settings."));
    await openSettings();
    expect(await places()).toEqual([
      ["general", ["<lock> Only an admin reads these settings."]],
      ["agents", ["<lock> Only an admin reads these settings."]],
      ["sandbox", ["<lock> Only an admin reads these settings."]],
      ["projects", ["<lock> Only an admin reads these settings."]],
      ["telemetry", ["<lock> Only an admin reads these settings."]],
      ["diagnostics", ["<lock> Only an admin reads these settings."]],
    ]);
    // Ctrl+S has nothing to send, and the rest of Settings is there.
    await press("s", { ctrlKey: true });
    await go("appearance");
    expect([writes(), footer(), page("appearance")!.length > 100]).toEqual([[], null, true]);
  });
});

describe("saving", () => {
  it("sends in one request what changed across the categories, and says it", async () => {
    const heard: unknown[] = [];
    const hear = (event: Event) => heard.push(announcedSettings(event)?.session_cap.effective);
    window.addEventListener(SETTINGS_CHANGED, hear);
    const settings = await openSettings({ liveSessions: 3 });
    await type("setting-session-cap", "25");
    await flip("default-auto-name");
    await type("setting-public-url", " https://pdo.example.net/ ");
    await type("setting-pages-domain", "Pages.example.net.");
    expect([marks(), edged(), footer(), section("public-url"), row("session-cap"), row("default-auto-name")]).toEqual([
      ["category general", "section public-url", "section runtime-limits", "section runs"],
      ["Public URL", "Pages domain", "Concurrent sessions", "Auto-name"],
      ["4 unsaved [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"],
      [
        "Public URL",
        "‹Unsaved changes›",
        "Public URL‹Agents and pdo page mount print their links with it: https://pdo.example.net/#/pages/my-page⏎Source: default, this machine's address and port.›",
        "{http://localhost:5272: https://pdo.example.net/}",
        "Pages domain‹Port mounts are served at their own address, like http://my-app.pages.example.net:5272. It needs a wildcard DNS record and certificate for *.pages.example.net: PDO does not check them.⏎Source: default, derived from the Public URL.›",
        "{pages.localhost: Pages.example.net.}",
        "http://my-app.pages.example.net:5272‹http://my-app.pages.example.net:5272›",
      ],
      "<bot> 3/25 {: 25} Above 20: tmux may collapse",
      "[ Auto-name]",
    ]);
    // Another shortcut stays the browser's, and saves nothing.
    expect([await press("c", { ctrlKey: true }), writes()]).toEqual([true, []]);
    await go("sandbox");
    await type("setting-runs-root", "/mnt/runs/");
    await type("setting-default-sandbox", "minimal");
    expect([marks(), section("runs-root")!.slice(3)]).toEqual([
      ["category general", "category sandbox", "section runs-root", "section sandbox"],
      [
        "{Empty: in each repository, <repo>/.pdo/runs: /mnt/runs/}",
        "<folder-tree> A new Run of <repo>: /mnt/runs/<repo>/<run id>/‹/mnt/runs/<repo>/<run id>/›",
        "<square-dashed> A Run without repository: /mnt/runs/<run id>/work/‹/mnt/runs/<run id>/work/›",
        "<info> New Runs only: existing Runs keep their folder; .pdo/pipelines/ stays in the repository.",
      ],
    ]);
    await go("projects");
    await type("setting-clones-folder", "/srv/clones");
    await go("agents");
    await type("setting-default-model-opencode", "gpt-5");
    await flip("manager-enabled");
    await type("setting-manager-profile", "default");
    // Every row changed is edged, whatever its category.
    expect(edged()).toEqual(["Public URL", "Pages domain", "Concurrent sessions", "Auto-name", "Model · opencode", "Start with each run", "Manager profile", "Runs root", "Default sandbox", "Clones folder"]);
    // An « s » typed in a field is a letter.
    expect([await press("s"), writes()]).toEqual([true, []]);
    expect([await press("s", { ctrlKey: true }), writes()]).toEqual([
      false,
      ["PUT /settings {\"session_cap\":25,\"default_harness_model\":{\"opencode\":\"gpt-5\"},\"default_sandbox\":\"minimal\",\"default_auto_name\":false,\"manager_enabled\":true,\"manager_profile\":\"default\",\"public_url\":\"https://pdo.example.net/\",\"pages_domain\":\"Pages.example.net.\",\"clones_folder\":\"/srv/clones\",\"runs_root\":\"/mnt/runs\"}"],
    ]);
    expect([settings.asked(), heard, marks(), footer()]).toEqual([["saved"], [25], [], ["Saved [off SaveCtrl S]‹Save (Ctrl+S)›"]]);
    await settle(1999);
    expect(shown("settings-footer")).toBe(true);
    await settle(1);
    expect(footer()).toBeNull();
    // What was stored is now what the form starts from.
    expect([(at("setting-default-model-opencode") as HTMLInputElement).value, row("manager-enabled"), row("manager-profile")]).toEqual(["gpt-5", "[on Start with each run]", "{setting-manager-profile: Follow the run | (default)}"]);
    await go("general");
    expect([section("public-url"), row("session-cap")]).toEqual([
      [
        "Public URL",
        "Public URL‹Agents and pdo page mount print their links with it: https://pdo.example.net/#/pages/my-page⏎Source: stored setting (overrides PDO_PUBLIC_URL and the default).›",
        "{http://localhost:5272: https://pdo.example.net}",
        "Pages domain‹Port mounts are served at their own address, like https://my-app.pages.example.net. It needs a wildcard DNS record and certificate for *.pages.example.net: PDO does not check them.⏎Source: stored setting (overrides PDO_PAGES_DOMAIN and the default).›",
        "{pages.localhost: pages.example.net}",
        "https://my-app.pages.example.net‹https://my-app.pages.example.net›",
      ],
      "<bot> 3/25 {: 25} Above 20: tmux may collapse",
    ]);
    // A change right after a save takes the « Saved » away.
    await flip("autocomplete-turn-end");
    await click("settings-save");
    await flip("autocomplete-turn-end");
    expect([writes(), footer()]).toEqual([["PUT /settings {\"autocomplete_turn_end\":true}"], ["1 unsaved [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"]]);
    // Off is a value to store: it holds over the environment.
    await click("settings-save");
    expect(writes()).toEqual(["PUT /settings {\"autocomplete_turn_end\":false}"]);
    // Two saves in a row: the word stays two seconds after the last one.
    await settle(1500);
    await flip("autocomplete-turn-end");
    await click("settings-save");
    await settle(1500);
    expect(footer()).toEqual(["Saved [off SaveCtrl S]‹Save (Ctrl+S)›"]);
    await settle(500);
    expect(footer()).toBeNull();
    window.removeEventListener(SETTINGS_CHANGED, hear);
  });

  it("takes what is picked in the menus, and gives each one back to its default", async () => {
    const { state } = daemon;
    // `copilot` has a model but no row here: it is kept as it is (#616).
    state.harnessModels = { copilot: "gpt-5.2", opencode: "glm-5" };
    state.skills = { skills: [{ id: "sk-1", name: "tdd", description: "test first", folder_id: null, locked: false, created_at: "", updated_at: "" }], folders: [], root_path: "/home/me/.pdo/skills" } as never;
    await openSettings();
    await flip("review-agent-can-resolve");
    await go("agents");
    expect(at("setting-default-model-opencode")).toHaveValue("glm-5");
    const skill = async () => {
      await click("instance-skill-selector");
      await click("instance-skill-selector-check-sk-1");
      await click("instance-skill-selector");
    };
    const rows = () => ["default-harness", "default-model", "instance-skills"].map(row);
    await pick("setting-default-harness-select", "setting-default-harness-select-option-opencode");
    await pick("default-model-trigger", "default-model-option-opus");
    await type("setting-default-model-opencode", "glm-6");
    await skill();
    const steps: unknown[] = [[rows(), marks(), edged()]];
    await click("settings-save");
    steps.push([writes(), rows(), edged()]);
    await pick("setting-default-harness-select", "setting-default-harness-select-option-inherit");
    await pick("default-model-trigger", "default-model-option-default");
    await type("setting-default-model-opencode", " ");
    await skill();
    await click("settings-save");
    steps.push([writes(), rows(), state.harnessModels]);
    expect(steps).toEqual([
      [
        ["[opencode <chevron-down>]", "[opus <chevron-down>]", "[<sparkles> Skills — Instance settings 1 active skill <chevron-down>]"],
        ["category general", "category agents", "section harness-models", "section skills"],
        ["Agent resolves comments", "Default harness", "Default model · claude", "Model · opencode", "Instance skills"],
      ],
      [
        [
          "PUT /settings {\"default_model\":\"opus\",\"default_harness\":\"opencode\",\"skills\":[{\"id\":\"sk-1\",\"name\":\"tdd\"}],\"default_harness_model\":{\"copilot\":\"gpt-5.2\",\"opencode\":\"glm-6\"},\"review_agent_can_resolve\":true}",
        ],
        ["[opencode <chevron-down>]", "[opus <chevron-down>]", "[<sparkles> Skills — Instance settings 1 active skill <chevron-down>]"],
        [],
      ],
      [
        ["PUT /settings {\"default_model\":\"\",\"default_harness\":\"\",\"skills\":[],\"default_harness_model\":{\"copilot\":\"gpt-5.2\"}}"],
        ["[Default (claude floor) <chevron-down>]", "[default model <chevron-down>]", "[<sparkles> Skills — Instance settings No skill <chevron-down>]"],
        { copilot: "gpt-5.2" },
      ],
    ]);
  });

  it("keeps an invalid value out of the daemon and says what is wrong", async () => {
    await openSettings();
    await press("s", { ctrlKey: true });
    // A number, not a text that looks like one: a field of figures.
    expect(at("setting-session-cap")).toHaveValue(20);
    await type("setting-session-cap", "0");
    await type("setting-reaper-ttl", "1.5");
    await type("setting-guard-timeout", "601");
    await type("setting-support-idle-timeout", "");
    await type("setting-max-attachments-mb", "5000");
    expect(["session-cap", "reaper-ttl", "guard-timeout", "support-idle-timeout", "max-attachments-mb"].map(row)).toEqual([
      "<bot> 0/20 <circle-x>≥ 1 {bad : 0}",
      "<circle-x>≥ 1 {bad : 1.5} s",
      "<circle-x>1–600 {bad : 601} s",
      "<circle-x>≥ 1 {bad : ()} s",
      "<circle-x>1–4096 {bad : 5000} MB",
    ]);
    expect(screen.getAllByRole("alert").map((alert) => alert.textContent)).toEqual(["≥ 1", "≥ 1", "1–600", "≥ 1", "1–4096"]);
    await click("settings-save");
    expect([footer(), focused()]).toEqual([
      ["5 unsaved <circle-x>Session cap must be a whole number ≥ 1.‹Session cap must be a whole number ≥ 1.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"],
      "settings-save",
    ]);
    // Discard goes back to what is stored, and the focus to the search.
    await click("settings-discard");
    expect([footer(), focused(), row("session-cap")]).toEqual([null, "settings-search", "<bot> 0/20 {: 20}"]);
    // A wrong address holds Save back before it is pressed.
    await type("setting-public-url", "pdo.example.net/x");
    await type("setting-pages-domain", "https://x");
    expect([row("public-url"), row("pages-domain"), footer(), await why("settings-save")]).toEqual([
      "<circle-x>Origin only {bad http://localhost:5272: pdo.example.net/x}",
      "<circle-x>Domain only {bad pages.localhost: https://x} http://my-app.pages.localhost:5272",
      ["2 unsaved [Discard] [off SaveCtrl S]"],
      "Public URL must be an http:// or https:// origin (host and port, no path).",
    ]);
    await press("s", { metaKey: true });
    await click("settings-save");
    expect(focused()).toBe("settings-save");
    await click("settings-discard");
    await go("sandbox");
    await type("setting-runs-root", "runs");
    expect(section("runs-root")!.slice(3)).toEqual([
      "<circle-x>~/ or /‹An absolute path, or one starting with ~/› {bad Empty: in each repository, <repo>/.pdo/runs: runs}",
      "<folder-tree> A new Run of <repo>: <repo>/.pdo/runs/<run id>/‹<repo>/.pdo/runs/<run id>/›",
      "<square-dashed> A Run without repository: ~/.pdo/runs/<run id>/work/‹~/.pdo/runs/<run id>/work/›",
      "<info> New Runs only: existing Runs keep their folder; .pdo/pipelines/ stays in the repository.",
    ]);
    await click("settings-save");
    expect(footer()).toEqual([
      "1 unsaved <circle-x>Runs root must be an absolute path or start with ~/.‹Runs root must be an absolute path or start with ~/.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›",
    ]);
    await click("settings-discard");
    await go("projects");
    await type("setting-clones-folder", "clones");
    await click("settings-save");
    expect([row("clones-folder"), footer(), writes()]).toEqual([
      "<circle-x>~/ or / {bad ~/pdo/repos: clones}",
      ["1 unsaved <circle-x>Clones folder must be an absolute path or start with ~/.‹Clones folder must be an absolute path or start with ~/.› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"],
      [],
    ]);
  });

  it("keeps the edits when the daemon refuses, and sends them once more on demand", async () => {
    const settings = await openSettings();
    await type("setting-reaper-ttl", "10");
    const answer = held(daemon.settings());
    daemon.on("PUT /settings", answer.answer);
    await click("settings-save");
    await press("s", { ctrlKey: true });
    expect([footer(), writes()]).toEqual([["1 unsaved [Discard] [off <loader-circle>Saving…]‹Save (Ctrl+S)›"], ["PUT /settings {\"reaper_ttl_secs\":10}"]]);
    daemon.on("PUT /settings", refuse("reaper_ttl_secs must be at least 60", 400));
    answer.release();
    await settle();
    settings.asked();
    await type("setting-reaper-ttl", "11");
    await press("s", { ctrlKey: true });
    expect([footer(), focused(), row("reaper-ttl"), settings.asked()]).toEqual([
      ["1 unsaved <circle-x>reaper_ttl_secs must be at least 60‹reaper_ttl_secs must be at least 60› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"],
      "settings-save",
      "{: 11} s",
      [],
    ]);
  });

  it("holds Save back while the default sandbox names a staging profile that is gone", async () => {
    stored({ default_sandbox: "team", manager_profile: "Reviewer" });
    await openSettings();
    await go("sandbox");
    expect([row("default-sandbox"), footer()]).toEqual([
      "{setting-default-sandbox: off (host) | full (built-in) | minimal (built-in) | (team (missing))} stored: no staging profile named `team`",
      ["[SaveCtrl S]‹Save (Ctrl+S)›"],
    ]);
    await click("settings-save");
    expect([footer(), writes()]).toEqual([
      ["<circle-x>No staging profile named `team` any more. Pick another one (or `off`) — a Run that falls back to a missing profile fails at launch.‹No staging profile named `team` any more. Pick another one (or `off`) — a Run that falls back to a missing profile fails at launch.› [SaveCtrl S]‹Save (Ctrl+S)›"],
      [],
    ]);
    await type("setting-default-sandbox", "off");
    await click("settings-save");
    expect([row("default-sandbox"), writes()]).toEqual(["{setting-default-sandbox: (off (host)) | full (built-in) | minimal (built-in)}", ["PUT /settings {\"default_sandbox\":\"off\"}"]]);
    // The manager's profile is told as gone too, but does not stop anything: it follows the Run.
    await go("agents");
    expect(row("manager-profile")).toEqual("{setting-manager-profile: Follow the run | default | (Reviewer (missing))} « Reviewer » is gone: follows the run");
    await type("setting-manager-profile", "");
    await click("settings-save");
    expect([row("manager-profile"), writes()]).toEqual(["{setting-manager-profile: (Follow the run) | default}", ["PUT /settings {\"manager_profile\":\"\"}"]]);
  });

  it("takes what is written elsewhere under the edit in progress (CORE-232)", async () => {
    await openSettings();
    await type("setting-session-cap", "7");
    stored({ session_cap: 12, reaper_ttl_secs: 99 });
    const heard = vi.fn();
    window.addEventListener(SETTINGS_CHANGED, heard);
    announceSettingsWritten();
    await settle();
    expect([row("session-cap"), row("reaper-ttl"), marks()]).toEqual(["<bot> 0/7 {: 7}", "{: 99} s", ["category general", "section runtime-limits"]]);
    // The rest of the page hears of it too: the cap of the status bar reads it from there.
    expect(heard).toHaveBeenCalledTimes(1);
    window.removeEventListener(SETTINGS_CHANGED, heard);
    // A probe of the models reads the settings again too.
    stored({ guard_timeout_secs: 33 });
    announceHarnessCatalogueChanged();
    await settle();
    expect([row("session-cap"), row("guard-timeout")]).toEqual(["<bot> 0/7 {: 7}", "{: 33} s"]);
    daemon.on("GET /settings", refuse("down", 500));
    announceSettingsWritten();
    await settle();
    expect(row("session-cap")).toEqual("<bot> 0/7 {: 7}");
  });
});

describe("closing", () => {
  const dialog = () => look("settings-confirm-close");

  it("closes at once when nothing is left to save", async () => {
    const settings = await openSettings();
    // What the device or the person keeps is saved already.
    await go("appearance");
    await flip("compact-nodes");
    await flip("tabs-disabled");
    await flip("tabs-disabled");
    expect([marks(), footer()]).toEqual([[], null]);
    await press("Escape");
    expect(settings.asked()).toEqual(["closed"]);
    await close();
    await settings.set({ closeRequest: 1 });
    expect(settings.asked()).toEqual(["closed", "closed"]);
    // The same request drawn again is not another one.
    await settings.set({ closeRequest: 1, liveSessions: 2 });
    expect(settings.asked()).toEqual([]);
  });

  it("asks before dropping changes, and names where they are", async () => {
    const settings = await openSettings();
    await type("setting-session-cap", "7");
    await press("Escape");
    expect([dialog(), focused(), settings.asked()]).toEqual([
      [
        "Close settings?‹Close settings?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "1 unsaved change",
        "General › Runtime limits",
        "[Keep editing] [Discard] [Save & close]",
      ],
      "settings-confirm-keep",
      [],
    ]);
    // The shortcut does not save behind the question.
    await press("s", { ctrlKey: true });
    await click("settings-confirm-keep");
    expect([dialog(), row("session-cap"), settings.asked(), writes()]).toEqual([null, "<bot> 0/7 {: 7}", ["stays open"], []]);
    await flip("default-auto-name");
    await go("telemetry");
    await flip("telemetry-otlp");
    await settings.set({ closeRequest: 1 });
    expect(dialog()).toEqual([
      "Close settings?‹Close settings?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "3 unsaved changes",
      "General › Runtime limits, General › Runs, Telemetry › OTLP export",
      "[Keep editing] [Discard] [Save & close]",
    ]);
    await press("Escape");
    expect([dialog(), settings.asked()]).toEqual([null, ["stays open"]]);
    await press("Escape");
    await click("settings-confirm-discard");
    expect([dialog(), settings.asked(), marks(), writes()]).toEqual([null, ["closed"], [], []]);
  });

  it("saves then closes, or stays open on what the daemon refused", async () => {
    const settings = await openSettings();
    await type("setting-session-cap", "7");
    await press("Escape");
    daemon.on("PUT /settings", refuse("the database is locked", 500));
    await click("settings-confirm-save-close");
    expect([dialog(), footer(), settings.asked()]).toEqual([null, ["1 unsaved <circle-x>the database is locked‹the database is locked› [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"], ["stays open"]]);
    daemon = startSettings();
    await press("Escape");
    const answer = held(daemon.settings());
    daemon.on("PUT /settings", answer.answer);
    await click("settings-confirm-save-close");
    expect(look("settings-confirm-save-close")).toEqual(["[off <loader-circle>Saving…]"]);
    answer.release();
    await settle();
    expect([dialog(), settings.asked()]).toEqual([null, ["saved", "closed"]]);
  });

  it("does what waited for the close once closed, and forgets it when the user stays", async () => {
    const settings = await openSettings();
    await type("setting-session-cap", "7");
    await click("tutorials-start-overview");
    await click("settings-confirm-keep");
    expect(settings.asked()).toEqual(["stays open"]);
    await press("Escape");
    await click("settings-confirm-discard");
    expect(settings.asked()).toEqual(["closed"]);
    await click("tutorials-start-overview");
    expect(settings.asked()).toEqual(["closed", "start tour \"overview\""]);
  });

  it("opens again on what is stored, not on what was left", async () => {
    const settings = await openSettings();
    await go("agents");
    await settings.set({ open: false });
    expect(shown("settings-surface")).toBe(false);
    stored({ session_cap: 12 });
    await settings.set({ closeRequest: 1 });
    await settings.set({ open: true });
    expect([settings.asked(), look("settings-header-category"), row("session-cap")]).toEqual([[], ["Agents‹Agents›"], "<bot> 0/12 {: 12}"]);
  });
});

describe("the rights (CORE-248)", () => {
  it("greys every field of the instance with the daemon's sentence, and only those", async () => {
    daemon.state.denied["instance_settings update"] = "Only an admin changes these settings.";
    await openSettings();
    const locked: unknown[] = [];
    const sentences = new Set<string | null>();
    const hovered = async (field: HTMLElement) => {
      fireEvent.pointerEnter(field);
      fireEvent.pointerMove(field);
      await settle(1000);
      const sentence = screen.queryByRole("tooltip")?.textContent ?? null;
      fireEvent.pointerLeave(field);
      await settle(1000);
      return sentence;
    };
    for (const category of ["general", "appearance", "notifications", "agents", "sandbox", "projects", "telemetry", "system", "diagnostics"]) {
      await go(category);
      const rows = [...at(`settings-page-${category}`).querySelectorAll<HTMLElement>(".set-row")];
      const isLocked = (row: HTMLElement) => row.querySelector("fieldset:disabled") !== null;
      const name = (row: HTMLElement) => row.querySelector(".set-row__name")!.textContent;
      for (const row of rows.filter(isLocked)) sentences.add(await hovered(row.querySelector("fieldset")!));
      locked.push([category, rows.filter(isLocked).map(name).join(", "), `${rows.filter((row) => !isLocked(row)).length} free`]);
    }
    expect(locked).toEqual([
      [
        "general",
        "Public URL, Pages domain, Concurrent sessions, Reaper TTL, Guard timeout, Support agent idle timeout, Attachments per run, Auto-name, Auto-complete nodes, Agent resolves comments",
        "2 free",
      ],
      ["appearance", "", "52 free"],
      ["notifications", "", "3 free"],
      [
        "agents",
        "Instance default, Default harness, Default model · claude, Model · claude, Model · opencode, Start with each run, Manager profile, Instance skills",
        "3 free",
      ],
      ["sandbox", "Runs root, Default sandbox", "4 free"],
      ["projects", "Clones folder", "0 free"],
      ["telemetry", "Export over OTLP, Collector endpoint, Headers, Expose /metrics, Include the Actor", "0 free"],
      ["system", "", "0 free"],
      ["diagnostics", "", "1 free"],
    ]);
    expect([...sentences]).toEqual(["Only an admin changes these settings."]);
    await go("general");
    await type("setting-session-cap", "7");
    await flip("default-auto-name");
    await press("s", { ctrlKey: true });
    expect([marks(), footer(), writes()]).toEqual([[], null, []]);
  });
});
