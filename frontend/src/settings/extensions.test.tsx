import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { listing, powers, source, version } from "../marketplace/testing";
import { resetPages, usePages } from "../shared/extensions/deepLink";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import type { ExtensionView } from "../shared/generated/ExtensionView";
import type { SourceView } from "../shared/generated/SourceView";
import type { SettingsDaemon } from "../test/settingsDaemon";
import { go, openSettings, section, startSettings, stopSettings, toasts } from "../test/settingsScreen";
import { at, click, look, press, settle, shown, type, why } from "../test/steps";
import { forbid, held, refuse } from "../test/workspaceDaemon";
import { announceInstalledExtensionsChanged } from "./store/useInstalledExtensions";

/**
 * Settings › Extensions: what runs on this instance and what each one may do, the gestures
 * on an installed one, and the Sources they come from.
 */

const extension = (id: string, over: Partial<ExtensionView> = {}): ExtensionView => ({ id, name: id[0].toUpperCase() + id.slice(1), version: "0.1.0", kind: "installed", state: "running", source: "From a file", ...over });
const POWERS = powers([{ group: "does", label: "Is told of everything that happens", origin: "on_event" }]);
const MIRROR = "https://mirror.example.org/pdo/index.json";

let daemon: SettingsDaemon;
beforeEach(() => {
  daemon = startSettings();
  daemon.state.extensions = [
    extension("core", { version: "2.0.0", kind: "compiled", source: "PDO", powers: powers([{ group: "rights", label: "Decides who may do what in every Project", origin: "authorize" }]) }),
    extension("notes", { powers: POWERS, data_dir: "/home/me/.pdo/extensions/notes" }),
    extension("demo", { source: "acme/tools", answers_rights: true }),
  ];
});
afterEach(stopSettings);

const open = async (over: object = {}) => {
  const app = await openSettings(over);
  await go("extensions");
  await settle(100);
  return app;
};
const line = (id: string) => look(`installed-extension-${id}`);
const button = (name: string, within: ParentNode = document) => [...within.querySelectorAll("button")].find((b) => b.textContent === name || b.getAttribute("aria-label") === name)!;
/** Opens the menu of a row, and gives its entries. */
const menu = async (name: string) => {
  await click(button(`${name} actions`));
  return screen.getAllByRole("menuitem").map((entry) => look(entry)![0]);
};
const choose = async (name: string, entry: string) => {
  if (!screen.queryByRole("menu")) await menu(name);
  await click(screen.getByRole("menuitem", { name: entry }));
};
/** The window on top of Settings. */
const dialog = () => [...document.querySelectorAll<HTMLElement>("dialog, [role=dialog]")].at(-1)!;
const inWindow = async (name: string) => click(button(name, dialog()));

describe("the installed extensions", () => {
  it("are listed with their kind, version, source and state", async () => {
    const wait = held(null);
    daemon.on("GET /installed-extensions", () => wait.answer().then(() => daemon.state.extensions));
    daemon.state.extensions.push(
      // Compiled, with nothing to say of what it may do: no menu.
      extension("bare", { kind: "compiled", source: "PDO" }),
      extension("booting", { state: "starting" }),
      extension("flaky", { state: "restarting", detail: "exit status: 7", restart: { attempt: 2, max: 5, next_try_in_ms: 2000 } }),
      extension("eager", { state: "restarting", restart: { attempt: 1, max: 5, next_try_in_ms: 200 } }),
      extension("lost", { state: "restarting" }),
      extension("broken", { state: "failed", detail: "It exited with 1." }),
      extension("dead", { state: "failed", restart: { attempt: 5, max: 5 }, source: "No Source" }),
    );
    // Straight there, as a link does: nothing waits for another category to have been open.
    await openSettings({ initialPosition: { category: "extensions" } });
    const waiting = look("installed-extensions");
    wait.release();
    await settle();
    expect([waiting, look("installed-extensions")]).toEqual([
      ["Extension Kind Version Source State", "Reading the extensions…"],
      [
        "Extension Kind Version Source State",
        "CCore <lock> Compiled 2.0.0 PDO‹PDO› <circle-check: Running>Running [<ellipsis> Core actions]",
        "NNotes <download> Installed 0.1.0 From a file‹From a file› <circle-check: Running>Running [<ellipsis> Notes actions]",
        "DDemo <download> Installed 0.1.0 acme/tools‹acme/tools› <circle-check: Running>Running [<ellipsis> Demo actions]",
        "BBare <lock> Compiled 0.1.0 PDO‹PDO› <circle-check: Running>Running",
        "BBooting <download> Installed 0.1.0 From a file‹From a file› <loader-circle: Starting…>Starting… [<ellipsis> Booting actions]",
        "FFlaky <download> Installed 0.1.0 From a file‹From a file› <circle-question-mark: Restarting (2 of 5)>Restarting (2 of 5) [<ellipsis> Flaky actions]",
        "EEager <download> Installed 0.1.0 From a file‹From a file› <circle-question-mark: Restarting (1 of 5)>Restarting (1 of 5) [<ellipsis> Eager actions]",
        "LLost <download> Installed 0.1.0 From a file‹From a file› <loader-circle: Starting…>Starting… [<ellipsis> Lost actions]",
        "BBroken <download> Installed 0.1.0 From a file‹From a file› <circle-x: Failed>FailedIt exited with 1. [<ellipsis> Broken actions]",
        "DDead <download> Installed 0.1.0 No Source‹No Source› <circle-x: Stopped after 5 crashes>Stopped after 5 crashesIt stopped. [<ellipsis> Dead actions]",
      ],
    ]);
    const bubbles: unknown[] = [];
    for (const target of [at("extension-contract"), ...["flaky", "eager", "broken", "dead"].map((id) => at(`installed-extension-${id}`).querySelector(".set-iext__state")!.firstElementChild!)]) {
      fireEvent.mouseMove(target);
      fireEvent.focus(target);
      await settle(1000);
      bubbles.push(look("tooltip-content"));
      fireEvent.blur(target);
      fireEvent.mouseLeave(target);
      await settle(1000);
    }
    expect([look("extension-contract"), ...bubbles]).toEqual([
      ["Extension API 3.0"],
      ["An extension runs here when it is built for extension API 3 and a minor of 3.0 or below; the previous major still runs during the transition."],
      ["exit status: 7 Next try in 2 s."],
      ["The process stopped. Next try in under a second."],
      ["It exited with 1."],
      ["It stopped."],
    ]);
  });

  it("say what they may do, restart, and open where they come from", async () => {
    const app = await open();
    // A compiled one only says what it may do.
    const entries = [await menu("Core")];
    await choose("Core", "Capabilities…");
    const compiled = look("extension-capabilities-modal")!.slice(1);
    await inWindow("Close");
    expect(compiled).toEqual([
      "Capabilities of Core‹Capabilities of Core›",
      "[100%] [<maximize2> Expand] [<x> Close]",
      "<shield-half>Rights and identity",
      "<circle-check> Decides who may do what in every Project authorize",
      "<shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
      "[Close]",
    ]);
    entries.push(await menu("Notes"));
    await choose("Notes", "Capabilities…");
    const read = look("extension-capabilities-modal");
    // By its button this time, not by the ✕, which has the same name.
    await click(screen.getByText("Close", { selector: "button" }));
    expect([read, shown("extension-capabilities-modal")]).toEqual([
      [
        "N",
        "Capabilities of Notes‹Capabilities of Notes›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "<circle-check> Is told of everything that happens on_event",
        "<shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
        "[Close]",
      ],
      false,
    ]);
    await choose("Notes", "Restart");
    daemon.on("POST /installed-extensions/notes/restart", refuse("it does not answer", 502));
    await choose("Notes", "Restart");
    expect([daemon.sent(), toasts()]).toEqual([
      ["POST /installed-extensions/notes/restart", "POST /installed-extensions/notes/restart"],
      ["success: Notes restarted.", "error: Restarting extension failed: it does not answer"],
    ]);
    // One from an index hosted anywhere is in the Marketplace too.
    daemon.state.extensions.push(extension("mirrored", { source: MIRROR }));
    act(announceInstalledExtensionsChanged);
    await settle();
    entries.push(await menu("Mirrored"));
    await press("Escape");
    entries.push(await menu("Demo"));
    await choose("Demo", "Open in the Marketplace");
    expect([entries, app.asked()]).toEqual([
      [
        ["[<shield-half> Capabilities…]"],
        ["[<shield-half> Capabilities…]", "[<refresh-cw> Restart]", "[<trash2> Remove…]"],
        ["[<store> Open in the Marketplace]", "[<refresh-cw> Restart]", "[<trash2> Remove…]"],
        ["[<store> Open in the Marketplace]", "[<refresh-cw> Restart]", "[<trash2> Remove…]"],
      ],
      ["open the Marketplace {\"source\":\"acme/tools\",\"id\":\"demo\"}"],
    ]);
  });

  it("are removed after a word on what disappears and what is kept", async () => {
    await open();
    const said: unknown[] = [];
    for (const name of ["Notes", "Demo"]) {
      await choose(name, "Remove…");
      said.push(look("remove-extension-confirm"));
      await inWindow("Cancel");
    }
    expect([said, daemon.sent()]).toEqual([
      [
        [
          "Remove Notes?‹Remove Notes?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Its screen, routes and CLI verbs disappear at once.",
          "Data kept in /home/me/.pdo/extensions/notes‹Data kept in /home/me/.pdo/extensions/notes›",
          "[Cancel] [Remove]",
        ],
        [
          "Remove Demo?‹Remove Demo?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Its screen, routes and CLI verbs disappear at once.",
          "Its data is kept.",
          "It decides rights and identity: without it, those requests are decided by the other extensions only.",
          "[Cancel] [Remove]",
        ],
      ],
      [],
    ]);
    daemon.on("DELETE /installed-extensions/demo", refuse("a Run uses it"));
    await choose("Demo", "Remove…");
    await inWindow("Remove");
    const failed = look("remove-extension-confirm");
    await inWindow("Cancel");
    await choose("Notes", "Remove…");
    await inWindow("Remove");
    expect([failed, daemon.sent(), toasts(), line("notes"), shown("remove-extension-confirm")]).toEqual([
      [
        "Remove Demo?‹Remove Demo?›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "<circle-x> Remove failed a Run uses it‹a Run uses it›",
        "Its screen, routes and CLI verbs disappear at once.",
        "Its data is kept.",
        "It decides rights and identity: without it, those requests are decided by the other extensions only.",
        "[Cancel] [Retry]",
      ],
      ["DELETE /installed-extensions/demo {\"confirmed\":\"true\"}", "DELETE /installed-extensions/notes {\"confirmed\":\"true\"}"],
      ["success: Notes removed."],
      null,
      false,
    ]);
  });

  it("come from a path of the daemon's machine", async () => {
    await open();
    await click(button("Install from a file…"));
    const steps: unknown[] = [look("install-extension-modal")];
    const path = at("install-extension-modal").querySelector("input")!;
    await type(path, "   ");
    steps.push(look(button("Install", dialog())));
    await type(path, " /opt/clock ");
    const wait = held(null);
    daemon.on("POST /installed-extensions", () => wait.answer().then(() => refuse("no manifest in /opt/clock", 400)));
    await inWindow("Install");
    await press("Escape");
    steps.push(look("install-extension-modal"));
    wait.release();
    await settle();
    steps.push(look("install-extension-modal"));
    daemon.on("POST /installed-extensions", () => {
      daemon.state.extensions.push(extension("clock"));
      return extension("clock");
    });
    await inWindow("Install");
    expect(steps).toEqual([
      [
        "Install from a file‹Install from a file›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Folder or executable‹A path on the machine the daemon runs on.›",
        "{/path/to/extension: (/path/to/extension)}",
        "[Cancel] [off Install]",
      ],
      ["[off Install]"],
      [
        "Install from a file‹Install from a file›",
        "[100%] [<maximize2> Expand] [off <x> Close]",
        "Folder or executable‹A path on the machine the daemon runs on.›",
        "{/path/to/extension: /opt/clock }",
        "[Cancel] [off <loader-circle>Installing…]",
      ],
      [
        "Install from a file‹Install from a file›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Folder or executable‹A path on the machine the daemon runs on.›",
        "{/path/to/extension: /opt/clock }",
        "<circle-x> Not installed no manifest in /opt/clock‹no manifest in /opt/clock›",
        "[Cancel] [Install]",
      ],
    ]);
    // It has no screen to open.
    expect(look(at("toast-success"))).toEqual(["<circle-check> Clock 0.1.0 is installed.‹Clock 0.1.0 is installed.› [<x> Dismiss]‹Dismiss›"]);
    expect([daemon.sent(), shown("install-extension-modal"), line("clock"), toasts()]).toEqual([
      ["POST /installed-extensions {\"path\":\"/opt/clock\"}", "POST /installed-extensions {\"path\":\"/opt/clock\"}"],
      false,
      ["CClock <download> Installed 0.1.0 From a file‹From a file› <circle-check: Running>Running [<ellipsis> Clock actions]"],
      ["error: Installing extension failed: no manifest in /opt/clock", "success: Clock 0.1.0 is installed."],
    ]);
  });

  it("open their page of Settings, from the row, and once updated", async () => {
    setBundleLoader(async () => ({ Page: () => <p>page of the extension</p> }));
    daemon.on("GET /ext", [
      { id: "board", name: "Board", version: "1.0.0", ui: { bundle_url: "/ext/board/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "topbar/start", id: "screen", label: "Board", type: "page", component: "Page" }] } },
      { id: "demo", name: "Demo", version: "0.1.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "settings/page", id: "main", label: "Demo page", type: "page", component: "Page" }, { location: "topbar/start", id: "screen", label: "Demo screen", type: "page", component: "Page" }] } },
    ]);
    // Another Source has an extension of the same name, and this Source has another one: their versions are not for it.
    const others = [
      listing({ id: "demo", source: "other/tools", installed: { version: "0.1.0", update_available: "9.0.0" } as never }),
      listing({ id: "abacus", installed: { version: "0.1.0", update_available: "8.0.0" } as never }),
    ];
    daemon.on("GET /marketplace", { extensions: [...others, listing({ id: "demo", installed: { version: "0.1.0", update_available: "0.2.0", powers: version({ version: "0.1.0" }).powers } as never })] });
    const app = await open();
    expect(line("demo")).toEqual([
      "DDemo <download> Installed 0.1.0<circle-arrow-up> 0.2.0‹Version 0.2.0 is available› acme/tools‹acme/tools› <circle-check: Running>Running [<circle-arrow-up>Update] [<icon> Demo settings] [<ellipsis> Demo actions]",
    ]);
    // The row of an extension without such a page does not lead to another's.
    expect(line("notes")!.join()).not.toContain("settings]");
    const swap = held(null);
    daemon.on("POST /marketplace/update", () =>
      swap.answer().then(() => {
        daemon.on("GET /marketplace", { extensions: [...others, listing({ id: "demo", installed: { version: "0.2.0" } as never })] });
        return (daemon.state.extensions[2] = extension("demo", { version: "0.2.0", source: "acme/tools" }));
      }),
    );
    await click("installed-update-demo");
    const during = line("demo");
    swap.release();
    await settle();
    // The daemon's event bus says that the extensions changed.
    act(announceInstalledExtensionsChanged);
    await settle();
    expect([during, line("demo"), daemon.sent(), toasts(), look(at("toast-success"))]).toEqual([
      [
        "DDemo <download> Installed 0.1.0<circle-arrow-up> 0.2.0‹Version 0.2.0 is available› acme/tools‹acme/tools› <circle-check: Running>Running <loader-circle: 0.2.0 · Downloading…>0.2.0 · Downloading… [<icon> Demo settings] [<ellipsis> Demo actions]",
      ],
      ["DDemo <download> Installed 0.2.0 acme/tools‹acme/tools› <circle-check: Running>Running [<icon> Demo settings] [<ellipsis> Demo actions]"],
      ["POST /marketplace/update {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"0.2.0\",\"confirmed\":true}"],
      ["success: Demo now runs 0.2.0."],
      ["<circle-check> Demo now runs 0.2.0.‹Demo now runs 0.2.0.› [Open] [<x> Dismiss]‹Dismiss›"],
    ]);
    await click(button("Open", at("toast-success")));
    expect([app.asked(), usePages.getState().open]).toEqual([["closed"], { key: "demo:screen", extension: "demo", location: "topbar/start", path: "" }]);
    act(resetPages);
    await click(button("Demo settings"));
    expect([look("settings-surface")!.slice(0, 5), app.asked()]).toEqual([
      [
        "<icon>Settings",
        "Demo page‹Demo page›",
        "[<x> Close settings]",
        "[<sliders-horizontal> General]‹General› [<palette> Appearance]‹Appearance› [<bell> Notifications]‹Notifications› [<bot> Agents]‹Agents› [<container> Sandbox & worktrees]‹Sandbox & worktrees› [<briefcase> Projects]‹Projects› [<radio-tower> Telemetry]‹Telemetry› [<server> System]‹System› [<activity> Diagnostics]‹Diagnostics›",
        "[<puzzle> Extensions]‹Extensions› [on D Demo page]‹Demo page›",
      ],
      [],
    ]);
  });

  it("ask before an update that does more, or decides rights, and keep a refused one", async () => {
    const waiting = (over: object) => {
      daemon.on("GET /marketplace", { extensions: [listing({ id: "demo", installed: { version: "0.1.0", update_available: "0.2.0", powers: version({ version: "0.1.0" }).powers, ...over } as never })] });
      act(announceInstalledExtensionsChanged);
      return settle(10);
    };
    await open();
    const asked: unknown[] = [];
    for (const over of [{ answers_rights: true }, { powers: powers([]) }]) {
      await waiting(over);
      await click("installed-update-demo");
      asked.push(look("marketplace-version-confirm"));
      await inWindow("Cancel");
    }
    expect([asked, daemon.sent()]).toEqual([
      [
        [
          "Update Demo?‹Update Demo?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Requests are refused during the swap.",
          "0.1.0 → 0.2.0‹0.1.0 → 0.2.0›",
          "It decides rights and identity: who is who, who may do what.",
          "[Cancel] [Update]",
        ],
        [
          "Update Demo?‹Update Demo?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "0.2.0 does more than 0.1.0:",
          "0.1.0 → 0.2.0‹0.1.0 → 0.2.0›",
          "Is told of everything that happens: Runs, Nodes, edits (on_event)",
          "Adds a screen to the top bar (screen)",
          "[Cancel] [Update]",
        ],
      ],
      [],
    ]);
    daemon.on("POST /marketplace/update", refuse("the archive is damaged", 502));
    await click("installed-update-demo");
    await inWindow("Update");
    expect([daemon.sent(), line("demo"), toasts()]).toEqual([
      ["POST /marketplace/update {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"0.2.0\",\"confirmed\":true}"],
      [
        "DDemo <download> Installed 0.1.0<circle-arrow-up> 0.2.0‹Version 0.2.0 is available› acme/tools‹acme/tools› <circle-check: Running>Running [<circle-arrow-up>Update] [<ellipsis> Demo actions]",
      ],
      ["error: Updating extension failed: the archive is damaged"],
    ]);
  });

  it("are only read by a person who may not change them, and say why they cannot be read", async () => {
    const why403 = "Ask an administrator.";
    Object.assign(daemon.state.denied, { "installed_extension create": why403, "installed_extension update": why403, "installed_extension restart": why403, "installed_extension delete": why403 });
    daemon.on("GET /marketplace", { extensions: [listing({ id: "demo", installed: { version: "0.1.0", update_available: "0.2.0", powers: POWERS } as never })] });
    const app = await open();
    const reasons = [await why(button("Install from a file…")), await why("installed-update-demo")];
    await menu("Demo");
    const offered = look(screen.getByRole("menu").parentElement!);
    await choose("Demo", "Remove…");
    expect([reasons, offered, daemon.sent(), shown("remove-extension-confirm")]).toEqual([
      ["Install from a file…Ask an administrator.", "Ask an administrator."],
      ["[<store> Open in the Marketplace]", "[off <refresh-cw> Restart]", "[off <trash2> Remove…]", "<lock> Ask an administrator."],
      [],
      false,
    ]);
    app.unmount();
    daemon.on("GET /installed-extensions", forbid("You may not read the extensions."));
    daemon.on("GET /installed-extensions/contract", refuse("no", 500));
    await open();
    expect([look("installed-extensions"), shown("extension-contract")]).toEqual([["Extension Kind Version Source State", "You may not read the extensions."], false]);
  });
});

describe("the Sources", () => {
  let sources: SourceView[];
  beforeEach(() => {
    sources = [
      source({ repo: "acme/tools", extension_count: 3, last_read_at: "2026-01-02T09:00:00Z" }),
      source({ repo: "acme/private", access: "private", extension_count: 0, error: "GitHub refused the token (401)" }),
      source({ repo: MIRROR, extension_count: 2, last_read_at: null as never, error: "404" }),
      source({ repo: "acme/defaults", default: true, last_read_at: null as never }),
    ];
    daemon.on("GET /extension-sources", () => sources);
  });
  const read = (repo: string) => look(`extension-source-${repo}`);

  it("are listed with their access, their count and when they were read; one that cannot be says why", async () => {
    await open();
    expect(look(document.querySelector(".set-src.set-src--head")!)).toEqual(["Source Access Extensions Read"]);
    expect(look("extension-sources")).toEqual([
      "Source Access Extensions Read",
      "<folder-git2> acme/tools‹acme/tools› Public 3 1 h ago [<ellipsis> acme/tools actions]",
      "<folder-git2> acme/private‹acme/private› <key-round> Private 0 Unreadable [<ellipsis> acme/private actions]",
      "<circle-x> Could not be read [<key-round>Replace the token] GitHub refused the token (401)",
      "<globe> mirror.example.org/pdo/index.json‹https://mirror.example.org/pdo/index.json› Public 2 Unreadable [<ellipsis> https://mirror.example.org/pdo/index.json actions]",
      "<circle-x> Could not be read [<refresh-cw>Read again] 404",
      "<folder-git2> acme/defaults Default‹Listed by PDO from the first start. Removing it is for good.›‹acme/defaults› Public 1 Not read yet [<ellipsis> acme/defaults actions]",
    ]);
    daemon.on("POST /extension-sources/acme/tools/refresh", () => (sources[0] = { ...sources[0], extension_count: 4 }));
    daemon.on(`POST /extension-sources/${MIRROR}/refresh`, () => sources[2]);
    const entries = await menu("acme/tools");
    await choose("acme/tools", "Read again");
    const row = read("acme/tools");
    await inRow(MIRROR, "Read again");
    expect([entries, row, daemon.sent(), toasts()]).toEqual([
      ["[<refresh-cw> Read again]", "[<key-round> Replace the token…]", "[<trash2> Remove…]"],
      ["<folder-git2> acme/tools‹acme/tools› Public 4 1 h ago [<ellipsis> acme/tools actions]"],
      ["POST /extension-sources/acme/tools/refresh", "POST /extension-sources/https://mirror.example.org/pdo/index.json/refresh"],
      ["success: acme/tools read.", "error: mirror.example.org/pdo/index.json could not be read."],
    ]);
  });
  const inRow = (repo: string, name: string) => click(button(name, at(`extension-source-${repo}`)));

  it("are added by a repository or an address, with a token when they are private", async () => {
    sources = [];
    await open();
    expect(look("extension-sources")).toEqual(["Source Access Extensions Read", "No Source yet. [Add a Source…]"]);
    await inPanel("Add a Source…");
    const steps: unknown[] = [look("add-source-modal")];
    const field = () => at("add-source-modal").querySelectorAll("input");
    for (const [repo, leave] of [["acme", true], ["http://acme.dev/index.json", true], ["https://github.com/acme/tools", false], [MIRROR, false]] as [string, boolean][]) {
      await type(field()[0], repo);
      if (!steps[1]) expect(look("add-source-modal")![3], "nothing said while it is typed").toBe("{owner/name or https://…/index.json: acme}");
      if (leave) fireEvent.blur(field()[0]);
      await settle();
      steps.push(look("add-source-modal")!.slice(2));
    }
    await inWindow("Private, with a token");
    steps.push(look("add-source-modal")!.slice(2));
    await type(field()[0], " acme/secret ");
    await type(field()[1], " t0k ");
    expect(field()[1].type).toBe("password");
    steps.push(look("add-source-modal")!.slice(2));
    daemon.on("POST /extension-sources", refuse("GitHub refused the token", 400));
    await inWindow("Add");
    steps.push(look("add-source-modal")!.slice(-3));
    expect(steps).toEqual([
      [
        "Add a Source‹Add a Source›",
        "[100%] [<maximize2> Expand] [<x> Close]",
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{owner/name or https://…/index.json: (owner/name or https://…/index.json)}",
        "Access‹Access›",
        "[on Public]‹Public› [Private, with a token]‹Private, with a token›",
        "[Cancel] [off Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{bad owner/name or https://…/index.json: acme} <circle-x>Give owner/name for a GitHub repository, or the https address of an index.",
        "Access‹Access›",
        "[on Public]‹Public› [Private, with a token]‹Private, with a token›",
        "[Cancel] [off Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{bad owner/name or https://…/index.json: http://acme.dev/index.json} <circle-x>Only https addresses: the index is read over https.",
        "Access‹Access›",
        "[on Public]‹Public› [Private, with a token]‹Private, with a token›",
        "[Cancel] [off Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{owner/name or https://…/index.json: https://github.com/acme/tools}",
        "<folder-git2> GitHub repository acme/tools: PDO reads its index on the default branch.",
        "Access‹Access›",
        "[on Public]‹Public› [Private, with a token]‹Private, with a token›",
        "[Cancel] [Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{owner/name or https://…/index.json: https://mirror.example.org/pdo/index.json}",
        "<globe> Index address: PDO reads it as is, and downloads from the addresses it gives.",
        "Access‹Access›",
        "[on Public]‹Public› [Private, with a token]‹Private, with a token›",
        "[Cancel] [Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{owner/name or https://…/index.json: https://mirror.example.org/pdo/index.json}",
        "<globe> Index address: PDO reads it as is, and downloads from the addresses it gives.",
        "Access‹Access›",
        "[Public]‹Public› [on Private, with a token]‹Private, with a token›",
        "Token‹Sent only to the host of the index. Stored on the daemon's machine and never shown again.›",
        "{Paste the token: (Paste the token)}",
        "[Cancel] [off Add]",
      ],
      [
        "Source‹A GitHub repository that publishes an index, or the https address of an index hosted anywhere.›",
        "{owner/name or https://…/index.json: acme/secret }",
        "<folder-git2> GitHub repository acme/secret: PDO reads its index on the default branch.",
        "Access‹Access›",
        "[Public]‹Public› [on Private, with a token]‹Private, with a token›",
        "Token‹A read-only token. It is stored on the daemon's machine and never shown again.›",
        "{Paste the token: t0k }",
        "[Cancel] [Add]",
      ],
      ["{Paste the token: t0k }", "<circle-x> Not added GitHub refused the token‹GitHub refused the token›", "[Cancel] [Add]"],
    ]);
    const adding = held(null);
    daemon.on("POST /extension-sources", () => adding.answer().then(() => (sources = [source({ repo: "acme/secret", access: "private" })])[0]));
    await inWindow("Add");
    expect(look("add-source-modal")!.slice(-2)).toEqual(["{Paste the token: t0k }", "[Cancel] [off <loader-circle>Adding…]"]);
    adding.release();
    await settle();
    expect([daemon.sent(), shown("add-source-modal"), look("extension-sources"), toasts()]).toEqual([
      ["POST /extension-sources {\"repo\":\"acme/secret\",\"token\":\"t0k\"}", "POST /extension-sources {\"repo\":\"acme/secret\",\"token\":\"t0k\"}"],
      false,
      ["Source Access Extensions Read", "<folder-git2> acme/secret‹acme/secret› <key-round> Private 1 just now [<ellipsis> acme/secret actions]"],
      ["error: Adding Source failed: GitHub refused the token", "success: acme/secret added."],
    ]);
    // A public one, sent by the keyboard, that the daemon could not read.
    daemon.on("POST /extension-sources", () => {
      sources = [...sources, source({ repo: "acme/tools", error: "404" })];
      return sources[1];
    });
    await click(button("Add a Source…"));
    await type(field()[0], "acme/tools");
    // A token typed, then given up with the private access.
    await inWindow("Private, with a token");
    await type(field()[1], "t0k");
    await inWindow("Public");
    await press("Enter", { ctrlKey: true }, field()[0]);
    expect([daemon.sent(), shown("add-source-modal"), toasts()]).toEqual([
      ["POST /extension-sources {\"repo\":\"acme/tools\"}"],
      false,
      ["error: Adding Source failed: GitHub refused the token", "success: acme/secret added.", "error: acme/tools added, but it could not be read."],
    ]);
  });
  const inPanel = (name: string) => click(button(name, at("extension-sources")));

  it("get another token, or go while their extensions keep running", async () => {
    await open();
    daemon.on("PUT /extension-sources/acme/private/token", refuse("refused again", 400));
    await inRow("acme/private", "Replace the token");
    const steps: unknown[] = [look("replace-token-modal")];
    await type(at("replace-token-modal").querySelector("input[type=password]")!, " new ");
    await inWindow("Replace");
    steps.push(look("replace-token-modal")!.slice(-3));
    daemon.on("PUT /extension-sources/acme/private/token", () => sources[1]);
    await inWindow("Replace");
    daemon.on("PUT /extension-sources/acme/private/token", () => (sources[1] = { ...sources[1], error: undefined }));
    await choose("acme/private", "Replace the token…");
    await type(at("replace-token-modal").querySelectorAll("input")[1], "good");
    await inWindow("Replace");
    steps.push(shown("replace-token-modal"), read("acme/private"));
    expect([steps, daemon.sent(), toasts()]).toEqual([
      [
        [
          "Replace the token‹Replace the token›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "Source‹Source›",
          "{: acme/private}",
          "Token‹It is stored on the daemon's machine and never shown again.›",
          "{Paste the new token: (Paste the new token)}",
          "[Cancel] [off Replace]",
        ],
        ["{Paste the new token: new }", "<circle-x> Not replaced refused again‹refused again›", "[Cancel] [Replace]"],
        false,
        ["<folder-git2> acme/private‹acme/private› <key-round> Private 0 just now [<ellipsis> acme/private actions]"],
      ],
      [
        "PUT /extension-sources/acme/private/token {\"token\":\"new\"}",
        "PUT /extension-sources/acme/private/token {\"token\":\"new\"}",
        "PUT /extension-sources/acme/private/token {\"token\":\"good\"}",
      ],
      ["error: Replacing token failed: refused again", "error: Token replaced, but the Source still cannot be read.", "success: Token replaced."],
    ]);

    const asked: unknown[] = [];
    daemon.state.extensions.push(extension("other", { source: "acme/private" }), extension("more", { source: "acme/private" }));
    act(announceInstalledExtensionsChanged);
    await settle();
    for (const repo of ["acme/tools", "acme/private", "acme/defaults"]) {
      await choose(repo, "Remove…");
      asked.push(look(dialog()));
      if (repo === "acme/defaults") continue;
      await inWindow("Cancel");
      expect(screen.queryByText("Remove this Source?")).toBeNull();
    }
    daemon.on("DELETE /extension-sources/acme/defaults", () => {
      sources = sources.slice(0, 3);
      return null;
    });
    await inWindow("Remove");
    expect([asked, daemon.sent(), shown("extension-source-acme/defaults"), toasts().at(-1)]).toEqual([
      [
        [
          "Remove this Source?‹Remove this Source?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "acme/tools‹acme/tools›",
          "1 installed extension will keep running, without updates.",
          "[Cancel] [Remove]",
        ],
        [
          "Remove this Source?‹Remove this Source?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "acme/private‹acme/private›",
          "2 installed extensions will keep running, without updates.",
          "[Cancel] [Remove]",
        ],
        [
          "Remove this default Source?‹Remove this default Source?›",
          "[100%] [<maximize2> Expand] [<x> Close]",
          "acme/defaults‹acme/defaults›",
          "PDO lists it by default. Removed, it does not come back after a restart or an update; add it again by hand to get it back.",
          "No installed extension came from it.",
          "[Cancel] [Remove]",
        ],
      ],
      ["DELETE /extension-sources/acme/defaults"],
      false,
      "success: acme/defaults removed.",
    ]);
  });

  it("are only read by a person who may not change them, and say why they cannot be read", async () => {
    const sentence = "Ask an administrator.";
    Object.assign(daemon.state.denied, { "extension_source create": sentence, "extension_source update": sentence, "extension_source delete": sentence, "extension_source refresh": sentence });
    const app = await open();
    const reasons: unknown[] = [await why(button("Add a Source…")), await why(button("Replace the token", at("extension-source-acme/private"))), await why(button("Read again", at(`extension-source-${MIRROR}`)))];
    await menu("acme/tools");
    expect([reasons, look(screen.getByRole("menu").parentElement!), daemon.sent()]).toEqual([
      ["Add a Source…Ask an administrator.", "Ask an administrator.", "Ask an administrator."],
      ["[off <refresh-cw> Read again]", "[off <key-round> Replace the token…]", "[off <trash2> Remove…]", "<lock> Ask an administrator."],
      [],
    ]);
    app.unmount();
    sources = [];
    const empty = await open();
    expect(await why(button("Add a Source…", at("extension-sources")))).toEqual("Ask an administrator.");
    empty.unmount();
    daemon.on("GET /extension-sources", refuse("the Sources are being read", 503));
    await open();
    expect(section("sources")).toEqual([
      "Sources",
      "<zap: Saved at once>‹Saved at once› [off <plus> Add a Source…]",
      "Source Access Extensions Read",
      "the Sources are being read",
      "No Source yet. [off Add a Source…]",
    ]);
  });
});
