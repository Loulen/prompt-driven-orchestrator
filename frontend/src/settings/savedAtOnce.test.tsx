import { act, fireEvent } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SETTINGS_CHANGED } from "./store/useSettings";
import { resetToasts } from "../shared/ui/toast";
import { stagingProfile, type SettingsDaemon } from "../test/settingsDaemon";
import { footer, go, marks, openSettings, row, section, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look, press, settle, shown, type, why } from "../test/steps";
import { held, refuse, type Sent } from "../test/workspaceDaemon";

/**
 * The parts of Settings that write on their own, a moment after the last gesture and
 * without the form's Save: the environment of the sessions, the provisioning rules, the
 * staging profiles, the rows combined in Stats.
 */

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
});
afterEach(stopSettings);

/** The fields whose text the browser hides. */
const masked = () => [...document.querySelectorAll("input[type=password]")].map((input) => input.getAttribute("aria-label") ?? input.getAttribute("placeholder"));
/** Types in a field that goes by its id. */
const fill = (id: string, value: string) => type(document.getElementById(id)!, value);
const open = async (category: string, over: object = {}) => {
  const app = await openSettings(over);
  await go(category);
  await settle(100);
  return app;
};

describe("the environment of every session", () => {
  const status = () => look(at("settings-section-body-environment-variables").querySelector("[role=status]")!);

  it("is written whole a moment after the last keystroke, a stored secret kept blank", async () => {
    daemon.state.env.instance = [
      { name: "REGION", value: "eu", secret: false },
      { name: "TOKEN", value: "s3cret", secret: true },
    ];
    await openSettings();
    const steps: unknown[] = [section("environment-variables"), masked()];
    await type("settings-env-value-0", "us");
    await settle(599);
    steps.push([daemon.sent(), status()]);
    await type("settings-env-value-0", "us-east");
    await settle(600);
    steps.push([daemon.sent(), status(), marks(), footer()]);
    // A row being added is not a change yet; typed, it is.
    await click("settings-env-add");
    await settle(600);
    steps.push([daemon.sent(), status()]);
    await type("settings-env-name-2", " LABEL ");
    await type("settings-env-value-2", "run--done");
    const value = at("settings-env-value-2") as HTMLInputElement;
    fireEvent.focus(value);
    value.setSelectionRange(4, 4);
    await click("settings-env-token-run_id");
    steps.push([value.value, value.selectionStart, document.activeElement === value]);
    await click("settings-env-secret-2");
    await settle(600);
    steps.push([daemon.sent(), look("settings-env-row-2")]);
    await click("settings-env-remove-0");
    await settle(600);
    steps.push(daemon.sent());
    expect(steps).toEqual([
      [
        "Environment variables",
        "<zap: Saved at once>‹Saved at once› <globe> Instance",
        "Variables‹Put in the environment of every session; a value may cite {run_id}, {node_id}, {iter}, {run_dir}, {worktree} or {repo}›",
        "Name Value From",
        "{Variable name: REGION} {REGION value: eu} [<eye> Mark as secret] instance [<x> Remove]",
        "{Variable name: TOKEN} {TOKEN value: (••••••••)}‹Stored secret: leave blank to keep it› [on <eye-off> Secret: never read back] instance [<x> Remove]",
        "[<plus>Variable] Tokens: [{run_id}]‹Type {run_id} at the caret› [{node_id}]‹Type {node_id} at the caret› [{iter}]‹Type {iter} at the caret› [{run_dir}]‹Type {run_dir} at the caret› [{worktree}]‹Type {worktree} at the caret› [{repo}]‹Type {repo} at the caret›",
        "<info>The lowest layer: a Project, a Run or a node redefines a name above it. Passed by the launch file, never on a command line. Reserved: PATH, HOME, PDO_*.",
      ],
      ["TOKEN value"],
      [[], []],
      [
        ["PUT /settings/env [{\"name\":\"REGION\",\"value\":\"us-east\",\"secret\":false},{\"name\":\"TOKEN\",\"value\":null,\"secret\":true}]"],
        ["Saved"],
        [],
        null,
      ],
      [[], []],
      ["run-{run_id}-done", 12, true],
      [
        [
          "PUT /settings/env [{\"name\":\"REGION\",\"value\":\"us-east\",\"secret\":false},{\"name\":\"TOKEN\",\"value\":null,\"secret\":true},{\"name\":\"LABEL\",\"value\":\"run-{run_id}-done\",\"secret\":true}]",
        ],
        ["{Variable name: LABEL } { LABEL value: run-{run_id}-done} [on <eye-off> Secret: never read back] instance [<x> Remove]"],
      ],
      ["PUT /settings/env [{\"name\":\"TOKEN\",\"value\":null,\"secret\":true},{\"name\":\"LABEL\",\"value\":\"run-{run_id}-done\",\"secret\":true}]"],
    ]);
  });

  it("refuses in the row what the daemon would refuse, and writes nothing meanwhile", async () => {
    daemon.state.env.instance = [
      { name: "REGION", value: "eu", secret: false },
      { name: "TOKEN", value: "s3cret", secret: true },
    ];
    await openSettings();
    const refused: unknown[] = [];
    for (const name of ["PATH", "PDO_RUN_ID", "2FA", "TOKEN", ""]) {
      await type("settings-env-name-0", name);
      await settle(600);
      refused.push([name, look("settings-env-error-0") ?? look("settings-env-error-1")]);
    }
    await type("settings-env-name-0", "REGION");
    // Unmarked, a stored secret asks for its value; marked again, nothing changed.
    await click("settings-env-secret-1");
    await settle(600);
    refused.push(look("settings-env-error-1"), look("settings-env-row-1"));
    await click("settings-env-secret-1");
    await settle(600);
    expect([refused, daemon.sent(), shown("settings-env-error-1")]).toEqual([
      [
        ["PATH", ["`PATH` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared"]],
        ["PDO_RUN_ID", ["`PDO_RUN_ID` is reserved by PDO (PATH, HOME, PDO_*): it cannot be declared"]],
        ["2FA", ["`2FA` is not a valid variable name (letters, digits and _, not starting with a digit)"]],
        ["TOKEN", ["`TOKEN` is declared twice"]],
        ["", ["A variable needs a name"]],
        ["Type a value to unmark the secret"],
        ["{bad Variable name: TOKEN} {TOKEN value: (Type the new value)} [<eye> Mark as secret] instance [<x> Remove]"],
      ],
      [],
      false,
    ]);
  });

  it("says why it could not be read, or written, and what is still to write goes when the page closes", async () => {
    daemon.on("GET /settings/env", refuse("the store is locked", 503));
    const unread = await openSettings();
    expect([section("environment-variables")!.slice(-3), look("settings-env-add")]).toEqual([
      [
        "[off <plus>Variable] Tokens: [off {run_id}]‹Add a variable first› [off {node_id}]‹Add a variable first› [off {iter}]‹Add a variable first› [off {run_dir}]‹Add a variable first› [off {worktree}]‹Add a variable first› [off {repo}]‹Add a variable first›",
        "the store is locked‹the store is locked›",
        "<info>The lowest layer: a Project, a Run or a node redefines a name above it. Passed by the launch file, never on a command line. Reserved: PATH, HOME, PDO_*.",
      ],
      ["[off <plus>Variable]"],
    ]);
    unread.unmount();
    daemon.on("GET /settings/env", [{ name: "REGION", value: "eu", secret: false }]);
    daemon.on("PUT /settings/env", refuse("REGION is taken"));
    const app = await openSettings();
    await type("settings-env-value-0", "us");
    await settle(600);
    const failed = [status(), row("env").split(" ").slice(-3).join(" "), daemon.sent()];
    // The same value again is another try.
    const saving = held([]);
    daemon.on("PUT /settings/env", saving.answer);
    await type("settings-env-value-0", "us-1");
    await settle(600);
    failed.push(status());
    saving.release();
    await settle();
    failed.push(status());
    await type("settings-env-value-0", "us-2");
    app.unmount();
    expect([failed, daemon.sent()]).toEqual([
      [
        ["<circle-x>Not saved‹REGION is taken›"],
        "REGION is taken",
        ["PUT /settings/env [{\"name\":\"REGION\",\"value\":\"us\",\"secret\":false}]"],
        ["Saving…"],
        ["Saved"],
      ],
      [
        "PUT /settings/env [{\"name\":\"REGION\",\"value\":\"us-1\",\"secret\":false}]",
        "PUT /settings/env [{\"name\":\"REGION\",\"value\":\"us-2\",\"secret\":false}]",
      ],
    ]);
  });
});

describe("the provisioning rules", () => {
  const status = () => look(at("settings-section-body-worktree-provisioning").querySelector("[role=status]")!);
  const rows = () => ["copy", "hardlink", "symlink"].map((mode) => row(`provisioning-${mode}`));
  const plan = (over: object = {}) => ({ entries: [], rules: [], conflicts: [], ...over });
  const CONFLICT = plan({ conflicts: [{ scope: "instance", relative_path: ".env", modes: ["copy", "symlink"] }] });
  const PREVIEW = "POST /repos/provisioning/preview";
  beforeEach(() => {
    daemon.state.provisioning.instance = { copy: [".env"], hardlink: [], symlink: ["node_modules"] };
  });
  const asked = () => daemon.sent(/PUT|preview/);

  it("are written a moment after the last keystroke, one write after the other", async () => {
    await open("sandbox");
    const steps: unknown[] = [section("worktree-provisioning")];
    // A blank line is no rule.
    await fill("setting-provisioning-symlink", "node_modules\n\n");
    await settle(1000);
    expect(asked()).toEqual([]);
    const first = held({ copy: [], hardlink: [], symlink: [] });
    daemon.on("PUT /settings/provisioning", first.answer);
    await fill("setting-provisioning-copy", ".env\n\n  !.env.test ");
    await settle(599);
    steps.push([asked(), status()]);
    await settle(1);
    steps.push([asked(), status()]);
    await fill("setting-provisioning-hardlink", "target");
    await settle(600);
    steps.push([asked(), status()]);
    first.release();
    await settle();
    steps.push([asked(), status(), marks()]);
    daemon.on("PUT /settings/provisioning", refuse("`!.env.test` excludes nothing", 400));
    await fill("setting-provisioning-hardlink", "");
    await settle(600);
    steps.push([asked(), status(), rows()]);
    // Typed again, the refused rules are tried again.
    daemon.on("PUT /settings/provisioning", (sent: { body: unknown }) => sent.body);
    await fill("setting-provisioning-copy", ".env");
    await settle(600);
    steps.push([asked(), status()]);
    expect(steps).toEqual([
      [
        "Worktree provisioning",
        "<zap: Saved at once>‹Saved at once›",
        "Resolve against‹Bring files Git ignores (e.g. .env, local caches) from the main repository into this run's worktrees.⏎A repository to preview the rules on; nothing is stored›",
        "{/absolute/path/to/repository: (/absolute/path/to/repository)}",
        "Copy‹Independent copy. Edits in the worktree never touch the original. Uses disk space. Good for a .env you may tweak.⏎One pattern per line; !pattern excludes.⏎Rules add up Instance → Project → Run → Node. A finer level can change the mode or exclude (!) an inherited pattern.›",
        "{Copy patterns: .env}",
        "Hardlink‹Same file on disk, no extra space. In-place edits show up on both sides. Files only, same filesystem as the repository.⏎One pattern per line; !pattern excludes.⏎Rules add up Instance → Project → Run → Node. A finer level can change the mode or exclude (!) an inherited pattern.›",
        "{Hardlink patterns: ()}",
        "Symlink‹A link to the original path (a whole folder can be linked). Everything is shared, writes included. Good for large caches like node_modules.⏎One pattern per line; !pattern excludes.⏎Rules add up Instance → Project → Run → Node. A finer level can change the mode or exclude (!) an inherited pattern.›",
        "{Symlink patterns: node_modules}",
      ],
      [[], []],
      [["PUT /settings/provisioning {\"copy\":[\".env\",\"!.env.test\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], ["Saving…"]],
      [[], ["Saving…"]],
      [["PUT /settings/provisioning {\"copy\":[\".env\",\"!.env.test\"],\"hardlink\":[\"target\"],\"symlink\":[\"node_modules\"]}"], ["Saved"], []],
      [
        ["PUT /settings/provisioning {\"copy\":[\".env\",\"!.env.test\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"],
        ["<circle-x>Not saved‹`!.env.test` excludes nothing›"],
        ["{Copy patterns: .env⏎⏎ !.env.test }", "{Hardlink patterns: ()}", "{Symlink patterns: node_modules⏎⏎}"],
      ],
      [["PUT /settings/provisioning {\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], ["Saved"]],
    ]);
  });

  it("are tried on a repository first, and wait while two modes want the same path", async () => {
    daemon.on(PREVIEW, plan({ rules: [{ scope: "instance", mode: "copy", pattern: ".env", paths: [".env", "api/.env"], excluded_paths: ["web/.env"] }, { scope: "project", mode: "copy", pattern: "x", paths: ["x"], excluded_paths: [] }] }));
    await open("sandbox");
    await fill("setting-provisioning-repository", "/code/shop");
    await settle(150);
    const steps: unknown[] = [[asked(), rows(), shown("provisioning-resolved")]];
    daemon.on(PREVIEW, CONFLICT);
    await fill("setting-provisioning-symlink", ".env");
    await settle(1000);
    // On hover, which path and which modes.
    expect([...document.querySelectorAll<HTMLElement>(".set-prov__end [title]")].map((el) => el.title).filter((title) => title.includes("keep"))).toEqual([".env: copy and symlink; keep one", ".env: copy and symlink; keep one"]);
    steps.push([asked(), rows(), status()]);
    daemon.on(PREVIEW, refuse("/code/shop is not a repository", 400));
    await fill("setting-provisioning-symlink", "node_modules\ndist");
    await settle(1000);
    steps.push([asked(), look("setting-row-provisioning-repository")!.at(-1), status()]);
    daemon.on(PREVIEW, plan());
    await fill("setting-provisioning-symlink", "dist");
    await settle(1000);
    steps.push([asked(), status()]);
    // Its answer awaited, nothing is written.
    const late = held(plan());
    daemon.on(PREVIEW, late.answer);
    await fill("setting-provisioning-symlink", "dist\nbuild");
    await settle(3000);
    steps.push([daemon.sent(/PUT/), status()]);
    late.release();
    await settle(1000);
    steps.push([daemon.sent(/PUT/), status()]);
    // Typed in one go: tried once, on the last of it.
    await fill("setting-provisioning-symlink", "dist\nbui");
    await settle(100);
    await fill("setting-provisioning-symlink", "dist\nbuild");
    await settle(1000);
    steps.push(daemon.sent(/preview/).length);
    await fill("setting-provisioning-repository", "");
    steps.push([rows(), shown("provisioning-resolved")]);
    // Back to the rules there were on opening: a change like another. A blank line more is none.
    await fill("setting-provisioning-symlink", "node_modules");
    await settle(1000);
    steps.push([daemon.sent(/PUT/), status()]);
    await fill("setting-provisioning-symlink", "node_modules\n\n");
    await settle(1000);
    steps.push(daemon.sent(/PUT/));
    expect(steps).toEqual([
      [
        [
          "POST /repos/provisioning/preview {\"repository\":\"/code/shop\",\"git_ref\":\"HEAD\",\"scope\":\"instance\",\"rules\":{\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]},\"inherited\":[],\"project_id\":null}",
        ],
        ["{Copy patterns: .env} 3", "{Hardlink patterns: ()} 0", "{Symlink patterns: node_modules} 0"],
        true,
      ],
      [
        [
          "POST /repos/provisioning/preview {\"repository\":\"/code/shop\",\"git_ref\":\"HEAD\",\"scope\":\"instance\",\"rules\":{\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\".env\"]},\"inherited\":[],\"project_id\":null}",
        ],
        ["{bad Copy patterns: .env} <circle-x>conflict", "{Hardlink patterns: ()} 0", "{bad Symlink patterns: .env} <circle-x>conflict"],
        [],
      ],
      [
        [
          "POST /repos/provisioning/preview {\"repository\":\"/code/shop\",\"git_ref\":\"HEAD\",\"scope\":\"instance\",\"rules\":{\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"node_modules\",\"dist\"]},\"inherited\":[],\"project_id\":null}",
        ],
        "/code/shop is not a repository‹/code/shop is not a repository›",
        [],
      ],
      [
        [
          "POST /repos/provisioning/preview {\"repository\":\"/code/shop\",\"git_ref\":\"HEAD\",\"scope\":\"instance\",\"rules\":{\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"dist\"]},\"inherited\":[],\"project_id\":null}",
          "PUT /settings/provisioning {\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"dist\"]}",
        ],
        ["Saved"],
      ],
      [[], []],
      [["PUT /settings/provisioning {\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"dist\",\"build\"]}"], ["Saved"]],
      1,
      [["{Copy patterns: .env}", "{Hardlink patterns: ()}", "{Symlink patterns: dist⏎build}"], false],
      [["PUT /settings/provisioning {\"copy\":[\".env\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], ["Saved"]],
      [],
    ]);
  });

  it("are not lost when Settings closes before they were written", async () => {
    const left: unknown[] = [];
    const app = await openSettings();
    /** Types a rule, closes at once, and reads what the daemon and the person got. */
    const leave = async (name: string, repository: string, wait: number, preview: unknown) => {
      daemon.on(PREVIEW, plan());
      await app.set({ open: true });
      await go("sandbox");
      await fill("setting-provisioning-repository", repository);
      await settle(1000);
      daemon.on(PREVIEW, preview);
      await fill("setting-provisioning-copy", `.env\n${name}`);
      await settle(wait);
      daemon.sent(/./);
      await app.set({ open: false });
      await settle(10);
      const sent = daemon.sent(/./);
      // Checked again on the way out, on the repository the page showed.
      const [checks, writes] = [/^POST .*preview/, /^PUT/].map((what) => sent.filter((line) => what.test(line)));
      left.push([name, writes, toasts(), ...checks.map((line) => JSON.parse(line.slice(line.indexOf("{"))).repository)]);
      act(resetToasts);
    };
    await leave("no-preview", "", 100, plan());
    await leave("checked-after", "/code/shop", 10, plan());
    await leave("conflict-after", "/code/shop", 10, CONFLICT);
    await leave("unreadable-after", "/code/shop", 10, refuse("no such folder", 400));
    await leave("conflict-known", "/code/shop", 1000, CONFLICT);
    await leave("unreadable-known", "/code/shop", 1000, refuse("no such folder", 400));
    await leave("checked-before", "/code/shop", 500, plan());
    expect(left).toEqual([
      ["no-preview", ["PUT /settings/provisioning {\"copy\":[\".env\",\"no-preview\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], []],
      ["checked-after", ["PUT /settings/provisioning {\"copy\":[\".env\",\"checked-after\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], [], "/code/shop"],
      ["conflict-after", [], ["warning: Provisioning not saved: fix the conflict first"], "/code/shop"],
      ["unreadable-after", [], ["warning: Provisioning not saved: no such folder"], "/code/shop"],
      ["conflict-known", [], ["warning: Provisioning not saved: fix the conflict first"]],
      ["unreadable-known", [], ["warning: Provisioning not saved: no such folder"]],
      ["checked-before", ["PUT /settings/provisioning {\"copy\":[\".env\",\"checked-before\"],\"hardlink\":[],\"symlink\":[\"node_modules\"]}"], []],
    ]);
  });

  it("are only read by a person who may not change them, and say why they cannot be read", async () => {
    daemon.state.denied["instance_settings update"] = "Ask an administrator.";
    const app = await open("sandbox");
    expect([status(), rows()]).toEqual([["<lock>Ask an administrator."], ["{off Copy patterns: .env}", "{off Hardlink patterns: ()}", "{off Symlink patterns: node_modules}"]]);
    app.unmount();
    delete daemon.state.denied["instance_settings update"];
    daemon.on("GET /settings/provisioning", refuse("the store is locked", 503));
    await open("sandbox");
    expect(section("worktree-provisioning")!.filter((l) => /locked|off/.test(l))).toEqual(["the store is locked‹the store is locked›", "{off Copy patterns: (.env)}", "{off Hardlink patterns: ()}", "{off Symlink patterns: (node_modules)}"]);
  });
});

describe("the staging profiles", () => {
  const panel = () => look("staging-profiles-panel");
  const error = () => look("staging-profiles-error");
  const PUT = /PUT|DELETE/;

  it("show what each one stages, from the default and beyond", async () => {
    daemon.state.staging.mine = {
      ...stagingProfile("mine", { disabled: [".claude/plugins"], extras: [".ssh/config", "tools"], env: { LANG: "C", EMPTY: "" }, image: { kind: "registry", ref: "ghcr.io/acme/box:1" } }),
      inactive_disabled: [".codex"],
      redundant_extras: [".claude/skills"],
    };
    daemon.state.staging.bare = { ...stagingProfile("bare"), entries: [{ path: "gone", kind: "file", from_default: false, enabled: true, resynthesised: false, note: null, sensitive: false, exists: false }], image: { kind: "dockerfile", path: "/home/me/Dockerfile.chrome" } } as never;
    const wait = held(null);
    daemon.on("GET /settings/sandbox-profiles", () => wait.answer().then(() => ({ profiles: Object.values(daemon.state.staging), home: "/home/me" })));
    await open("sandbox");
    const reading = panel();
    wait.release();
    await settle();
    await click("staging-profile-row-mine");
    const mine = panel();
    await click("staging-profile-row-bare");
    expect([reading, mine, panel()]).toEqual([
      ["<loader-circle> Loading"],
      [
        "[[full built-in]]",
        "[[minimal built-in]]",
        "[on [mine edited] [<trash2> Delete mine]]",
        "[[bare edited] [<trash2> Delete bare]]",
        "Floor‹Always applied, not editable›",
        "Valid credentials .claude/.credentials.json",
        "From the default",
        "{on } .claude/skills‹.claude/skills›",
        "dir",
        "{} .claude/plugins‹.claude/plugins›",
        "dir",
        "Extras [<file-plus>File] [<folder-plus>Folder]‹Copied into the Run's staging, never bind-mounted›",
        "~/.ssh/config dir secrets [<x> Remove .ssh/config]",
        "~/tools dir [<x> Remove tools]",
        "<shield-alert> Stages secrets .ssh, .aws, .gnupg‹Copied, not shared, but the container can read them (.ssh, .aws, .gnupg)›",
        "Environment‹Posed at container creation, for every session of the Run; HOME, PDO_DAEMON_URL, PDO_RUN_ID are set by the daemon and refused›",
        "LANG = C‹C› [<x> Remove LANG]",
        "EMPTY = (empty) [<x> Remove EMPTY]",
        "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
        "<shield-alert> Not a secret store clear in the database · docker inspect‹Stored in clear in the database, copied into the Run's frozen event log, readable with docker inspect; kept out of the daemon log (names only)›",
        "Image",
        "{Image source: default | dockerfile | (registry)} {Image reference: ghcr.io/acme/box:1} [Set]",
        "<triangle-alert> No local build to fall back on a failed pull fails the Run‹An explicit ref has no Dockerfile, hence no content hash and nothing to rebuild: a failed pull fails the Run, naming the ref. Nothing checks that the image contains the harness.›",
        "Inactive .codex‹Remembered, but not in this version's default›",
        "Already in the default .claude/skills‹Kept in case the default drops them›",
      ],
      [
        "[[full built-in]]",
        "[[minimal built-in]]",
        "[[mine edited] [<trash2> Delete mine]]",
        "[on [bare edited] [<trash2> Delete bare]]",
        "Floor‹Always applied, not editable›",
        "Valid credentials .claude/.credentials.json",
        "From the default None: bare is the floor",
        "Extras [<file-plus>File] [<folder-plus>Folder]‹Copied into the Run's staging, never bind-mounted›",
        "~/gone file missing [<x> Remove gone]",
        "Environment‹Posed at container creation, for every session of the Run; HOME, PDO_DAEMON_URL, PDO_RUN_ID are set by the daemon and refused› None",
        "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
        "<shield-alert> Not a secret store clear in the database · docker inspect‹Stored in clear in the database, copied into the Run's frozen event log, readable with docker inspect; kept out of the daemon log (names only)›",
        "Image",
        "{Image source: default | (dockerfile) | registry} {Dockerfile path: /home/me/Dockerfile.chrome}‹Self-contained (empty build context, no COPY); its bytes' SHA-256 tags the image, a suffix names it› [<folder-search> Browse for a Dockerfile] [Set]",
      ],
    ]);
  });

  it("write each gesture whole, at once, and tell the rest of Settings", async () => {
    await open("sandbox");
    const steps: unknown[] = [];
    const did = async (name: string, gesture: () => Promise<unknown>) => {
      await gesture();
      steps.push([name, ...daemon.sent(PUT)]);
    };
    await did("another one shown", () => click("staging-profile-row-minimal"));
    await did("an entry of the default left out", () => click(at("staging-entry-.claude/skills").querySelector("[role=checkbox], input")!));
    await did("and put back", () => click(at("staging-entry-.claude/plugins").querySelector("[role=checkbox], input")!));
    await did("a variable", async () => {
      await type("staging-env-new-key", " LANG ");
      await type("staging-env-new-value", "C");
      await click("staging-env-add");
    });
    await did("another, by the keyboard", async () => {
      await type("staging-env-new-key", "EMPTY");
      await press("Enter", {}, at("staging-env-new-value"));
    });
    await did("a reserved one", async () => {
      await type("staging-env-new-key", "HOME");
      await click("staging-env-add");
    });
    steps.push([error(), (at("staging-env-new-key") as HTMLInputElement).value]);
    await did("a variable removed", () => click("staging-env-remove-LANG"));
    await did("an image to choose", () => type("staging-image-kind", "registry"));
    steps.push(look("staging-profile-image"));
    await did("chosen", async () => {
      await type("staging-image-ref", " ghcr.io/acme/box:1 ");
      await press("Enter", {}, at("staging-image-ref"));
    });
    await did("a Dockerfile to choose", () => type("staging-image-kind", "dockerfile"));
    steps.push(look("staging-profile-image"));
    await did("chosen", async () => {
      await type("staging-image-path", "/home/me/Dockerfile.chrome");
      await click("staging-image-set");
    });
    await did("back to the default image", () => type("staging-image-kind", "default"));
    steps.push([marks(), footer(), look("staging-profile-row-minimal")]);
    expect(steps).toEqual([
      ["another one shown"],
      [
        "an entry of the default left out",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/plugins\",\".claude/skills\"],\"extras\":[],\"env\":{},\"image\":null}",
      ],
      ["and put back", "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{},\"image\":null}"],
      ["a variable", "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"LANG\":\"C\"},\"image\":null}"],
      [
        "another, by the keyboard",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"LANG\":\"C\",\"EMPTY\":\"\"},\"image\":null}",
      ],
      ["a reserved one"],
      [
        [
          "`HOME` is set by the daemon for every sandboxed Run and cannot be overridden — the container's home, its daemon URL and its Run id all depend on it.‹`HOME` is set by the daemon for every sandboxed Run and cannot be overridden — the container's home, its daemon URL and its Run id all depend on it.›",
        ],
        "HOME",
      ],
      [
        "a variable removed",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"EMPTY\":\"\"},\"image\":null}",
      ],
      ["an image to choose"],
      [
        "Image",
        "{Image source: default | dockerfile | (registry)} {Image reference: (ghcr.io/owner/image:tag)} [off Set]",
        "<triangle-alert> No local build to fall back on a failed pull fails the Run‹An explicit ref has no Dockerfile, hence no content hash and nothing to rebuild: a failed pull fails the Run, naming the ref. Nothing checks that the image contains the harness.›",
      ],
      [
        "chosen",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"EMPTY\":\"\"},\"image\":{\"kind\":\"registry\",\"ref\":\"ghcr.io/acme/box:1\"}}",
      ],
      ["a Dockerfile to choose"],
      [
        "Image",
        "{Image source: default | (dockerfile) | registry} {Dockerfile path: (/path/to/Dockerfile.chrome-dev)}‹Self-contained (empty build context, no COPY); its bytes' SHA-256 tags the image, a suffix names it› [<folder-search> Browse for a Dockerfile] [off Set]",
      ],
      [
        "chosen",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"EMPTY\":\"\"},\"image\":{\"kind\":\"dockerfile\",\"path\":\"/home/me/Dockerfile.chrome\"}}",
      ],
      [
        "back to the default image",
        "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"EMPTY\":\"\"},\"image\":null}",
      ],
      [[], null, ["[minimal edited]"]],
    ]);
    expect(daemon.sent(/./)).toEqual([]);
  });

  it("keep the variables and the image of a profile whose entries change, and say why a change is refused", async () => {
    // An edited built-in one has something to delete.
    daemon.state.staging.minimal = { ...stagingProfile("minimal", { env: { LANG: "C" }, image: { kind: "registry", ref: "ghcr.io/acme/box:1" } }), virtual: true };
    const heard = vi.fn();
    window.addEventListener(SETTINGS_CHANGED, heard);
    await open("sandbox");
    const steps: unknown[] = [section("staging-profiles")!.slice(0, 4)];
    await click("staging-profile-row-minimal");
    const skills = () => at("staging-entry-.claude/skills").querySelector("[role=checkbox], input")!;
    await click(skills());
    steps.push([daemon.sent(PUT), heard.mock.calls.length, error()]);
    daemon.on("PUT /settings/sandbox-profiles/minimal", refuse("`.claude/skills` is not in this version's default", 400));
    await click(skills());
    steps.push([daemon.sent(PUT), heard.mock.calls.length, error(), look("staging-entry-.claude/skills")]);
    window.removeEventListener(SETTINGS_CHANGED, heard);
    expect(steps).toEqual([
      [
        "Staging profiles",
        "<zap: Saved at once>‹Saved at once› [<plus> New staging profile]",
        "[on [full built-in]]",
        "[[minimal edited] [<trash2> Delete minimal]]",
      ],
      [
        [
          "PUT /settings/sandbox-profiles/minimal {\"disabled\":[\".claude/skills\"],\"extras\":[],\"env\":{\"LANG\":\"C\"},\"image\":{\"kind\":\"registry\",\"ref\":\"ghcr.io/acme/box:1\"}}",
        ],
        1,
        null,
      ],
      [
        [
          "PUT /settings/sandbox-profiles/minimal {\"disabled\":[],\"extras\":[],\"env\":{\"LANG\":\"C\"},\"image\":{\"kind\":\"registry\",\"ref\":\"ghcr.io/acme/box:1\"}}",
        ],
        1,
        ["`.claude/skills` is not in this version's default‹`.claude/skills` is not in this version's default›"],
        ["{} .claude/skills‹.claude/skills›", "dir"],
      ],
    ]);
  });

  it("take a file or a folder of the home, and nothing outside it", async () => {
    daemon.on("GET /fs/browse", ({ query }: Sent) => {
      const path = query.path ?? "/home/me";
      const entry = (name: string, kind: string) => ({ name, path: `${path}/${name}`, kind, is_dir: kind === "dir", is_git_repo: false, is_symlink: false });
      return { path, parent: "/home", entries: [entry("tools", "dir"), ...(query.files ? [entry(".npmrc", "file")] : [])], truncated: false, error: null };
    });
    await open("sandbox");
    daemon.sent();
    const steps: unknown[] = [];
    const asked = () => daemon.sent(/browse|PUT/);
    await click("staging-extra-add-file");
    steps.push([asked(), look(document.querySelector("[aria-modal=true]")!)]);
    const entry = (name: string) => [...document.querySelectorAll("[data-testid=fs-browse-entry]")].find((e) => e.textContent!.includes(name))!;
    await click(entry(".npmrc"));
    await click("fs-browse-select");
    steps.push([asked(), shown("fs-browse-select"), look("staging-extra-.npmrc")]);
    await click("staging-extra-add-folder");
    steps.push(asked());
    await click(entry("tools"));
    await click("fs-browse-select");
    steps.push(asked());
    // The home itself, then the folder above it.
    for (const up of [0, 1]) {
      await click("staging-extra-add-folder");
      if (up) await click("fs-browse-up");
      await click("fs-browse-select");
      steps.push([daemon.sent(PUT), error()]);
    }
    await click("staging-extra-remove-.npmrc");
    steps.push([daemon.sent(PUT), error()]);
    expect(steps).toEqual([
      [
        ["GET /fs/browse {\"path\":\"/home/me\",\"files\":\"true\",\"hidden\":\"true\"}"],
        [
          "Add a file to stage",
          "[<arrow-up> Up one level] /home /me‹/home/me›",
          "[<minus> Zoom out] [100%] [<plus> Zoom in]",
          "[<maximize2> Expand]",
          "[<folder> tools]‹tools›",
          "[<file> .npmrc]‹.npmrc›",
          "[Cancel] [off Add to the profile]",
        ],
      ],
      [
        ["PUT /settings/sandbox-profiles/full {\"disabled\":[],\"extras\":[\".npmrc\"],\"env\":{},\"image\":null}"],
        false,
        ["~/.npmrc dir [<x> Remove .npmrc]"],
      ],
      ["GET /fs/browse {\"path\":\"/home/me\",\"hidden\":\"true\"}"],
      [
        "GET /fs/browse {\"path\":\"/home/me/tools\",\"hidden\":\"true\"}",
        "PUT /settings/sandbox-profiles/full {\"disabled\":[],\"extras\":[\".npmrc\",\"tools\"],\"env\":{},\"image\":null}",
      ],
      [
        [],
        [
          "`/home/me` must live under your home directory (/home/me) — an entry is a path relative to `$HOME`.‹`/home/me` must live under your home directory (/home/me) — an entry is a path relative to `$HOME`.›",
        ],
      ],
      [
        [],
        [
          "`/home` must live under your home directory (/home/me) — an entry is a path relative to `$HOME`.‹`/home` must live under your home directory (/home/me) — an entry is a path relative to `$HOME`.›",
        ],
      ],
      [["PUT /settings/sandbox-profiles/full {\"disabled\":[],\"extras\":[\"tools\"],\"env\":{},\"image\":null}"], null],
    ]);
  });

  it("are created as a copy of the default, and offered at once as the sandbox by default", async () => {
    await open("sandbox");
    await click("staging-profile-new");
    const steps: unknown[] = [[at("staging-profile-new-name") === document.activeElement, look("staging-profile-create")]];
    await type("staging-profile-new-name", "  ");
    await press("Enter", {}, at("staging-profile-new-name"));
    steps.push([daemon.sent(), look("staging-profile-create")]);
    daemon.on("PUT /settings/sandbox-profiles/Mine", refuse("`Mine`: lowercase letters, digits and - only", 400));
    await type("staging-profile-new-name", " Mine ");
    await click("staging-profile-create");
    steps.push([daemon.sent(), error(), shown("staging-profile-new-name")]);
    await type("staging-profile-new-name", "mine");
    await press("Enter", {}, at("staging-profile-new-name"));
    steps.push([daemon.sent(), error(), shown("staging-profile-new-name"), panel()!.slice(0, 4), row("default-sandbox")]);
    await click("staging-profile-new");
    const kept = await press("Escape", {}, at("staging-profile-new-name"));
    steps.push([kept, shown("staging-profile-new-name"), shown("settings-surface")]);
    expect(steps).toEqual([
      [true, ["[off Create]"]],
      [[], ["[off Create]"]],
      [
        ["PUT /settings/sandbox-profiles/Mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":null}"],
        ["`Mine`: lowercase letters, digits and - only‹`Mine`: lowercase letters, digits and - only›"],
        true,
      ],
      [
        ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":null}"],
        null,
        false,
        ["[[full built-in]]", "[[minimal built-in]]", "[on [mine edited] [<trash2> Delete mine]]", "Floor‹Always applied, not editable›"],
        "{setting-default-sandbox: (off (host)) | full (built-in) | minimal (built-in) | mine}",
      ],
      [false, false, true],
    ]);
  });

  it("are deleted once the person has read what points at them", async () => {
    daemon.state.staging.mine = stagingProfile("mine");
    daemon.state.staging.other = stagingProfile("other");
    await open("sandbox");
    const dialog = () => look(document.querySelector("dialog, [role=dialog]:not([data-testid=settings-surface] *)") ?? document.body)?.slice(0, 8);
    const said: unknown[] = [];
    for (const over of [
      {},
      { instance_default: true, triggers: [{ name: "nightly", enabled: true }, { name: "weekly", enabled: false }], runs: [{ run_id: "r1" }] },
      { triggers: [{ name: "nightly", enabled: true }], runs: [{ run_id: "r1" }, { run_id: "r2" }] },
    ]) {
      daemon.on("GET /settings/sandbox-profiles/mine/referents", { name: "mine", instance_default: false, triggers: [], runs: [], ...over });
      await click("staging-profile-delete-mine");
      said.push(dialog());
      await press("Escape");
    }
    expect([said, daemon.sent()]).toEqual([
      [
        ["Delete profile mine?‹Delete profile mine?›", "[100%] [<maximize2> Expand] [<x> Close]", "Nothing points at it", "[Cancel] [Delete]"],
        [
          "Delete profile mine?‹Delete profile mine?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Next Run of 3 referents fails",
          "instance default, trigger nightly, trigger weekly (disabled)‹instance default, trigger nightly, trigger weekly (disabled)›",
          "1 running Run unaffected‹They froze their entry list at start›",
          "[Cancel] [Delete]",
        ],
        [
          "Delete profile mine?‹Delete profile mine?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Next Run of 1 referent fails",
          "trigger nightly‹trigger nightly›",
          "2 running Runs unaffected‹They froze their entry list at start›",
          "[Cancel] [Delete]",
        ],
      ],
      [],
    ]);
    const confirm = () => click([...document.querySelectorAll(".d-btn--danger")].at(-1)!);
    daemon.on("DELETE /settings/sandbox-profiles/mine", refuse("a Run is starting with it"));
    await click("staging-profile-delete-mine");
    await confirm();
    const failed = error();
    await press("Escape");
    daemon.on("GET /settings/sandbox-profiles/mine/referents", refuse("no such profile", 404));
    await click("staging-profile-delete-mine");
    const unknown = error();
    await click("staging-profile-delete-other");
    await confirm();
    expect([failed, unknown, daemon.sent(), panel()!.slice(0, 4), error()]).toEqual([
      ["a Run is starting with it‹a Run is starting with it›"],
      ["no such profile‹no such profile›"],
      ["DELETE /settings/sandbox-profiles/mine", "DELETE /settings/sandbox-profiles/other"],
      ["[on [full built-in]]", "[[minimal built-in]]", "[[mine edited] [<trash2> Delete mine]]", "Floor‹Always applied, not editable›"],
      null,
    ]);
  });

  it("are only read by a person who may not change them, and say why they cannot be read", async () => {
    daemon.state.staging.mine = stagingProfile("mine", { extras: ["tools"], env: { LANG: "C" } });
    Object.assign(daemon.state.denied, { "sandbox_profile create": "You may not create one.", "sandbox_profile update mine": "You may not change mine.", "sandbox_profile delete mine": "You may not delete mine." });
    const app = await open("sandbox");
    const steps: unknown[] = [await why("staging-profile-new"), look("staging-profile-refused")];
    await click("staging-profile-row-mine");
    steps.push(look("staging-profile-refused"), await why("staging-profile-delete-mine"), panel()!.filter((l) => l.includes("off")));
    expect(steps).toEqual([
      "New staging profileYou may not create one.",
      ["<lock> You may not create one."],
      ["<lock> You may not change mine."],
      "Delete mineYou may not delete mine.",
      [
        "[on [mine edited] [off <trash2> Delete mine]]",
        "{off on } .claude/skills‹.claude/skills›",
        "{off on } .claude/plugins‹.claude/plugins›",
        "~/tools dir [off <x> Remove tools]",
        "LANG = C‹C› [off <x> Remove LANG]",
        "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
        "{off Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›",
      ],
    ]);
    app.unmount();
    daemon.on("GET /settings/sandbox-profiles", refuse("the store is locked", 503));
    await open("sandbox");
    expect(error()).toEqual(["the store is locked‹the store is locked›"]);
  });
});

describe("the rows combined in Stats", () => {
  const member = (key: string, name: string, over: object = {}) => ({ key, name, origin: "combine", created_at: "2025-12-30T10:00:00Z", ...over });
  const COMBINED = [
    { dimension: "couple", scope: "p1/n1", scope_name: "tester", absorbent: { key: "c1", name: "opus · high" }, members: [member("c2", "opus · low")] },
    { dimension: "pipeline", scope: "", scope_name: "", absorbent: { key: "p1", name: "implement" }, members: [member("p0", "implement-old", { origin: "rename" }), member("p2", "implement-2")] },
    { dimension: "node", scope: "p1", scope_name: "implement", absorbent: { key: "n1", name: "tester" }, members: [member("n2", "test", { created_at: "" })] },
    { dimension: "model", scope: "", scope_name: "", absorbent: { key: "m1", name: "opus-5" }, members: [member("m2", "opus")] },
    { dimension: "effort", scope: "m1", scope_name: "opus-5", absorbent: { key: "e1", name: "high" }, members: [member("", "not set")] },
  ];

  it("are listed by kind, and separated at once", async () => {
    const app = await openSettings();
    const nothing = section("stats-absorptions");
    daemon.state.absorptions = COMBINED;
    // Read again each time Settings opens.
    await app.set({ open: false });
    await app.set({ open: true });
    expect([nothing, section("stats-absorptions")]).toEqual([
      [
        "Stats absorptions",
        "<zap: Saved at once>‹Saved at once›",
        "<combine>Nothing combined‹In Stats, Ctrl/Cmd-click two rows and choose Combine; renaming a pipeline in the library combines its old and new name by itself.›",
      ],
      [
        "Stats absorptions",
        "<zap: Saved at once>‹Saved at once›",
        "Pipelines",
        "<combine> implement‹implement› keeps its name",
        "implement-old‹implement-old› renamed on 2025-12-30 [<x> Uncombine implement-old]‹Uncombine implement-old›",
        "implement-2‹implement-2› combined in Stats on 2025-12-30 [<x> Uncombine implement-2]‹Uncombine implement-2›",
        "Nodes",
        "<combine> tester‹tester› in implement keeps its name",
        "test‹test› combined in Stats [<x> Uncombine test]‹Uncombine test›",
        "Models",
        "<combine> opus-5‹opus-5› keeps its name",
        "opus‹opus› combined in Stats on 2025-12-30 [<x> Uncombine opus]‹Uncombine opus›",
        "Efforts",
        "<combine> high‹high› Effort · opus-5 keeps its name",
        "not set‹not set› combined in Stats on 2025-12-30 [<x> Uncombine not set]‹Uncombine not set›",
        "Couples",
        "<combine> opus · high‹opus · high› Couple · tester keeps its name",
        "opus · low‹opus · low› combined in Stats on 2025-12-30 [<x> Uncombine opus · low]‹Uncombine opus · low›",
      ],
    ]);
    const parts = () => document.querySelectorAll("[data-testid=stats-uncombine]");
    // The kit's button, readable and lit on hover like the others (#906).
    expect([...parts()].every((part) => part.matches(".d-icon.d-icon--sm"))).toBe(true);
    const wait = held({ absorptions: COMBINED.slice(1) });
    daemon.on("DELETE /stats/absorptions/member", wait.answer);
    await click(parts()[5]);
    const busy = [...parts()].map((b) => (b as HTMLButtonElement).disabled);
    wait.release();
    await settle();
    const left = [...document.querySelectorAll("[data-testid=stats-absorption-absorbent]")].map((a) => a.textContent);
    await click(parts()[4]);
    await click(parts()[0]);
    daemon.on("DELETE /stats/absorptions/member", refuse("it is being counted", 503));
    await click(parts()[0]);
    expect([busy, left, daemon.sent(), look("stats-absorptions-error"), parts().length]).toEqual([
      [true, true, true, true, true, true],
      ["implement", "tester", "opus-5", "high"],
      [
        "DELETE /stats/absorptions/member {\"dimension\":\"couple\",\"scope\":\"p1/n1\",\"member\":\"c2\"}",
        "DELETE /stats/absorptions/member {\"dimension\":\"effort\",\"scope\":\"m1\",\"member\":\"\"}",
        "DELETE /stats/absorptions/member {\"dimension\":\"pipeline\",\"member\":\"p0\"}",
        "DELETE /stats/absorptions/member {\"dimension\":\"pipeline\",\"member\":\"p0\"}",
      ],
      ["it is being counted"],
      5,
    ]);
    app.unmount();
    daemon.on("GET /stats/absorptions", refuse("the store is locked", 503));
    await openSettings();
    expect(section("stats-absorptions")).toEqual(["Stats absorptions", "<zap: Saved at once>‹Saved at once›", "the store is locked"]);
  });
});
