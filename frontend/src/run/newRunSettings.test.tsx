import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { PipelineListEntry } from "../shared/generated/PipelineListEntry";
import { announceSettingsChanged } from "../settings/store/useSettings";
import { later, Status } from "../test/daemon";
import { pipeline, profile, project, SETTINGS } from "../test/launchDaemon";
import { API, aroundEachForm, asked, BLOG, button, choose, daemon, DOCS, drop, file, footer, onClose, onCreated, open, pickBranch, pickProject, posted, press, prompt, row, run, say, serveSections, settled, SHOP, start, tick, typeRepo } from "../test/newRunForm";
import { seen } from "../test/seen";

/** New Run: how the Run works, field by field, and the exact request it makes. */
aroundEachForm();
it("the Run's name: Auto by default as the instance says, typed otherwise", async () => {
  start({ recent: [SHOP], settings: { default_auto_name: { ...SETTINGS.default_auto_name, effective: false } } });
  await open();
  say("x");
  expect(row("Name")).toEqual(["{Untitled run: (Untitled run)}", "{}Auto"]);
  await choose("run-name-input", "  Fix the login ");
  await press("launch-button");
  await choose("run-name-input", " ");
  say("y");
  await press("launch-button");
  await press("auto-name-checkbox");
  say("z");
  await press("launch-button");
  expect(posted().map((body) => [body.name ?? "no name", body.auto_name])).toEqual([["Fix the login", false], ["no name", false], ["no name", true]]);
});

it("the sandbox: the instance's default named, off, or a staging profile; without Docker none of them runs", async () => {
  const manage = vi.fn();
  start({ recent: [SHOP], settings: { sandbox_profiles: [...SETTINGS.sandbox_profiles, { name: "gpu", virtual: false }], default_sandbox: { ...SETTINGS.default_sandbox, effective: "minimal" } } });
  await open({ onManageStagingProfiles: manage });
  say("x");
  expect(row("Sandbox", true)).toEqual(["<box> {sandbox-select: (Default (minimal)) | Off, on the host | full | minimal | gpu} <chevron-down> [<settings2> Manage staging profiles]"]);
  await press("launch-button");
  for (const value of ["gpu", "off", ""]) {
    await choose("sandbox-select", value);
    say("x");
    await press("launch-button");
  }
  expect(posted().map((body) => body.sandbox ?? "not sent")).toEqual(["not sent", "gpu", "off", "not sent"]);
  await press("new-run-manage-staging-profiles");
  expect(manage).toHaveBeenCalledTimes(1);

  // Settings changed over the form: the daemon says what is offered now.
  say("x");
  const change = async (settings: object) => {
    daemon.state.settings = { ...daemon.state.settings, ...settings };
    await act(async () => window.dispatchEvent(new CustomEvent("pdo:settings-changed")));
    await settled();
  };
  await choose("sandbox-select", "gpu");
  await change({ sandbox_profiles: SETTINGS.sandbox_profiles });
  expect([row("Sandbox", true), run()]).toEqual([
    [
      "<box> {sandbox-select: Default (minimal) | Off, on the host | full | minimal | (gpu — missing)} <chevron-down> Missing profile‹No staging profile named gpu: a Run on it fails at launch, it does not fall back to a default.› [<settings2> Manage staging profiles]",
    ],
    "off",
  ]);
  await change({ sandbox_docker: { available: false, reason: "Cannot connect to the Docker daemon", checked_at: "" } });
  await choose("sandbox-select", "full");
  expect([row("Sandbox", true), run()]).toEqual([
    [
      "<box> {sandbox-select: Default (minimal) | Off, on the host | (full (Docker unavailable)) | off minimal (Docker unavailable)}‹Cannot connect to the Docker daemon› <chevron-down> Needs Docker‹full needs Docker, which the daemon reports unavailable. Pick off to run on the host.› [<settings2> Manage staging profiles]",
    ],
    "off",
  ]);
  await choose("sandbox-select", "");
  expect([row("Sandbox", true), run()]).toEqual([
    [
      "<box> {sandbox-select: (Default (minimal)) | Off, on the host | off full (Docker unavailable) | off minimal (Docker unavailable)}‹Cannot connect to the Docker daemon› <chevron-down> Needs Docker‹The instance default, minimal, needs Docker, which the daemon reports unavailable. Pick off to run on the host.› [<settings2> Manage staging profiles]",
    ],
    "off",
  ]);
  await choose("sandbox-select", "off");
  expect([row("Sandbox", true), run()]).toEqual([
    [
      "<box> {sandbox-select: Default (minimal) | (Off, on the host) | off full (Docker unavailable) | off minimal (Docker unavailable)}‹Cannot connect to the Docker daemon› <chevron-down> No Docker‹Cannot connect to the Docker daemon› [<settings2> Manage staging profiles]",
    ],
    "on",
  ]);
  // A default saved in Settings shows at once: the save says it, the daemon's own answer is slow.
  daemon.on("GET /settings", () => new Promise(() => {}));
  act(() => announceSettingsChanged({ ...daemon.state.settings, default_sandbox: { ...SETTINGS.default_sandbox, effective: "full" } } as never));
  expect(row("Sandbox")[0]).toContain("Default (full)");
  daemon.on("GET /settings", () => daemon.state.settings);
  await change({ sandbox_docker: SETTINGS.sandbox_docker, default_sandbox: { ...SETTINGS.default_sandbox, effective: "gone", reason: "No staging profile named gone" } });
  await choose("sandbox-select", "");
  expect([row("Sandbox", true), run()]).toEqual([
    ["<box> {sandbox-select: (Default (gone)) | Off, on the host | full | minimal} <chevron-down> Default unavailable‹No staging profile named gone› [<settings2> Manage staging profiles]"],
    "on",
  ]);
});

it("without the settings, the form still launches, on the daemon's defaults", async () => {
  start({ recent: [SHOP] });
  daemon.on("GET /settings", new Status(500, { error: "boom" }));
  await open();
  say("x");
  expect([row("Sandbox", true), row("Name"), row("Agent"), footer()]).toEqual([
    ["<box> {sandbox-select: (Default) | Off, on the host} <chevron-down> Settings unavailable‹Instance settings could not load: the Run uses the instance default.›"],
    ["{off Auto-named: (Auto-named)}", "{on }Auto"],
    ["[<icon> Inherit claude · — · — <chevron-down>]"],
    "3 nodes · claude · shop@main",
  ]);
  await press("launch-button");
  expect(posted()).toEqual([{ pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", source_branch: "main", auto_name: true }]);
});

it("the variables of the Pipeline: only those changed are sent, in their type; another Pipeline forgets them", async () => {
  const variable = (var_type: string, value: unknown) => ({ var_type, default: value }) as PipelineListEntry["variables"][string];
  start({
    recent: [SHOP],
    pipelines: [
      pipeline("fix", {
        variables: {
          tries: variable("int", 3), ratio: variable("float", 0.5), draft: variable("bool", false), label: variable("string", "bug"),
          files: variable("list", ["a"]), names: variable("list", []), same: variable("string", "kept"),
        },
      }),
      pipeline("other", { variables: { label: variable("string", "docs") } }),
    ],
  });
  await open();
  say("x");
  expect(row("Vars", true)).toEqual([
    "draft‹draft› {draft: false} bool",
    "files‹files› {files: a} list",
    "label‹label› {label: bug} string",
    "names‹names› {names: ()} list",
    "ratio‹ratio› {ratio: 0.5} float",
    "same‹same› {same: kept} string",
    "tries‹tries› {tries: 3} int",
  ]);
  const set = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
  for (const [name, value] of Object.entries({ tries: "7", ratio: "0.25", draft: "true", label: "", files: '["b","c"]', names: "[d, e ]", same: "kept" })) set(name, value);
  await settled();
  expect(row("Vars")).toEqual([
    "draft {draft: true} bool",
    "files {files: [\"b\",\"c\"]} list",
    "label {label: ()} string",
    "names {names: [d, e ]} list",
    "ratio {ratio: 0.25} float",
    "same {same: kept} string",
    "tries {tries: 7} int",
  ]);
  await press("launch-button");
  expect(posted()[0].variables).toEqual({ tries: 7, ratio: 0.25, draft: true, label: "", files: ["b", "c"], names: ["d", "e"] });
  say("x");
  set("label", "typed");
  set("tries", "not a number");
  await settled();
  await press("launch-button");
  expect(posted()[1].variables).toEqual({ label: "typed", tries: 0 });
  set("label", "typed");
  await press("pipeline-select");
  await press("pipeline-select-option-other");
  expect(row("Vars")).toEqual(["label {label: docs} string"]);
  say("x");
  await press("launch-button");
  expect(posted()[2].variables).toEqual({});
});

it("attachments: picked, dropped or pasted within the budget of a Run, and sent as images and files", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x" }));
  const KB = 1024;
  start({ recent: [SHOP], settings: { max_attachments_mb: { ...SETTINGS.max_attachments_mb, effective: 1 } } });
  await open();
  say("Look at these");
  expect(row("Files", true)).toEqual(["{: ()}", "[<paperclip>Attach]‹Attach (paste or drop, 1.0 MB max)›"]);
  await drop([file("a.png", "image/png", 100 * KB)]);
  await drop([file("notes.txt", "text/plain", 2 * KB), file("b.jpg", "image/jpeg", 10)], "drop");
  await drop([file("run.log", "", 5), file("folder", "", 0)], "paste");
  expect(row("Files")).toEqual([
    "{: ()}",
    "a.png 100 KB [<x> Remove a.png] TXT notes.txt 2 KB [<x> Remove notes.txt] b.jpg 10 B [<x> Remove b.jpg] LOG run.log 5 B [<x> Remove run.log] [<paperclip>Attach] 2 images, 2 files · 102 KB / 1.0 MB",
  ]);
  // The same name takes the place of the first; what does not fit stays out, the rest goes in.
  await drop([file("notes.txt", "text/plain", 3 * KB), file("big.bin", "application/zip", 1000 * KB), file("c.csv", "text/csv", 7)]);
  expect(row("Files")).toEqual([
    "{: ()}",
    "a.png 100 KB [<x> Remove a.png] TXT notes.txt 3 KB [<x> Remove notes.txt] b.jpg 10 B [<x> Remove b.jpg] LOG run.log 5 B [<x> Remove run.log] CSV c.csv 7 B [<x> Remove c.csv] [<paperclip>Attach] 2 images, 3 files · 103 KB / 1.0 MB",
    "big.bin (1000 KB) not added: total would exceed 1.0 MB per run.",
  ]);
  await drop([file("notes.txt", "text/plain", 4 * KB)]);
  expect(row("Files").slice(-2)).toEqual([
    "a.png 100 KB [<x> Remove a.png] TXT notes.txt 4 KB [<x> Remove notes.txt] b.jpg 10 B [<x> Remove b.jpg] LOG run.log 5 B [<x> Remove run.log] CSV c.csv 7 B [<x> Remove c.csv] [<paperclip>Attach] 2 images, 3 files · 104 KB / 1.0 MB",
    "Replaced notes.txt.",
  ]);
  fireEvent.click(button("Remove b.jpg"));
  fireEvent.keyDown(screen.getByTitle("c.csv"), { key: "Delete" });
  fireEvent.keyDown(screen.getByTitle("run.log"), { key: "a" });
  await settled();
  expect(row("Files")).toEqual(["{: ()}", "a.png 100 KB [<x> Remove a.png] TXT notes.txt 4 KB [<x> Remove notes.txt] LOG run.log 5 B [<x> Remove run.log] [<paperclip>Attach] 1 image, 2 files · 104 KB / 1.0 MB"]);
  // The limit lowered meanwhile: what is past it is told, and holds the launch.
  daemon.state.settings = { ...daemon.state.settings, max_attachments_mb: { ...SETTINGS.max_attachments_mb, effective: 0.1 } };
  await act(async () => window.dispatchEvent(new CustomEvent("pdo:settings-changed")));
  await settled();
  expect([row("Files", true), run(), screen.getByTestId("attachments-fix-hint").textContent]).toEqual([
    [
      "{: ()}",
      "‹a.png› a.png 100 KB [<x> Remove a.png]‹Remove›‹a.png› TXT notes.txt 4 KB [<x> Remove notes.txt]‹Remove›‹notes.txt · over limit› LOG run.log 5 B [<x> Remove run.log]‹Remove›‹run.log · over limit› [<paperclip>Attach]‹Attach (paste or drop, 0.1 MB max)› 1 image, 2 files · 104 KB / 0.1 MB",
      "Remove 2 KB",
    ],
    "off",
    "Attachments over the limit",
  ]);
  fireEvent.keyDown(screen.getByTestId("image-thumbnail"), { key: "Backspace" });
  await drop([file("d.gif", "image/gif", 1), file("e.md", "text/markdown", 2)]);
  expect([row("Files"), run()]).toEqual([
    ["{: ()}", "TXT notes.txt 4 KB [<x> Remove notes.txt] LOG run.log 5 B [<x> Remove run.log] d.gif 1 B [<x> Remove d.gif] MD e.md 2 B [<x> Remove e.md] [<paperclip>Attach] 1 image, 3 files · 4 KB / 0.1 MB"],
    "on",
  ]);

  // Closing loses them: said once, and they are still there while nothing closed.
  await press("new-run-cancel");
  expect([onClose.mock.calls.length, screen.getByTestId("attachments-close-warning").textContent]).toEqual([0, "4 attachments lost on close"]);
  const slow = later(undefined);
  daemon.state.hold = slow.answer();
  await press("launch-button");
  expect(screen.getByTestId("launch-button").textContent).toBe("Uploading…");
  slow.release();
  await settled();
  expect([posted(), onCreated.mock.calls, onClose.mock.calls.length]).toEqual([
    [
      { pipeline: "fix", input: "Look at these", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", source_branch: "main", auto_name: true, images: ["d.gif (image/gif, 1)"], files: ["notes.txt (text/plain, 4096)", "run.log (no type, 5)", "e.md (text/markdown, 2)"] },
    ],
    [["r-new"]],
    1,
  ]);
});

it("a file dragged over the field lights it, and a second Escape closes a form that holds one", async () => {
  start({ recent: [SHOP] });
  const { close, reopen } = await open();
  const zone = screen.getByTestId("image-drop-zone");
  const lit = [zone.dataset.dragOver ?? "off"];
  fireEvent.dragOver(zone);
  lit.push(zone.dataset.dragOver ?? "off");
  fireEvent.dragLeave(zone);
  lit.push(zone.dataset.dragOver ?? "off");
  fireEvent.dragOver(zone);
  await drop([file("a.txt", "text/plain", 1), file("b.txt", "text/plain", 1)], "drop");
  lit.push(zone.dataset.dragOver ?? "off");
  expect(lit).toEqual(["off", "true", "off", "off"]);
  const escape = async () => (fireEvent.keyDown(prompt(), { key: "Escape" }), settled());
  await escape();
  expect([onClose.mock.calls.length, screen.getByTestId("attachments-close-warning").textContent]).toEqual([0, "2 attachments lost on close"]);
  await escape();
  expect(onClose).toHaveBeenCalledTimes(1);
  // They are still in the draft of the next opening.
  await close();
  await reopen();
  expect(row("Files")).toEqual(["{: ()}", "TXT a.txt 1 B [<x> Remove a.txt] TXT b.txt 1 B [<x> Remove b.txt] [<paperclip>Attach] 2 files · 2 B / 50.0 MB"]);
});

it("the agent, the skills and the environment of a Run, on top of what it inherits", async () => {
  start({
    projects: [project("p1", "Shop", [SHOP], { agent_choice: { mode: "profile", profile_id: "deep" } }), project("p2", "Blog", [BLOG])],
    profiles: [profile("deep", "Deep", "claude", "opus"), profile("fast", "Fast", "codex")],
    env: {
      instance: [{ name: "REGION", value: "eu", secret: false }, { name: "TOKEN", value: null, secret: true }, { name: "LEVEL", value: "1", secret: false }] as never,
      projects: { p1: [{ name: "LEVEL", value: "2", secret: false }] as never },
    },
  });
  daemon.on("GET /actors/me/agent-default", { profile_id: "fast" });
  const { close, reopen } = await open();
  say("x");
  expect([row("Project"), row("Agent"), footer(), row("Env")]).toEqual([
    ["[<briefcase> Blog 1 repo <chevron-down>]"],
    ["[C Inherit Fast (your default) <chevron-down>]", "<user-round> Inherits Fast from your default; the Project sets none. Choose a profile to override it for this Run only."],
    "3 nodes · Fast · blog@trunk",
    ["[<chevron-right> 3 inherited (instance) · none set for this Run]"],
  ]);
  await pickProject("Shop");
  expect([row("Agent"), footer(), row("Env")]).toEqual([
    ["[<icon> Inherit Deep (project) <chevron-down>]", "<user-round> Inherits Deep from the Project Shop, before your default. Choose a profile to override it for this Run only."],
    "3 nodes · Deep · shop@main",
    ["[<chevron-right> 3 inherited (instance, project) · none set for this Run]"],
  ]);
  const unfolded = () => screen.getByTestId("run-env-toggle").getAttribute("aria-expanded");
  const folded = unfolded();
  await press("run-env-toggle");
  expect([folded, unfolded()]).toEqual(["false", "true"]);
  expect(row("Env")).toEqual([
    "[<chevron-down> 3 inherited (instance, project) · none set for this Run]",
    "Name Value From",
    "{REGION (inherited): REGION} {REGION value (inherited): eu} instance [<plus> Override REGION for this Run]",
    "{TOKEN (inherited): TOKEN} {TOKEN value (inherited): ••••••••} <eye-off: Secret> instance [<plus> Override TOKEN for this Run]",
    "{LEVEL (inherited): LEVEL} {LEVEL value (inherited): 2} project [<plus> Override LEVEL for this Run]",
    "[<plus>Variable] Tokens: [off {run_id}] [off {node_id}] [off {iter}] [off {run_dir}] [off {worktree}] [off {repo}]",
  ]);

  // Override what is inherited, add a variable, type a token where the caret is.
  await press("run-env-override-LEVEL");
  await press("run-env-override-TOKEN");
  await press("run-env-add");
  expect([row("Env").slice(5), run()]).toEqual([
    [
      "{Variable name: LEVEL} {LEVEL value: 2} [<eye> Mark as secret] run [<x> Remove]",
      "{bad Variable name: TOKEN} {TOKEN value: (value)} [on <eye-off> Secret: never read back] run [<x> Remove]",
      "Type a value or remove the override",
      "{Variable name: (NAME)} {Variable value: (value)} [<eye> Mark as secret] run [<x> Remove]",
      "[<plus>Variable] Tokens: [{run_id}] [{node_id}] [{iter}] [{run_dir}] [{worktree}] [{repo}]",
    ],
    "off",
  ]);
  await choose("run-env-name-2", "PDO_HOME");
  expect([row("Env")[0], row("Env").slice(7), run()]).toEqual([
    "[<chevron-down> 3 inherited (instance, project) · 3 set for this Run · a name to fix]",
    [
      "Type a value or remove the override",
      "{bad Variable name: PDO_HOME} {PDO_HOME value: (value)} [<eye> Mark as secret] run [<x> Remove]",
      "`PDO_HOME` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared",
      "[<plus>Variable] Tokens: [{run_id}] [{node_id}] [{iter}] [{run_dir}] [{worktree}] [{repo}]",
    ],
    "off",
  ]);
  await choose("run-env-name-2", "OUT");
  await choose("run-env-value-2", "dir=/x");
  const out = screen.getByTestId("run-env-value-2") as HTMLInputElement;
  act(() => out.focus());
  out.setSelectionRange(4, 4);
  await press("run-env-token-run_dir");
  expect([out.value, out.selectionStart, document.activeElement === out]).toEqual(["dir={run_dir}/x", 13, true]);
  await choose("run-env-value-1", "s3cret");
  await press("run-env-override-LEVEL");
  expect(document.activeElement).toBe(screen.getByTestId("run-env-value-0"));
  await choose("run-env-value-0", "3");
  await press("run-env-secret-2");
  expect([row("Env"), run()]).toEqual([
    [
      "[<chevron-down> 3 inherited (instance, project) · 3 set for this Run]",
      "Name Value From",
      "{REGION (inherited): REGION} {REGION value (inherited): eu} instance [<plus> Override REGION for this Run]",
      "{TOKEN (inherited): TOKEN} {TOKEN value (inherited): ••••••••} <eye-off: Secret> instance [<plus> Edit the override of TOKEN]",
      "{LEVEL (inherited): LEVEL} {LEVEL value (inherited): 2} project [<plus> Edit the override of LEVEL]",
      "{Variable name: LEVEL} {LEVEL value: 3} [<eye> Mark as secret] run [<x> Remove]",
      "{Variable name: TOKEN} {TOKEN value: s3cret} [on <eye-off> Secret: never read back] run [<x> Remove]",
      "{Variable name: OUT} {OUT value: dir={run_dir}/x} [on <eye-off> Secret: never read back] run [<x> Remove]",
      "[<plus>Variable] Tokens: [{run_id}] [{node_id}] [{iter}] [{run_dir}] [{worktree}] [{repo}]",
    ],
    "on",
  ]);
  await press("launch-button");
  expect(posted()).toEqual([
    { pipeline: "fix", input: "x", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", project_id: "p1", source_branch: "main", auto_name: true, env: [{ name: "LEVEL", value: "3", secret: false }, { name: "TOKEN", value: "s3cret", secret: true }, { name: "OUT", value: "dir={run_dir}/x", secret: true }] },
  ]);
  // The next Run starts with none.
  await close();
  await reopen();
  expect(row("Env")).toEqual(["[<chevron-right> 3 inherited (instance, project) · none set for this Run]"]);
  // An agent of its own.
  await press("run-agent-control");
  expect(seen(screen.getByTestId("run-agent-control-popover"))).toEqual([
    "[on <check> <icon> Inherit Deep (project)]",
    "Profiles",
    "[<icon> Deep claude · opus · —] [C Fast codex · — · —]",
    "[<sliders-horizontal> Custom…]",
  ]);
  fireEvent.click(within(screen.getByTestId("run-agent-control-popover")).getByText("Fast"));
  await settled();
  expect([row("Agent"), footer()]).toEqual([["[C Fast codex · — · — <chevron-down>]"], "3 nodes · Fast · shop@main"]);
  say("y");
  await press("launch-button");
  expect([posted()[1].agent_choice, "env" in posted()[1]]).toEqual([{ mode: "profile", profile_id: "fast" }, false]);
});

it("the agent a Run inherits: the Project's, else the person's default, else the instance's; its sections are told", async () => {
  const profiles = [profile("pro", "Pro", "codex", "o5"), profile("fast", "Fast", "claude", "haiku")];
  start({ projects: [project("p1", "Shop", [SHOP], { agent_choice: { mode: "profile", profile_id: "pro" } }), project("p2", "Docs", [DOCS])], profiles });
  daemon.on("GET /actors/me/agent-default", { profile_id: "fast" });
  const { handed } = serveSections();
  const { close, reopen } = await open();
  const agent = () => [row("Agent")[0], row("Agent").slice(1), footer(), handed("other").agent];
  expect(agent()).toEqual([
    "[<icon> Inherit Fast (your default) <chevron-down>]",
    ["<user-round> Inherits Fast from your default; the Project sets none. Choose a profile to override it for this Run only."],
    "3 nodes · Fast · docs@trunk",
    "claude",
  ]);
  await pickProject("Shop");
  expect(agent()).toEqual([
    "[C Inherit Pro (project) <chevron-down>]",
    ["<user-round> Inherits Pro from the Project Shop, before your default. Choose a profile to override it for this Run only."],
    "3 nodes · Pro · shop@main",
    "codex",
  ]);
  await press("run-agent-control");
  fireEvent.click(within(screen.getByTestId("run-agent-control-popover")).getByText("Fast"));
  await settled();
  expect(agent()).toEqual(["[<icon> Fast claude · haiku · — <chevron-down>]", [], "3 nodes · Fast · shop@main", "claude"]);
  await press("run-agent-control");
  fireEvent.click(within(screen.getByTestId("run-agent-control-popover")).getByText("Inherit"));
  // The default profile deleted since: the instance's agent applies.
  await close();
  daemon.on("GET /actors/me/agent-default", { profile_id: "gone" });
  daemon.state.settings.default_harness = { ...SETTINGS.default_harness, effective: "codex" };
  daemon.state.settings.default_harness_model = { effective: { codex: "o9" }, stored: { codex: "o9" } };
  await reopen();
  await pickProject("Docs");
  expect([agent(), screen.getByTestId("run-agent-inherited").className]).toEqual([
    [
      "[C Inherit codex · o9 · — <chevron-down>]",
      ["<triangle-alert> Your default profile was deleted: the instance applies (codex · o9 · —). Choose a profile to override it for this Run only."],
      "3 nodes · codex · docs@trunk",
      "codex",
    ],
    "ln-faint ln-defaults ln-note--await",
  ]);
});

it("a Run in no Project inherits the variables of the one Project that holds its repository", async () => {
  const declared = (name: string, value: string) => ({ name, value, secret: false });
  start({ projects: [project("p1", "Shop", [SHOP, API]), project("p2", "Docs", [DOCS, API])], env: { projects: { p1: [declared("LEVEL", "2")], p2: [declared("LEVEL", "9")] } } });
  await open();
  const level = () => (screen.queryByRole("textbox", { name: /^LEVEL value/ }) as HTMLInputElement | null)?.value ?? row("Env")[0];
  await press("run-env-toggle");
  const levels = [level()];
  await pickProject("No project");
  for (const path of [DOCS, SHOP, API]) {
    await typeRepo(path);
    levels.push(level());
  }
  expect(levels).toEqual(["9", "9", "2", "[<chevron-down> nothing inherited · none set for this Run]"]);
});

it("skills: chosen on top of the inherited ones, or completed in the prompt", async () => {
  const skill = (id: string, name: string) => ({ id, name, description: `Does ${name}`, folder: "", path: "", source: "local", valid: true, files: [] });
  start({ recent: [SHOP], settings: { skills: [{ id: "s1", name: "house-style" }] as never } });
  daemon.on("GET /settings/skills", { skills: [skill("s1", "house-style"), skill("s2", "tdd"), skill("s3", "review")], folders: [], root_path: "" });
  await open();
  expect(row("Skills")).toEqual(["[<sparkles> Skills 1 active skill <chevron-down>]"]);
  say("/td");
  prompt().setSelectionRange(3, 3);
  fireEvent.select(prompt());
  await settled();
  expect([seen(document.body).slice(-6), row("Prompt")]).toEqual([
    ["[<chevron-right>] none ~ /shop", "3 nodes · claude · shop@main", "[Cancel] [<play>RunCtrl ↵]", "Skill bank", "[on <sparkles> /tdd adds it to the run]", "↑↓ choose · ↵ insert · esc close"],
    ["{Free-text prompt or issue URL: /td}"],
  ]);
  fireEvent.keyDown(prompt(), { key: "Enter" });
  await settled();
  expect([prompt().value, row("Prompt", true), row("Skills")]).toEqual([
    "/tdd ",
    ["{Free-text prompt or issue URL: /tdd }", "<sparkles>/tdd was added to this run's skills."],
    ["[<sparkles> Skills 2 active skills <chevron-down>]", "tdd · added"],
  ]);
  say("Fix it");
  await press("launch-button");
  expect(posted()).toEqual([{ pipeline: "fix", input: "Fix it", variables: {  }, pipeline_id: "fix", target_repo: "/home/me/shop", source_branch: "main", auto_name: true, skills: [{ id: "s2", name: "tdd" }] }]);
  expect([row("Skills"), row("Prompt")]).toEqual([["[<sparkles> Skills 1 active skill <chevron-down>]"], ["{Free-text prompt or issue URL: (Free-text prompt or issue URL)}"]]);
});

/** Fill the whole form, launch it, and say what held Run on the way. */
async function everything(attached: File[]) {
  const conflict = { scope: "run", relative_path: ".env", modes: ["copy", "link"] };
  const plan = (conflicts: object[]) => ({ entries: [], rules: [], conflicts });
  await choose("run-name-input", " Everything ");
  say(" Fix it ");
  await choose("sandbox-select", "full");
  await pickBranch("fix/x");
  await tick(`Use ${API} as a secondary repository`);
  await settled();
  await press("run-agent-control");
  fireEvent.click(within(screen.getByTestId("run-agent-control-popover")).getByText("Pro"));
  if (!screen.queryByTestId("run-env-add")) await press("run-env-toggle");
  await press("run-env-add");
  await choose("run-env-name-0", "OUT");
  await choose("run-env-value-0", "1");
  // Two modes for one path hold Run, until the rule is taken out.
  if (!screen.queryByTestId("provisioning-body")) await press("provisioning-toggle");
  daemon.on("POST /repos/provisioning/preview", plan([conflict]));
  const rules = (name: string) => screen.getByRole("textbox", { name: `${name} patterns` });
  fireEvent.change(rules("Copy"), { target: { value: ".env\n.secrets" } });
  await settled();
  // Greyed, the button takes no focus: its wrapper does, and says why.
  const wrapper = screen.getByTestId("launch-button-wrapper");
  act(() => wrapper.focus());
  await settled();
  const held = [run(), document.activeElement === wrapper, screen.getByTestId("tooltip-content").textContent, asked(/preview/).at(-1)];
  daemon.on("POST /repos/provisioning/preview", plan([]));
  fireEvent.change(rules("Copy"), { target: { value: ".env" } });
  await settled();
  held.push(wrapper.hasAttribute("tabindex"));
  if (attached.length) await drop(attached);
  await press("launch-button");
  return held;
}

it("every field of the form reaches the daemon, the same with an attachment as without", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x" }));
  start({ projects: [project("p1", "Shop", [SHOP, API])], profiles: [profile("pro", "Pro", "codex", "o5")], settings: { default_auto_name: { ...SETTINGS.default_auto_name, effective: false } } });
  serveSections();
  const { close, reopen } = await open({ openIntent: { kind: "run", pipelineId: "fix", prefill: { extension: "shop", data: { ticket: "T-3" }, repositories: [SHOP] } } });
  expect(await everything([])).toEqual([
    "off: Provisioning has a mode conflict",
    true,
    "Provisioning has a mode conflict",
    ["POST /repos/provisioning/preview", { "repository": "/home/me/shop", "git_ref": "fix/x", "scope": "run", "rules": { copy: [".env", ".secrets"], hardlink: [], symlink: [] }, "project_id": "p1" }],
    false,
  ]);
  expect(posted()[0]).toEqual({
    "pipeline": "fix",
    "input": "Fix it",
    "variables": {},
    "pipeline_id": "fix",
    "target_repo": "/home/me/shop",
    "project_id": "p1",
    "target_repos": [{ repo: "/home/me/shop", base_branch: "fix/x" }, { repo: "/home/me/api", base_branch: "main", read_only: true }],
    "source_branch": "fix/x",
    "name": "Everything",
    "auto_name": false,
    "sandbox": "full",
    "agent_choice": { mode: "profile", profile_id: "pro" },
    "provisioning": { copy: [".env"], hardlink: [], symlink: [] },
    "env": [{ name: "OUT", value: "1", secret: false }],
    "extensions": { shop: { ticket: "T-3" } },
  });
  await close();
  await reopen({ openIntent: { kind: "run", pipelineId: "fix", prefill: { extension: "shop", data: { ticket: "T-3" }, repositories: [SHOP] } } });
  await everything([file("a.png", "image/png", 3)]);
  const { images, ...rest } = posted()[1];
  expect(images).toEqual(["a.png (image/png, 3)"]);
  expect(rest).toEqual(posted()[0]);
  // Gone with that Run: the next one starts without it.
  await close();
  await reopen();
  expect([row("Files"), row("Prompt")]).toEqual([["{: ()}", "[<paperclip>Attach]"], ["{Free-text prompt or issue URL: (Free-text prompt or issue URL)}"]]);
});
