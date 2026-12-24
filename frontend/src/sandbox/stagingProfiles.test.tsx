/**
 * The staging profiles, in Settings › Sandbox: who may change one, its image, its variables, and what
 * the screen says when something is missing. `settings/savedAtOnce` plays the gestures on their entries.
 */
import { afterEach, beforeEach, expect, it } from "vitest";
import type { SandboxProfileReferents } from "./model/sandbox";
import { stagingProfile, type SettingsDaemon } from "../test/settingsDaemon";
import { go, openSettings, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look, press, settle, shown, type, why } from "../test/steps";
import { table } from "../test/table";
import { held, refuse, type Sent } from "../test/workspaceDaemon";
import { dockerfileStartDir, relativiseToHome } from "./model/paths";

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
});
afterEach(stopSettings);

const open = async () => {
  const app = await openSettings();
  await go("sandbox");
  await settle(100);
  return app;
};
const PUT = /PUT|DELETE/;
const panel = () => look("staging-profiles-panel")!;
const error = () => look("staging-profiles-error");
/** The question asked before a profile is deleted. */
const dialog = () => document.querySelector<HTMLElement>("dialog:has([data-testid=staging-profile-delete-dialog])");
const image = () => look("staging-profile-image")!.slice(1);
const values = (...ids: string[]) => ids.map((id) => (at(id) as HTMLInputElement).value);

it("a profile a person may not change is only read, and the bin of a row is about that row", async () => {
  daemon.state.staging = { full: stagingProfile("full"), lean: stagingProfile("lean") };
  const WHY = "You can't change staging profiles. Ask an administrator.";
  Object.assign(daemon.state.denied, { "sandbox_profile create": WHY, "sandbox_profile update full": WHY, "sandbox_profile delete full": WHY });
  await open();
  daemon.sent();
  expect(look("staging-profile-refused")).toEqual(["<lock> You can't change staging profiles. Ask an administrator."]);
  expect(panel().filter((line) => line.includes("off "))).toEqual([
    "[on [full edited] [off <trash2> Delete full]]",
    "{off on } .claude/skills‹.claude/skills›",
    "{off on } .claude/plugins‹.claude/plugins›",
    "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
    "{off Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›",
  ]);
  await click("staging-profile-new");
  await click("staging-profile-delete-full");
  expect([shown("staging-profile-new-name"), shown("staging-profile-delete-dialog"), daemon.sent()]).toEqual([false, false, []]);
  expect(await why("staging-profile-new")).toContain(WHY);
  // The other profile is this person's to change: its row is not the one that is open.
  const named = at("staging-profile-row-lean").closest("[role=option]")!;
  expect(named.getAttribute("aria-selected")).toBe("false");
  await click("staging-profile-delete-lean");
  expect([daemon.sent(/referents/), look(dialog()!)]).toEqual([["GET /settings/sandbox-profiles/lean/referents"], ["Delete profile lean?‹Delete profile lean?›", "[100%] [<maximize2> Expand] [<x> Close]", "Nothing points at it", "[Cancel] [Delete]"]]);
  await press("Escape");
  await settle(300);
  expect([dialog(), shown("settings-surface")]).toEqual([null, true]);
  expect(look("staging-profiles-panel", { roles: true })![0]).toEqual("(Staging profiles) [on [full edited] [off <trash2> Delete full]]");
  await click("staging-profile-row-lean");
  expect([shown("staging-profile-refused"), panel().filter((line) => line.includes("off "))]).toEqual([false, ["[[full edited] [off <trash2> Delete full]]", "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]"]]);
});

it("the image of a profile is the default one, a Dockerfile of the machine, or a reference", async () => {
  daemon.state.staging = { mine: stagingProfile("mine") };
  daemon.on("GET /fs/browse", ({ query }: Sent) => {
    const path = query.path ?? "/home/me";
    return { path, parent: "/home", entries: [{ name: "Dockerfile.dev", path: `${path}/Dockerfile.dev`, kind: "file", is_dir: false, is_git_repo: false, is_symlink: false }], truncated: false, error: null };
  });
  await open();
  daemon.sent();
  const steps: unknown[] = [image()];
  await type("staging-image-kind", "default");
  steps.push(daemon.sent(PUT));
  await type("staging-image-kind", "dockerfile");
  steps.push(image());
  await type("staging-image-path", "   ");
  steps.push(image()[0].includes("[off Set]"));
  await type("staging-image-path", " /srv/images/Dockerfile ");
  await click("staging-image-set");
  steps.push(daemon.sent(PUT));
  await click("staging-image-browse");
  steps.push([daemon.sent(/browse/), look(document.querySelector("[aria-modal=true]")!)]);
  await click([...document.querySelectorAll<HTMLElement>("[aria-modal=true] button")].find((b) => b.textContent === "Cancel")!);
  await settle(300);
  steps.push([document.querySelector("[aria-modal=true]"), daemon.sent(PUT)]);
  await click("staging-image-browse");
  await click(document.querySelector("[data-testid=fs-browse-entry]")!);
  await click("fs-browse-select");
  await settle(300);
  steps.push([document.querySelector("[aria-modal=true]"), daemon.sent(PUT), values("staging-image-path")]);
  await type("staging-image-kind", "registry");
  await press("Enter", {}, at("staging-image-ref"));
  steps.push([daemon.sent(PUT), image()]);
  await type("staging-image-ref", " ghcr.io/acme/box:1 ");
  await press("a", {}, at("staging-image-ref"));
  steps.push(daemon.sent(PUT));
  await press("Enter", {}, at("staging-image-ref"));
  steps.push(daemon.sent(PUT));
  await type("staging-image-ref", "ghcr.io/acme/box:2");
  await click("staging-image-set");
  steps.push(daemon.sent(PUT));
  await type("staging-image-kind", "default");
  steps.push([daemon.sent(PUT), image()]);
  expect(steps).toEqual([
    ["{Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›"],
    [],
    [
      "{Image source: default | (dockerfile) | registry} {Dockerfile path: (/path/to/Dockerfile.chrome-dev)}‹Self-contained (empty build context, no COPY); its bytes' SHA-256 tags the image, a suffix names it› [<folder-search> Browse for a Dockerfile] [off Set]",
    ],
    true,
    ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":{\"kind\":\"dockerfile\",\"path\":\"/srv/images/Dockerfile\"}}"],
    [
      ["GET /fs/browse {\"path\":\"/srv/images\",\"files\":\"true\",\"hidden\":\"true\"}"],
      [
        "Choose a Dockerfile for this profile",
        "[<arrow-up> Up one level] /srv /images‹/srv/images›",
        "[<minus> Zoom out] [100%] [<plus> Zoom in]",
        "[<maximize2> Expand]",
        "[<file> Dockerfile.dev]‹Dockerfile.dev›",
        "[Cancel] [off Use this Dockerfile]",
      ],
    ],
    [null, []],
    [
      null,
      ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":{\"kind\":\"dockerfile\",\"path\":\"/srv/images/Dockerfile.dev\"}}"],
      ["/srv/images/Dockerfile.dev"],
    ],
    [
      [],
      [
        "{Image source: default | dockerfile | (registry)} {Image reference: (ghcr.io/owner/image:tag)} [off Set]",
        "<triangle-alert> No local build to fall back on a failed pull fails the Run‹An explicit ref has no Dockerfile, hence no content hash and nothing to rebuild: a failed pull fails the Run, naming the ref. Nothing checks that the image contains the harness.›",
      ],
    ],
    [],
    ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":{\"kind\":\"registry\",\"ref\":\"ghcr.io/acme/box:1\"}}"],
    ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":{\"kind\":\"registry\",\"ref\":\"ghcr.io/acme/box:2\"}}"],
    [
      ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":null}"],
      ["{Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›"],
    ],
  ]);
});

it("a variable is set from either field, by Enter or by the button, and never without a name", async () => {
  daemon.state.staging = { mine: stagingProfile("mine", { env: { LANG: "C" } }) };
  await open();
  daemon.sent();
  const steps: unknown[] = [];
  const set = async (name: string, value: string, how: (() => Promise<unknown>) | null) => {
    await type("staging-env-new-key", name);
    await type("staging-env-new-value", value);
    await how?.();
    steps.push([daemon.sent(PUT), values("staging-env-new-key", "staging-env-new-value")]);
  };
  const key = (name: string, id: string) => () => press(name, {}, at(id));
  await set("  ", "x", key("Enter", "staging-env-new-key"));
  await set("TZ", "UTC", key("a", "staging-env-new-value"));
  await set("TZ", "UTC", key("b", "staging-env-new-key"));
  await set(" TZ ", "UTC", key("Enter", "staging-env-new-value"));
  await set("EDITOR", "vi", key("Enter", "staging-env-new-key"));
  await set("EMPTY", "", () => click("staging-env-add"));
  await set("HOME", "/root", key("Enter", "staging-env-new-value"));
  expect(steps).toEqual([
    [[], ["  ", "x"]],
    [[], ["TZ", "UTC"]],
    [[], ["TZ", "UTC"]],
    [["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{\"LANG\":\"C\",\"TZ\":\"UTC\"},\"image\":null}"], ["", ""]],
    [["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{\"LANG\":\"C\",\"TZ\":\"UTC\",\"EDITOR\":\"vi\"},\"image\":null}"], ["", ""]],
    [["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{\"LANG\":\"C\",\"TZ\":\"UTC\",\"EDITOR\":\"vi\",\"EMPTY\":\"\"},\"image\":null}"], ["", ""]],
    [[], ["HOME", "/root"]],
  ]);
  expect([error(), panel().filter((line) => / = /.test(line))]).toEqual([
    [
      "`HOME` is set by the daemon for every sandboxed Run and cannot be overridden — the container's home, its daemon URL and its Run id all depend on it.‹`HOME` is set by the daemon for every sandboxed Run and cannot be overridden — the container's home, its daemon URL and its Run id all depend on it.›",
    ],
    ["LANG = C‹C› [<x> Remove LANG]", "TZ = UTC‹UTC› [<x> Remove TZ]", "EDITOR = vi‹vi› [<x> Remove EDITOR]", "EMPTY = (empty) [<x> Remove EMPTY]"],
  ]);
});

it("what the machine does not have is said, and a gesture waits for the one before", async () => {
  const [skills, plugins] = stagingProfile("mine").entries;
  daemon.state.staging = {
    mine: { ...stagingProfile("mine"), entries: [{ ...skills, exists: false, note: "Written again at each start" }, plugins, { ...plugins, path: "old", from_default: false, exists: null }] },
    kept: { ...stagingProfile("kept"), materialised: false },
  };
  await open();
  daemon.sent();
  expect(panel()).toEqual([
    "[on [mine edited] [<trash2> Delete mine]]",
    "[[kept]]",
    "Floor‹Always applied, not editable›",
    "Valid credentials .claude/.credentials.json",
    "From the default",
    "{on } .claude/skills‹.claude/skills›",
    "dir not on this host‹Written again at each start›",
    "{on } .claude/plugins‹.claude/plugins›",
    "dir",
    "Extras [<file-plus>File] [<folder-plus>Folder]‹Copied into the Run's staging, never bind-mounted›",
    "~/old dir [<x> Remove old]",
    "Environment‹Posed at container creation, for every session of the Run; HOME, PDO_DAEMON_URL, PDO_RUN_ID are set by the daemon and refused› None",
    "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
    "<shield-alert> Not a secret store clear in the database · docker inspect‹Stored in clear in the database, copied into the Run's frozen event log, readable with docker inspect; kept out of the daemon log (names only)›",
    "Image",
    "{Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›",
  ]);
  expect(at("staging-entry-.claude/skills").title).toBe("Written again at each start");
  const wait = held(null);
  daemon.on("PUT /settings/sandbox-profiles/next", () => wait.answer());
  await click("staging-profile-new");
  await type("staging-profile-new-name", " next ");
  await press("x", {}, at("staging-profile-new-name"));
  expect(daemon.sent(PUT)).toEqual([]);
  await press("Enter", {}, at("staging-profile-new-name"));
  const busy = panel().filter((line) => line.includes("off "));
  await press("Enter", {}, at("staging-profile-new-name"));
  await click("staging-env-add");
  expect([busy, daemon.sent(PUT)]).toEqual([
    [
      "{New staging profile name: next }‹Lowercase letters, digits and -; starts as a copy of the built-in default› [off Create]",
      "{off on } .claude/skills‹.claude/skills›",
      "{off on } .claude/plugins‹.claude/plugins›",
      "~/old dir [off <x> Remove old]",
      "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
      "{off Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›",
    ],
    ["PUT /settings/sandbox-profiles/next {\"disabled\":[],\"extras\":[],\"env\":{},\"image\":null}"],
  ]);
  wait.release();
  await settle();
  expect([shown("staging-profile-new-name"), panel().filter((line) => line.includes("off "))]).toEqual([false, ["{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]"]]);
  // Escape leaves the name, not Settings.
  await click("staging-profile-new");
  expect(await press("Escape", {}, at("staging-profile-new-name"))).toBe(false);
  expect([shown("staging-profile-new-name"), shown("settings-surface")]).toEqual([false, true]);
});

it("a deletion names what will fail, and is asked once", async () => {
  daemon.state.staging = { full: stagingProfile("full"), lean: stagingProfile("lean") };
  const referents: SandboxProfileReferents = { name: "lean", instance_default: false, triggers: [], runs: [{ run_id: "r1", pipeline_name: null, name: null }] };
  daemon.on("GET /settings/sandbox-profiles/lean/referents", () => referents);
  await open();
  await click("staging-profile-delete-lean");
  const alone = look(dialog()!);
  await press("Escape");
  await settle(300);
  Object.assign(referents, { instance_default: true, triggers: [{ id: "t1", name: "nightly", enabled: true }, { id: "t2", name: "old", enabled: false }], runs: [] });
  await click("staging-profile-delete-lean");
  expect([alone, look(dialog()!)]).toEqual([
    [
      "Delete profile lean?‹Delete profile lean?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Nothing points at it",
      "1 running Run unaffected‹They froze their entry list at start›",
      "[Cancel] [Delete]",
    ],
    [
      "Delete profile lean?‹Delete profile lean?›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "Next Run of 3 referents fails",
      "instance default, trigger nightly, trigger old (disabled)‹instance default, trigger nightly, trigger old (disabled)›",
      "[Cancel] [Delete]",
    ],
  ]);
  const wait = held(null);
  daemon.on("DELETE /settings/sandbox-profiles/lean", () => wait.answer());
  daemon.sent();
  const button = (name: RegExp) => [...dialog()!.querySelectorAll("button")].find((b) => name.test(b.textContent!))!;
  await click(button(/^Delete/));
  const during = look(dialog()!)!.at(-1);
  await click(button(/^Delet/));
  wait.release();
  await settle(300);
  // The rest of Settings is read again: it names this profile elsewhere.
  expect([during, daemon.sent(/^(GET|DELETE) .settings/), dialog()]).toEqual(["[Cancel] [Deleting…]", ["DELETE /settings/sandbox-profiles/lean", "GET /settings/sandbox-profiles", "GET /settings"], null]);
});

it("an entry is a path of the home, and the Dockerfile is looked for where the last one is", () => {
  table(
    {
      "a file": ["/home/me/.gitconfig in /home/me", ".gitconfig"],
      "slashes at the end": ["/home/me/.config/gh/ in /home/me/", ".config/gh"],
      "the home itself": ["/home/me in /home/me", null],
      "the home itself, with its slash": ["/home/me/ in /home/me", null],
      "a home that starts the same": ["/home/me-too/.gitconfig in /home/me", null],
      "somewhere else": ["/etc/passwd in /home/me", null],
      "no home known": ["/home/me/.gitconfig in ", null],
    } as Record<string, [string, string | null]>,
    (asked) => relativiseToHome(asked.split(" in ")[0], asked.split(" in ")[1] || null),
  );
  table(
    {
      "its folder": ["/repo/docker/Dockerfile", "/repo/docker"],
      "spaces around": [" /repo/Dockerfile ", "/repo"],
      "at the root": ["/Dockerfile", "/"],
      "none yet": [null, undefined],
      "not a whole path": ["relative/Dockerfile", undefined],
    } as Record<string, [string | null, string | undefined]>,
    dockerfileStartDir,
  );
});

it("a change that is refused is said, and the next gesture waits for the answer", async () => {
  daemon.state.staging = { mine: stagingProfile("mine", { extras: ["tools"], env: { LANG: "C" } }) };
  await open();
  daemon.sent();
  await click("staging-extra-add-folder");
  expect(look(document.querySelector("[aria-modal=true]")!)![0]).toBe("Add a folder to stage");
  await press("Escape");
  await settle(300);
  const wait = held(refuse("the disk is full", 500));
  daemon.on("PUT /settings/sandbox-profiles/mine", () => wait.answer());
  await click("staging-extra-remove-tools");
  await click("staging-env-remove-LANG");
  const during = panel().filter((line) => line.includes("off "));
  wait.release();
  await settle();
  expect([during, daemon.sent(PUT), error(), toasts()]).toEqual([
    [
      "{off on } .claude/skills‹.claude/skills›",
      "{off on } .claude/plugins‹.claude/plugins›",
      "~/tools dir [off <x> Remove tools]",
      "LANG = C‹C› [off <x> Remove LANG]",
      "{Environment variable name: (PUPPETEER_EXECUTABLE_PATH)} {Environment variable value: (/usr/bin/chromium)} [off Set]",
      "{off Image source: (default) | dockerfile | registry} ~/.pdo/sandbox/Dockerfile‹Its tag is the SHA-256 of the bytes of the Dockerfile seeded there: edit that file to change the image›",
    ],
    ["PUT /settings/sandbox-profiles/mine {\"disabled\":[],\"extras\":[],\"env\":{\"LANG\":\"C\"},\"image\":null}"],
    ["the disk is full‹the disk is full›"],
    ["error: Saving staging profile failed: the disk is full"],
  ]);
  daemon.on("DELETE /settings/sandbox-profiles/mine", refuse("a Run uses it"));
  await click("staging-profile-delete-mine");
  await click([...dialog()!.querySelectorAll("button")].find((b) => b.textContent === "Delete")!);
  await settle(300);
  expect([error(), toasts().at(-1), shown("staging-profile-row-mine")]).toEqual([["a Run uses it‹a Run uses it›"], "error: Deleting staging profile failed: a Run uses it", true]);
});
