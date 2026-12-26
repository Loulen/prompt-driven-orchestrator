import { useEffect, useState } from "react";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SectionProps } from "../shared/extensions/contract";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import type { DeclaredVar } from "../shared/generated/DeclaredVar";
import type { ProvisioningPlan } from "../shared/generated/ProvisioningPlan";
import type { ProvisioningRules } from "../shared/generated/ProvisioningRules";
import { clickBackdrop } from "../test/clickBackdrop";
import { seen } from "../test/seen";
import { held, refuse, workspaceDaemon, type Sent, type WorkspaceDaemon } from "../test/workspaceDaemon";
import EnvVarsEditor from "./components/envVars/EnvVarsEditor";
import PersistedProvisioningEditor from "./components/PersistedProvisioningEditor";
import ProjectEditModal from "./components/ProjectEditModal";
import ProvisioningRulesEditor from "./components/ProvisioningRulesEditor";
import type { EnvRow, InheritedVar } from "./model/envVars";
import type { Project } from "./model/project";

/**
 * What a Project gives to its sessions: its repositories, its declared variables (CORE-382)
 * and the files put in the worktrees, set in the Edit project window.
 */

const FRONT = "/home/me/front";
const BACK = "/home/me/back";
const project = (over: object = {}) =>
  ({ id: "p1", name: "Shop", harness: null, members: [FRONT], primary_repo: null, ...over }) as unknown as Project;
const variable = (name: string, value: string | null, secret = false): DeclaredVar => ({ name, value, secret });

let daemon: WorkspaceDaemon;
const settle = (ms = 0) => act(() => vi.advanceTimersByTimeAsync(ms));
const at = (testId: string) => screen.getByTestId(testId);
const click = async (testId: string) => {
  fireEvent.click(at(testId));
  await settle();
};
const type = (testId: string, value: string) => fireEvent.change(at(testId), { target: { value } });

beforeEach(() => {
  vi.useFakeTimers({ now: Date.parse("2026-09-18T12:00:00Z") });
  resetExtensions();
  daemon = workspaceDaemon({ projects: [project(), project({ id: "p2", name: "Other", members: [BACK] })] });
  daemon.on("GET /fs/browse", ({ query }: Sent) => ({ path: query.path ?? "/home/me", parent: null, entries: [], truncated: false, error: null }));
});
afterEach(() => {
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function edit(over: Partial<Parameters<typeof ProjectEditModal>[0]> = {}) {
  const said: string[] = [];
  const view = render(
    <ProjectEditModal
      initialProject={null}
      initialName="Shop"
      initialMemberPaths={[FRONT]}
      availableRepos={[FRONT, BACK]}
      projects={daemon.state.projects}
      home="/home/me"
      onClose={() => said.push("closed")}
      onSaved={(p) => said.push(`saved ${p?.id ?? "?"}`)}
      {...over}
    />,
  );
  await settle(1);
  daemon.sent();
  return { ...view, said: () => said.splice(0) };
}
const members = () => seen(at("project-members-list"), { titles: true });
const save = () => click("project-edit-save");
const problem = () => screen.queryByTestId("project-edit-error")?.textContent ?? null;
const memberRow = (path: string) => screen.getAllByTestId("project-member-row").find((r) => r.dataset.path === path)!;
const pickHarness = async (name: string) => {
  await click("project-harness-select");
  await click(`project-harness-select-option-${name}`);
};

// The sections of an extension, out of the test: the React compiler moves their callbacks to the top of
// the file, where a variable of the test does not exist.
const calls: unknown[] = [];
let refusal: Error | null = null;
const Attach = ({ entity, form }: SectionProps) => {
  useEffect(() => {
    const off = [form?.onSave((what) => void calls.push(what)), form?.onCancel(() => void calls.push("cancelled"))];
    return () => off.forEach((stop) => stop?.());
  }, [form]);
  return <p data-testid="section">{`${entity?.name} (${entity?.id ?? "new"})`}</p>;
};
const Refusing = ({ form }: SectionProps) => {
  useEffect(() => form?.onSave(() => (refusal ? Promise.reject(refusal) : undefined)), [form]);
  return null;
};

describe("the Edit project window", () => {
  it("creates a Project from its repositories, then gives it its settings", async () => {
    const modal = await edit();
    expect(screen.getByRole("dialog")).toHaveAccessibleName("New project");
    expect(screen.queryByTestId("provisioning-project")).toBeNull();
    expect(members()).toEqual([
      "{/home/me/back} ~ /back",
      "also in Other +1‹Also in Other›‹/home/me/back›",
      "{on /home/me/front} ~ /front",
      "also in Shop +1‹Also in Shop› default‹Default repository: New Run preselects it›‹/home/me/front›",
    ]);
    expect(at("project-edit-summary").parentElement).toHaveTextContent("1 repo · Applies to sessions launched after saving.");
    type("project-name-input", "  ");
    expect(at("project-edit-save")).toBeDisabled();
    type("project-name-input", " Front ");
    fireEvent.click(within(memberRow(BACK)).getByTestId("project-member-checkbox"));
    expect(at("project-edit-summary")).toHaveTextContent("2 repos");
    const made = held(project({ id: "p9", name: "Front", members: [FRONT, BACK] }));
    daemon.on("POST /projects", made.answer);
    daemon.state.projects.push(project({ id: "p9" }));
    await save();
    expect(at("project-edit-save")).toHaveTextContent("Saving…");
    await act(async () => made.release());
    await settle();
    // Nothing else was set: nothing else is written.
    expect([daemon.sent(), modal.said(), problem()]).toEqual([
      [`POST /projects {"name":"Front","members":["${FRONT}","${BACK}"]}`],
      ["saved p9", "closed"],
      null,
    ]);
  });

  it("keeps the Project it created when a later step is refused, and edits it on the next try", async () => {
    const modal = await edit();
    // Refused itself, the creation leaves nothing behind: the window still makes a new Project.
    daemon.on("POST /projects", refuse("front already belongs to Risk"));
    await save();
    expect([daemon.sent().length, modal.said(), problem()]).toEqual([1, [], "front already belongs to Risk"]);
    expect(screen.getByRole("dialog")).toHaveAccessibleName("New project");
    daemon.on("POST /projects", undefined);
    await pickHarness("opencode");
    await click("project-env-add");
    type("project-env-name-0", "TOKEN");
    type("project-env-value-0", "abc");
    daemon.on("PATCH /projects/p9", refuse("No such harness here"));
    await save();
    expect([daemon.sent(), modal.said(), problem()]).toEqual([
      [`POST /projects {"name":"Shop","members":["${FRONT}"]}`, 'PATCH /projects/p9 {"harness":"opencode"}'],
      ["saved ?"],
      "No such harness here",
    ]);
    expect(screen.getByRole("dialog")).toHaveAccessibleName("Edit project Shop");
    type("project-name-input", "Shop 2");
    expect(problem()).toBeNull();
    daemon.on("PATCH /projects/p9", project({ id: "p9" }));
    await save();
    expect([daemon.sent(), modal.said()]).toEqual([
      ['PATCH /projects/p9 {"name":"Shop 2","harness":"opencode"}', 'PUT /projects/p9/env [{"name":"TOKEN","value":"abc","secret":false}]'],
      ["saved p9", "closed"],
    ]);
  });

  it("writes only what changed in a Project, the default repository included", async () => {
    const current = project({ members: [FRONT, "/srv/old"], harness: "claude", agent_choice: { mode: "custom", harness: "claude", model: "opus" }, skills: [{ id: "s1", name: "tdd" }] });
    daemon.state.projects[0] = structuredClone(current);
    const modal = await edit({ initialProject: current, initialMemberPaths: current.members });
    expect(members()).toEqual([
      "{/home/me/back} ~ /back",
      "also in Other +1‹Also in Other›‹/home/me/back›",
      "{on /home/me/front} ~ /front",
      "default‹Default repository: New Run preselects it›‹/home/me/front›",
      "{on /srv/old} /srv /old",
      "[<star>Make default]‹Make it the default repository›‹/srv/old›",
    ]);
    // Its provisioning comes folded, and opens in the window.
    expect([at("provisioning-toggle").getAttribute("aria-expanded"), screen.queryByTestId("provisioning-body")]).toEqual(["false", null]);
    await click("provisioning-toggle");
    expect(screen.getByRole("dialog")).toContainElement(screen.getByLabelText("Copy patterns"));
    daemon.sent();
    await save();
    const patch = '{"name":"Shop","harness":"claude","agent_choice":{"mode":"custom","harness":"claude","model":"opus"}}';
    expect([daemon.sent(), modal.said()]).toEqual([[`PATCH /projects/p1 ${patch}`], ["saved p1", "closed"]]);
    modal.unmount();

    // Refused, nothing changed: there is nothing to read again.
    const refused = await edit({ initialProject: current, initialMemberPaths: current.members });
    daemon.on("PATCH /projects/p1", refuse("Front belongs to Risk"));
    await save();
    expect([refused.said(), problem()]).toEqual([[], "Front belongs to Risk"]);
    refused.unmount();
    daemon.on("PATCH /projects/p1", project());

    const again = await edit({ initialProject: current, initialMemberPaths: current.members });
    daemon.sent();
    const toggle = (path: string) => fireEvent.click(within(memberRow(path)).getByTestId("project-member-checkbox"));
    toggle(BACK);
    toggle("/srv/old");
    // What its rules put in place is previewed on the main repository, the one just chosen.
    const resolved = [at("provisioning-project").textContent];
    fireEvent.click(within(memberRow(FRONT)).getByTestId("project-member-make-primary"));
    resolved.push(at("provisioning-project").textContent);
    expect(resolved).toEqual(["Provisioningnone~/back", "Provisioningnone~/front"]);
    expect([members(), at("project-edit-summary").textContent]).toEqual([[
      "{on /home/me/back} ~ /back",
      "also in Other +1‹Also in Other› [<star>Make default]‹Make it the default repository›‹/home/me/back›",
      "{on /home/me/front} ~ /front",
      "default‹Default repository: New Run preselects it›‹/home/me/front›",
      "{/srv/old} /srv /old",
      "‹/srv/old›",
    ], "2 repos"]);
    fireEvent.keyDown(at("project-name-input"), { key: "Enter", ctrlKey: true });
    await settle();
    expect([daemon.sent(), again.said()]).toEqual([
      [
        `PATCH /projects/p1 ${patch}`,
        `POST /projects/p1/members {"path":"${BACK}"}`,
        'DELETE /projects/p1/members {"path":"/srv/old"}',
        `PATCH /projects/p1 {"primary_repo":"${FRONT}"}`,
      ],
      ["saved p1", "closed"],
    ]);
  });

  it("inherits the agent the instance is set to", async () => {
    const line = async (settings: object) => {
      daemon.on("GET /settings", settings);
      const { unmount } = await edit();
      const said = seen(at("project-agent-control"));
      unmount();
      return said;
    };
    expect([await line({ default_harness: { effective: "opencode" }, default_harness_model: { effective: { opencode: "gpt-5" } } }), await line({ agent_choice: { mode: "custom", harness: "claude", model: "opus", effort: "high" } })]).toEqual([
      ["[<icon> Inherit opencode · gpt-5 · — <chevron-down>]"],
      ["[<icon> Inherit claude · opus · high <chevron-down>]"],
    ]);
  });

  it("adds a folder of the disk once the daemon knows it is a repository", async () => {
    const modal = await edit({ availableRepos: [FRONT] });
    const add = async (answer: unknown) => {
      daemon.on("GET /repos/validate", answer);
      await click("project-add-local-folder");
      fireEvent.click(screen.getByRole("button", { name: "Add this repository" }));
      await settle();
      return [daemon.sent(/browse|validate/), problem(), screen.getAllByTestId("project-member-row").map((r) => r.dataset.path)];
    };
    const asked = ['GET /fs/browse {"path":"/home/me"}', 'GET /repos/validate {"path":"/home/me"}'];
    expect(await add({ valid: false })).toEqual([asked, "/home/me is not a git repository", [FRONT]]);
    expect(await add({ valid: false, error: "bare" })).toEqual([asked, "bare", [FRONT]]);
    expect(await add({ valid: true })).toEqual([asked, null, ["/home/me", FRONT]]);
    expect(within(memberRow("/home/me")).getByTestId("project-member-checkbox")).toBeChecked();
    expect(memberRow("/home/me").dataset.on).toBe("true");
    modal.unmount();
    await edit({ availableRepos: [], initialMemberPaths: [], browseRefused: "You can't browse." });
    expect(seen(at("project-members-list"))).toEqual(["No repository"]);
    expect(at("project-add-local-folder")).toHaveAttribute("aria-disabled", "true");
    await click("project-add-local-folder");
    expect(screen.queryByRole("button", { name: "Add this repository" })).toBeNull();
  });

  it("closes on Cancel, Escape and a click beside it, never on a click inside", async () => {
    const modal = await edit();
    clickBackdrop(at("project-edit-body"));
    expect(modal.said()).toEqual([]);
    await click("project-edit-cancel");
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    clickBackdrop(at("project-edit-modal"));
    await settle();
    expect([modal.said(), daemon.sent()]).toEqual([["closed", "closed", "closed"], []]);
    expect(at("project-harness-hidden")).toHaveAttribute("inert");
  });

  it("lets an extension's section follow the Project, save with it, and hold the window when it fails", async () => {
    setBundleLoader(async () => ({ Attach, Refusing }));
    const contributions = ["Attach", "Refusing"].map((component) => ({ location: "project/edit", id: component, label: "Demo", type: "section", component }));
    daemon.on("GET /ext", [
      { id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, locations: [], commands: [], contributions } },
    ]);
    const modal = await edit();
    await settle();
    expect(at("section")).toHaveTextContent("Shop (new)");
    type("project-name-input", "Front ");
    expect(at("section")).toHaveTextContent("Front (new)");
    refusal = new Error("no note");
    await save();
    expect([problem(), modal.said(), calls.splice(0)]).toEqual([
      "An extension section could not save: no note",
      ["saved p9"],
      [{ kind: "project", id: "p9", name: "Front", attributes: {} }],
    ]);
    expect(at("section")).toHaveTextContent("Front (p9)");
    await click("project-edit-cancel");
    expect([calls.splice(0), modal.said()]).toEqual([["cancelled"], ["closed"]]);
    refusal = null;
    await save();
    expect(modal.said()).toEqual(["saved p9", "closed"]);
    modal.unmount();
    calls.length = 0;
    await edit({ initialProject: project({ attributes: { "demo/x": "1" } }) });
    await settle();
    await save();
    expect(calls).toEqual([{ kind: "project", id: "p1", name: "Shop", attributes: { "demo/x": "1" } }]);
  });
});

describe("the variables of a Project", () => {
  const env = () => seen(at("project-env"), { titles: false });
  const open = () => edit({ initialProject: daemon.state.projects[0] });

  it("shows the instance's under its own, overrides one, and sends the stored secrets back untouched", async () => {
    daemon.state.env.instance = [variable("REGION", "eu"), variable("API_KEY", "k", true)];
    daemon.state.env.project.p1 = [variable("TOKEN", "t", true), variable("MODE", "dev")];
    const modal = await open();
    expect(env()).toEqual([
      "Name Value From",
      "{REGION (inherited): REGION} {REGION value (inherited): eu} instance [<plus> Override REGION in this project]",
      "{API_KEY (inherited): API_KEY} {API_KEY value (inherited): ••••••••} <eye-off: Secret> instance [<plus> Override API_KEY in this project]",
      "{Variable name: TOKEN} {TOKEN value: (••••••••)} [on <eye-off> Secret: never read back] project [<x> Remove]",
      "{Variable name: MODE} {MODE value: dev} [<eye> Mark as secret] project [<x> Remove]",
      "[<plus>Variable] Tokens: [{run_id}] [{node_id}] [{iter}] [{run_dir}] [{worktree}] [{repo}]",
    ]);
    await save();
    expect(daemon.sent(/PUT/)).toEqual([]); // the layer did not change
    modal.unmount();

    const again = await open();
    await click("project-env-override-REGION");
    type("project-env-value-2", "us");
    fireEvent.click(at("project-env-override-REGION"));
    expect(at("project-env-value-2")).toHaveFocus();
    await click("project-env-override-API_KEY");
    expect([at("project-env-error-3").textContent, at("project-edit-save")]).toEqual(["Type a value or remove the override", at("project-edit-save")]);
    expect(at("project-edit-save")).toBeDisabled();
    expect(at("project-env-inherited-API_KEY").dataset.overridden).toBe("true");
    await click("project-env-remove-3");
    await click("project-env-add"); // a blank line is not sent
    await save();
    expect([daemon.sent(/PUT/), again.said()]).toEqual([
      ['PUT /projects/p1/env [{"name":"TOKEN","value":null,"secret":true},{"name":"MODE","value":"dev","secret":false},{"name":"REGION","value":"us","secret":false}]'],
      ["saved p1", "closed"],
    ]);
  });

  it("marks a secret, refuses a wrong name, and holds the window on the daemon's refusal", async () => {
    const modal = await open();
    await click("project-env-add");
    type("project-env-name-0", "1X");
    expect(seen(at("project-env")).slice(1, -1)).toEqual([
      "{bad Variable name: 1X} {1X value: (value)} [<eye> Mark as secret] project [<x> Remove]",
      "`1X` is not a valid variable name (letters, digits and _, not starting with a digit)",
    ]);
    type("project-env-name-0", "KEY");
    await click("project-env-secret-0");
    expect(at("project-env-error-0")).toHaveTextContent("Type the secret's value");
    type("project-env-value-0", "s3cret");
    expect([(at("project-env-value-0") as HTMLInputElement).type, screen.queryByTestId("project-env-error-0")]).toEqual(["password", null]);
    daemon.on("PUT /projects/p1/env", refuse("KEY is reserved by the extension demo"));
    await save();
    expect([at("project-env-error").textContent, modal.said(), at("project-edit-save").textContent]).toEqual(["KEY is reserved by the extension demo", ["saved p1"], "SaveCtrl ↵"]);
    type("project-env-name-0", "KEY2");
    expect(screen.queryByTestId("project-env-error")).toBeNull();
    modal.unmount();

    // A layer is greyed until it is read, and never written over when it could not be.
    const answer = held(refuse("The vault is locked"));
    daemon.on("GET /projects/p1/env", answer.answer);
    daemon.state.env.instance = [variable("REGION", "eu")];
    const locked = await open();
    const greyed = [
      "Name Value From",
      "{REGION (inherited): REGION} {REGION value (inherited): eu} instance",
      "[off <plus>Variable] Tokens: [off {run_id}] [off {node_id}] [off {iter}] [off {run_dir}] [off {worktree}] [off {repo}]",
    ];
    expect([screen.queryByTestId("project-env-error"), env()]).toEqual([null, greyed]);
    await act(async () => answer.release());
    await settle();
    expect([at("project-env-error").textContent, env()]).toEqual(["The vault is locked", greyed]);
    await save();
    expect([daemon.sent(/PUT/), locked.said()]).toEqual([[], ["saved p1", "closed"]]);
  });

  it("types a token at the caret of the last value edited, for a Run too", () => {
    const inherited: InheritedVar[] = [{ name: "A", value: "1", secret: false, layer: "project" }];
    function Run() {
      const [rows, setRows] = useState<EnvRow[]>([]);
      return <EnvVarsEditor layer="run" rows={rows} onChange={setRows} inherited={inherited} />;
    }
    render(<Run />);
    const token = (name: string) => at(`env-editor-token-${name}`);
    const value = (i: number) => at(`env-editor-value-${i}`) as HTMLInputElement;
    expect([(token("repo") as HTMLButtonElement).disabled, token("repo").title]).toEqual([true, "Add a variable first"]);
    expect(at("env-editor-override-A")).toHaveAccessibleName("Override A for this Run");
    fireEvent.click(at("env-editor-override-A"));
    expect(at("env-editor-override-A")).toHaveAccessibleName("Edit the override of A");
    fireEvent.click(at("env-editor-add"));
    fireEvent.click(token("repo"));
    expect([value(1).value, value(1).selectionStart, token("repo").title]).toEqual(["{repo}", 6, "Type {repo} at the caret"]);
    act(() => value(0).focus());
    value(0).setSelectionRange(0, 0);
    expect(fireEvent.mouseDown(token("iter"))).toBe(false); // the field keeps the focus
    fireEvent.click(token("iter"));
    expect([value(0).value, value(0).selectionStart, document.activeElement]).toEqual(["{iter}1", 6, value(0)]);
    fireEvent.click(token("iter"));
    expect(value(0).value).toBe("{iter}{iter}1");
  });
});

describe("the files put in the worktrees", () => {
  const rule = (scope: string, mode: string, pattern: string, paths: string[], over: object = {}) => ({ scope, mode, pattern, paths, excluded_paths: [], unmatched: false, ...over });
  const file = (relative_path: string, provided_by_git = false) => ({ relative_path, mode: "copy", origin_scope: "project", pattern: "x", provided_by_git });
  const planOf = (over: object = {}) => ({ entries: [], rules: [], conflicts: [], ...over }) as unknown as ProvisioningPlan;
  const PLAN = planOf({
    entries: [file(".env"), file("cache/a"), file("README.md", true)],
    rules: [
      rule("instance", "symlink", "cache", ["cache/a", "cache/b"], { excluded_paths: [{ relative_path: "cache/tmp", excluded_by_scope: "project" }] }),
      rule("project", "copy", ".env", [".env", "README.md"]),
      rule("project", "copy", "cache/a", ["cache/a"]),
      rule("project", "hardlink", "*.bin", [], { unmatched: true }),
    ],
  });
  const RULES: ProvisioningRules = { copy: [".env", "cache/a"], hardlink: ["*.bin"], symlink: [] };
  const CONFLICT = planOf({
    entries: [file(".env")],
    rules: [rule("project", "copy", ".env", [".env"]), rule("project", "symlink", ".env*", [".env"])],
    conflicts: [{ scope: "project", relative_path: ".env", modes: ["copy", "symlink"] }, { scope: "instance", relative_path: "x", modes: ["copy", "hardlink"] }],
  });
  const area = (mode: string) => screen.getByLabelText(`${mode} patterns`) as HTMLTextAreaElement;
  const editor = (scope = "project") => at(`provisioning-${scope}`);
  const button = (name: string) => screen.getByRole("button", { name });

  it("resolves the rules against a repository, and saves them for the Project", async () => {
    daemon.state.provisioning.project.p1 = RULES;
    daemon.on("POST /repos/provisioning/preview", PLAN);
    render(<PersistedProvisioningEditor scope="project" projectId="p1" initialRepository={FRONT} home="/home/me" />);
    await settle();
    expect(daemon.sent(/preview/)).toEqual([]);
    await settle(150);
    const asked = (repository: string, rules: object) => `POST /repos/provisioning/preview ${JSON.stringify({ repository, git_ref: "HEAD", scope: "project", rules, project_id: "p1" })}`;
    expect(daemon.sent(/preview/)).toEqual([asked(FRONT, RULES)]);
    expect(seen(editor(), { titles: true })).toEqual([
      "[Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "[<chevron-right>] 1 inherited · 3 at this level ~ /front‹Resolve against /home/me/front›",
    ]);
    await click("provisioning-toggle");
    expect(seen(editor(), { titles: true })).toEqual([
      "[Provisioning]‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.›",
      "[<chevron-down>] 1 inherited · 3 at this level",
      "Resolve against {/absolute/path/to/repository: ~/front}‹/home/me/front›",
      "Instance · 1 Project · 3 Run · 0 Node · 0 [<info> About provisioning levels]",
      "copy[<info> About copy]",
      "No inherited rules",
      "{Copy patterns: .env⏎cache/a}",
      "2",
      "1",
      "hardlink[<info> About hardlink]",
      "No inherited rules",
      "{Hardlink patterns: *.bin}",
      "0",
      "symlink[<info> About symlink]",
      "cache Instance · 3",
      "{Symlink patterns: (one pattern per line",
      "!path excludes)}",
      "Resolved plan · live",
      "No match: *.bin‹Normal: the Run still starts›",
      "cache · Instance · symlink · 3 · overridden by Project copy",
      "cache/a",
      "cache/b",
      "cache/tmp · excluded by Project",
      ".env · Project · copy · 2",
      ".env",
      "README.md · provided by Git · skipped",
      "cache/a · Project · copy · 1 · overrides Instance symlink",
      "cache/a",
      "*.bin · Project · hardlink · 0",
      "2 paths added · 1 Git path skipped",
      "[Save provisioning]",
    ]);

    fireEvent.change(screen.getByLabelText("Resolve against"), { target: { value: "~/back" } });
    fireEvent.change(area("Symlink"), { target: { value: " node_modules \n\n!node_modules/.cache\n" } });
    await settle(150);
    const next = { ...RULES, symlink: ["node_modules", "!node_modules/.cache"] };
    expect(daemon.sent(/preview/)).toEqual([asked(BACK, next)]);
    const saving = held(next);
    daemon.on("PUT /projects/p1/provisioning", saving.answer);
    fireEvent.click(button("Save provisioning"));
    await settle();
    expect(editor()).toHaveTextContent("Saving…");
    await act(async () => saving.release());
    await settle();
    expect(daemon.sent()).toEqual([`PUT /projects/p1/provisioning ${JSON.stringify(next)}`]);
    expect(editor()).toHaveTextContent("Provisioning rules saved.");
    daemon.on("PUT /projects/p1/provisioning", refuse("Read only"));
    fireEvent.click(button("Save provisioning"));
    await settle();
    expect(editor()).toHaveTextContent("Read only");
    await click("provisioning-toggle");
    expect(screen.queryByTestId("provisioning-body")).toBeNull();
  });

  it("opens on a conflict, leads to each rule, and cannot be saved nor folded until one goes", async () => {
    daemon.state.provisioning.project.p1 = { copy: ["a", ".env"], hardlink: [], symlink: [".env*"] };
    daemon.on("POST /repos/provisioning/preview", CONFLICT);
    render(<PersistedProvisioningEditor scope="project" projectId="p1" initialRepository={FRONT} />);
    await settle();
    await settle(150);
    expect(screen.getAllByRole("alert").map((a) => seen(a).join(" "))).toEqual([
      "Mode conflict in Project — .env is declared as copy and symlink. Keep one. [Jump to copy] [Jump to symlink]",
      "Mode conflict in Instance — x is declared as copy and hardlink. Keep one.",
    ]);
    const areas = (attribute: string) => ["Copy", "Hardlink", "Symlink"].map((m) => area(m).getAttribute(attribute));
    expect([areas("aria-invalid"), areas("spellcheck")]).toEqual([["true", "false", "true"], ["false", "false", "false"]]);
    expect(at("provisioning-mode-grid")).toHaveTextContent("conflict");
    expect(at("provisioning-plan-count")).toHaveTextContent("1 path added · 0 Git paths skipped");
    fireEvent.click(button("Jump to copy rule for .env"));
    expect([document.activeElement, area("Copy").selectionStart, area("Copy").selectionEnd]).toEqual([area("Copy"), 2, 6]);
    fireEvent.click(button("Jump to symlink rule for .env"));
    expect([document.activeElement, area("Symlink").selectionStart, area("Symlink").selectionEnd]).toEqual([area("Symlink"), 0, 5]);
    expect([(button("Save provisioning") as HTMLButtonElement).disabled, at("provisioning-toggle").title]).toEqual([true, "Fix the provisioning issue to collapse"]);
    await click("provisioning-toggle");

    daemon.on("POST /repos/provisioning/preview", planOf());
    fireEvent.change(area("Symlink"), { target: { value: "" } });
    await settle(150);
    expect([screen.queryAllByRole("alert"), !!screen.queryByTestId("provisioning-body"), button("Save provisioning")]).toEqual([[], true, button("Save provisioning")]);
    expect(button("Save provisioning")).toBeEnabled();
    expect(area("Symlink")).toHaveFocus(); // the caret stays where the conflict was fixed

    // A preview that fails blocks the same way, and says why.
    daemon.on("POST /repos/provisioning/preview", refuse("not a git repository"));
    fireEvent.change(area("Copy"), { target: { value: "b" } });
    await settle(150);
    expect([screen.getByRole("alert").textContent, at("provisioning-summary").textContent]).toEqual(["not a git repository", "1 at this level · inherited unknown"]);
    expect(button("Save provisioning")).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Resolve against"), { target: { value: " " } });
    await settle(150);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(button("Save provisioning")).toBeEnabled();
  });

  it("edits the instance's rules apart from the Projects, and says when they cannot be read", async () => {
    daemon.state.provisioning.instance = { copy: [".env"], hardlink: [], symlink: [] };
    const view = render(<PersistedProvisioningEditor scope="instance" defaultExpanded initialRepository={FRONT} />);
    await settle();
    await settle(150);
    expect(daemon.sent(/preview/)[0]).toContain('"scope":"instance","rules":{"copy":[".env"],"hardlink":[],"symlink":[]},"inherited":[],"project_id":null');
    fireEvent.click(button("Save provisioning"));
    await settle();
    expect(daemon.sent()).toEqual(['PUT /settings/provisioning {"copy":[".env"],"hardlink":[],"symlink":[]}']);
    view.unmount();
    daemon.on("GET /settings/provisioning", refuse("Failed: disk"));
    const broken = render(<PersistedProvisioningEditor scope="instance" defaultExpanded />);
    await settle();
    expect(screen.getByText("Failed: disk")).toHaveClass("ln-err");
    broken.unmount();
    // A Project still to be created has nowhere to save its rules.
    render(<PersistedProvisioningEditor scope="project" defaultExpanded />);
    await settle();
    expect(button("Save provisioning")).toBeDisabled();
  });

  it("shows a Run its inherited rules, and the plan frozen at its launch", async () => {
    const onValidity = vi.fn();
    const inherited = [
      { scope: "instance" as const, rules: { copy: ["a"], hardlink: ["b"], symlink: ["c"] } },
      { scope: "isolated_node" as const, rules: { copy: ["d"], hardlink: [], symlink: [] } },
    ];
    const none: ProvisioningRules = { copy: [], hardlink: [], symlink: [] };
    const run = { level: "run" as const, rules: { ...none, symlink: ["cache"] }, onChange: vi.fn(), onValidityChange: onValidity };
    const view = render(<ProvisioningRulesEditor {...run} repository="" inherited={inherited} />);
    // No repository is known yet: the row names none.
    expect(seen(editor("run"))).toEqual(["[Provisioning]", "[<chevron-right>] 3 inherited · 1 at this level"]);
    expect(onValidity.mock.calls).toEqual([[true]]);
    view.rerender(<ProvisioningRulesEditor {...run} rules={none} repository="" />);
    expect(at("provisioning-summary")).toHaveTextContent("none");
    view.unmount();

    render(<ProvisioningRulesEditor {...run} rules={{ ...none, copy: ["cache"] }} repository={FRONT} frozenPlan={PLAN} frozenAt="09:12" readOnly />);
    await click("provisioning-toggle");
    expect(seen(editor("run"))).toEqual([
      "[Provisioning]",
      "[<chevron-down>] 4 inherited · 0 at this level 🔒 frozen at 09:12 · reused on restart",
      "Instance · 1 Project · 3 Run · 0 Node · 0 [<info> About provisioning levels]",
      "copy[<info> About copy]",
      ".env Project · 2",
      "cache/a Project · 1",
      "{Copy patterns: cache}",
      "·",
      "hardlink[<info> About hardlink]",
      "*.bin Project · 0",
      "{Hardlink patterns: (one pattern per line",
      "!path excludes)}",
      "symlink[<info> About symlink]",
      "cache Instance · 3",
      "{Symlink patterns: (one pattern per line",
      "!path excludes)}",
      "Resolved plan · frozen",
      "No match: *.bin",
      "cache · Instance · symlink · 3 · overridden by Project copy",
      "cache/a",
      "cache/b",
      "cache/tmp · excluded by Project",
      ".env · Project · copy · 2",
      ".env",
      "README.md · provided by Git · skipped",
      "cache/a · Project · copy · 1 · overrides Instance symlink",
      "cache/a",
      "*.bin · Project · hardlink · 0",
      "2 paths added · 1 Git path skipped",
    ]);
    expect(area("Copy").readOnly).toBe(true);
    // Struck out: the inherited rule the Run declares in another mode, and the path a finer level excludes.
    const struck = [...editor("run").querySelectorAll(".line-through")].map((r) => seen(r).join());
    expect(struck).toEqual(["cache Instance · 3", "cache/tmp · excluded by Project"]);
    await settle(200);
    expect(daemon.sent(/preview/)).toEqual([]);
    onValidity.mockClear();
    daemon.on("POST /repos/provisioning/preview", refuse("not a git repository"));
    const live = render(<ProvisioningRulesEditor {...run} repository={BACK} />);
    const block = within(live.container);
    expect([block.queryByTestId("provisioning-body"), block.queryByRole("alert")]).toEqual([null, null]);
    await settle(150);
    // Folded, it opens by itself to say why.
    expect([block.queryByTestId("provisioning-body") !== null, block.getByRole("alert").textContent]).toEqual([true, "not a git repository"]);
    expect(onValidity.mock.calls.splice(0)).toEqual([[false, "Provisioning preview failed: not a git repository"]]);
    live.unmount();
    render(<ProvisioningRulesEditor {...run} repository={FRONT} frozenPlan={CONFLICT} />);
    expect(onValidity.mock.calls).toEqual([[false, "Provisioning has a mode conflict"]]);
  });

  it("explains the levels and the modes to the keyboard too", async () => {
    render(<PersistedProvisioningEditor scope="project" projectId="p1" defaultExpanded />);
    await settle();
    const read = async (name: string, enter: () => void, leave: () => void) => {
      enter();
      await settle(1000);
      const said = screen.getByRole("tooltip").textContent;
      leave();
      await settle(1000);
      return [name, said];
    };
    const names = ["About provisioning levels", "About copy", "About hardlink", "About symlink"];
    const [onHover, onFocus]: (string | null)[][][] = [[], []];
    for (const name of names) {
      onHover.push(await read(name, () => (fireEvent.pointerEnter(button(name)), fireEvent.pointerMove(button(name))), () => fireEvent.pointerLeave(button(name))));
    }
    fireEvent.keyDown(document.body, { key: "Tab" });
    for (const name of names) onFocus.push(await read(name, () => act(() => button(name).focus()), () => act(() => button(name).blur())));
    expect(onFocus).toEqual([
      ["About provisioning levels", "Rules add up Instance → Project → Run → Node. A finer level can change the mode or exclude (!) an inherited pattern."],
      ["About copy", "Independent copy. Edits in the worktree never touch the original. Uses disk space. Good for a .env you may tweak."],
      ["About hardlink", "Same file on disk, no extra space. In-place edits show up on both sides. Files only, same filesystem as the repository."],
      ["About symlink", "A link to the original path (a whole folder can be linked). Everything is shared, writes included. Good for large caches like node_modules."],
    ]);
    expect(onHover).toEqual(onFocus);
  });
});
