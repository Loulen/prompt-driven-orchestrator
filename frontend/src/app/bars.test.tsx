import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { refreshDiskHealth } from "../run/store/diskHealth";
import { resetActorsForTests } from "../shared/actors/store";
import type { DecorationProps } from "../shared/extensions/contract";
import { extensionUiModule } from "../shared/extensions/uiModule";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import { beginOperation } from "../shared/http/operations";
import { resetSignInForTests } from "../shared/http/signIn";
import { Banner, Button } from "../shared/ui/kit";
import { flow, node } from "../test/pipelineDoc";
import { closeShell, daemon, openShell, type World } from "../test/shell";
import { hint } from "../test/hands";
import { at, click, look, settle, why } from "../test/steps";
import { refuse } from "../test/workspaceDaemon";
import SignInGate from "./SignInGate";

/** The terminal of a node has its own scenarios. */
const Terminal = vi.hoisted(() => ({ default: ({ session }: { session: string }) => `the terminal of ${session}` }));
vi.mock("../session/components/TmuxTerminal", () => Terminal);

/** What frames the app: the bar above with its banners, the bar below with the state of the daemon, and the way in. */
afterEach(async () => {
  await closeShell();
  delete document.documentElement.dataset.brand;
  delete document.documentElement.dataset.mode;
});

const WORLD: World = { pipelines: { ship: flow([node("a")], [], { name: "ship" }) } };
const disk = (level: string, over: object = {}) => ({ level, thresholds: { warn_pct: 80, critical_pct: 90 }, measured_at: null, filesystems: [{ mount: "/home", total_bytes: 300 * 2 ** 30, available_bytes: 48 * 2 ** 30, used_pct: 84, level }], runs: [], ...over });
const extension = (id: string, contributions: object[]) => ({ id, name: `Extension ${id}`, version: "1.0.0", ui: { bundle_url: `/ext/${id}/ui.js`, react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions } });
const deco = (location: string, component: string) => ({ location, id: `${location}-${component}`, label: component, type: "decoration", component });
const page = (location: string, id: string) => ({ location, id, label: `${id} page`, type: "page", component: "Nothing" });
/** The top bar, then each line under it, and the room they leave to a full window. */
const above = () => [look("topbar"), ...[...document.querySelectorAll(".d-banner")].map((b) => look(b)!.join(" "))];
const below = () => look("statusbar");

it("holds the mark, the search, the entries of the extensions and those of the app, in that order", async () => {
  const seen: unknown[] = [];
  await openShell("", WORLD);
  seen.push(["alone", above()]);
  const mode = async () => (await click("dark-mode-toggle"), seen.push([document.documentElement.dataset.mode, look("dark-mode-toggle"), await why("dark-mode-toggle")]));
  await mode();
  await mode();
  await closeShell();
  document.documentElement.dataset.brand = "acogni-driver";
  const acted: string[] = [];
  setBundleLoader(async () => ({
    Notice: ({ context, entity, extension: from }: DecorationProps) => (
      <Banner tone="awaiting" title={`${from.id} notice`} text={`${context.location} ${entity === null ? "of nothing" : "of something"}`} actions={<Button size="sm" onClick={() => acted.push(from.id)}>Act</Button>} />
    ),
    Mark: ({ context }: DecorationProps) => <span>{`mark in ${context.location}`}</span>,
    Nothing: () => null,
    Boom: () => {
      throw new Error("boom");
    },
  }));
  vi.spyOn(console, "error").mockImplementation(() => {});
  await openShell("", {
    ...WORLD,
    before: (d) => {
      d.on("GET /disk/health", disk("critical", { filesystems: undefined, runs: undefined }));
      d.on("GET /marketplace", { extensions: [{ id: "one", source: "acme/tools", installed: { version: "1.0.0", update_available: "2.0.0" } }] });
      d.on("GET /ext", [
        extension("one", [page("topbar/start", "board"), page("topbar/end", "mail"), deco("app/banner", "Notice"), deco("topbar/account", "Mark"), deco("statusbar", "Mark")]),
        extension("two", [deco("app/banner", "Nothing"), deco("app/banner", "Boom"), deco("app/banner", "Notice")]),
        { ...extension("old", []), ui: { ...extension("old", []).ui, react_major: 1 } },
      ]);
    },
  });
  await settle(500);
  // The full windows start under the banners.
  const room = () => document.documentElement.style.getPropertyValue("--h-appbanner");
  seen.push(["with two extensions, an update and a full disk", above(), below(), room() !== ""]);
  expect(look("extension-banner")!.join()).toContain("The interface of the extension Extension old was not loaded");
  await click(screen.getAllByRole("button", { name: "Act" })[1]);
  seen.push(acted);
  daemon.on("GET /disk/health", disk("ok"));
  await act(async () => void (await refreshDiskHealth()));
  seen.push(["room made on the disk", above().slice(1)]);
  await closeShell();
  await openShell("", WORLD);
  seen.push(room());
  expect(seen).toEqual([
    [
      "alone",
      [
        [
          "[<icon> Home]",
          "[<search> Search Ctrl K]‹Search (Ctrl+K)›",
          "[<house> Home] [<plus> New run] [<store> Marketplace] [<icon> Stats] [on <sun> Dark mode] [<icon> Settings]",
        ],
      ],
    ],
    ["light", ["[<moon> Dark mode]"], null],
    ["dark", ["[on <sun> Dark mode]"], null],
    [
      "with two extensions, an update and a full disk",
      [
        [
          "[<icon> Home] [board page]‹board page›",
          "[<search> Search Ctrl K]‹Search (Ctrl+K)›",
          "[<house> Home]",
          "[M]",
          "[<plus> New run] [<store> 1] [<icon> Stats] [on <sun> Dark mode] [<icon> Settings] mark in topbar/account",
        ],
        "<hard-drive> Disk almost full Runs may fail to build. Contact an administrator of this Acogni Driver.‹Runs may fail to build. Contact an administrator of this Acogni Driver.›",
        "<circle-question-mark> one notice app/banner of nothing [Act]‹app/banner of nothing›",
        "<circle-x> The banner of the extension Extension two failed",
        "<circle-question-mark> two notice app/banner of nothing [Act]‹app/banner of nothing›",
      ],
      ["<bot> 0/20 <circle-check> mark in statusbar [v1.0.0]‹What's new in this build› [<circle-question-mark> Ask the support agent]"],
      true,
    ],
    ["two"],
    [
      "room made on the disk",
      [
        "<circle-question-mark> one notice app/banner of nothing [Act]‹app/banner of nothing›",
        "<circle-x> The banner of the extension Extension two failed",
        "<circle-question-mark> two notice app/banner of nothing [Act]‹app/banner of nothing›",
      ],
    ],
    "",
  ]);
});

it("greys New run where no project allows one", async () => {
  await openShell("", { ...WORLD, before: (d) => d.on("POST /authorize", ({ body }: { body: { operations: { operation: string }[] } }) => ({ decisions: body.operations.map(() => ({ decision: "deny", reason: "no", sentence: "Readers launch nothing." })) })) });
  await settle(500);
  expect([look("topbar-new-run"), await why("topbar-new-run")]).toEqual([["[off <plus> New run]"], "New runReaders launch nothing."]);
  expect([look("center-new-run"), await why("center-new-run")]).toEqual([["[off <play>New run]"], "Readers launch nothing."]);
});

it("says in the bar below what runs, the version and what is wrong", async () => {
  const seen: unknown[] = [];
  const update = { channel_name: "PDO", installed_version: "2.0.0", core_version: "2.0.0", latest_version: null, newer_available: false, check_enabled: true, install_method: "homebrew", can_apply: true, active_runs: 0 };
  const states: [string, object, object | null, object | null][] = [
    ["alone", { live: 3, cap: 20, version: "2.0.0" }, null, null],
    ["at its cap", { live: 20, cap: 20, version: "2.0.0" }, update, null],
    ["a newer version", { live: 0, cap: 20, version: "2.0.0" }, { ...update, latest_version: "2.1.0", newer_available: true }, null],
    ["a distribution", { live: 0, cap: 20, version: "2.0.0" }, { ...update, channel_name: "Acme", installed_version: "7.0.0" }, disk("warn")],
    ["a distribution behind", { live: 0, cap: 20, version: "2.0.0" }, { ...update, channel_name: "Acme", installed_version: "7.0.0", latest_version: "7.1.0", newer_available: true }, disk("critical")],
  ];
  for (const [what, sessions, version, health] of states) {
    await openShell("", { ...WORLD, before: (d) => {
      d.on("GET /sessions", { sessions: [], ...sessions });
      d.on("GET /update", version ?? refuse("no update here", 404));
      if (health) d.on("GET /disk/health", health);
    } });
    await settle(500);
    seen.push([what, ...below()!, ...(health ? await hint(at("disk-indicator")) : [])]);
    await closeShell();
  }
  expect(seen).toEqual([
    ["alone", "<bot> 3/20 <circle-check> [v2.0.0]‹What's new in this build› [<circle-question-mark> Ask the support agent]"],
    ["at its cap", "<bot> 20/20 <circle-check> [v2.0.0]‹What's new in this build› [<circle-question-mark> Ask the support agent]"],
    ["a newer version", "<bot> 0/20 <circle-check> [v2.0.0→ 2.1.0]‹v2.1.0 is available — see what's new› [<circle-question-mark> Ask the support agent]"],
    [
      "a distribution",
      "<bot> 0/20 <circle-check> [<hard-drive>84%] [Acme 7.0.0 (core PDO 2.0.0)]‹What's new in this build› [<circle-question-mark> Ask the support agent]",
      "Disk 84 % used48 GB free on /home",
    ],
    [
      "a distribution behind",
      "<bot> 0/20 <circle-check> [<hard-drive>84%] [Acme 7.0.0 (core PDO 2.0.0)→ 7.1.0]‹v7.1.0 is available — see what's new› [<circle-question-mark> Ask the support agent]",
      "Disk 84 % used48 GB free on /home",
    ],
  ]);
});

it("shows in one icon the link with the daemon and what it is asked", async () => {
  await openShell("", WORLD);
  const seen: unknown[] = [];
  // Its colour: only a lost link has one of its own.
  const colours: unknown[] = [];
  const say = async (what: string) => colours.push(at("daemon-status").dataset.st) && seen.push([what, look("daemon-status", { sr: true }), await hint(at("daemon-status"))]);
  await say("nothing");
  let ends: (() => void)[] = [];
  const begin = (label: string) => act(() => void ends.push(beginOperation(label)));
  begin("Approving node");
  await settle(250);
  seen.push(["just asked", look("daemon-status", { sr: true })]);
  await settle(100);
  await say("still under way");
  // One an extension names, with its icon.
  let done!: () => void;
  act(() => void extensionUiModule.trackOperation("Moving note", new Promise<void>((resolve) => (done = resolve)), { icon: "/ext/demo/icon.svg" }));
  await settle(400);
  await say("one of an extension");
  fireEvent.pointerEnter(at("daemon-status"));
  fireEvent.pointerMove(at("daemon-status"));
  await settle(400);
  seen.push(screen.getAllByTestId("daemon-ops-row").map((row) => row.querySelector(".sh-sb__mini-spin") === null));
  fireEvent.pointerLeave(at("daemon-status"));
  await act(async () => done());
  await settle(100);
  begin("Retrying node");
  await settle(1500);
  await say("two");
  daemon.down(true);
  await settle(100);
  await say("two, and the link lost");
  act(() => ends.splice(0).forEach((end) => end()));
  await settle(100);
  await say("the link lost");
  daemon.down(false);
  await settle(5000);
  await say("back");
  for (let i = 0; i < 10; i++) begin(`Number ${i}`);
  await settle(400);
  seen.push(look("daemon-ops-ring"));
  act(() => ends.splice(0).forEach((end) => end()));
  ends = [];
  expect(colours).toEqual(["connected", "connected", "connected", "connected", "reconnecting", "reconnecting", "connected"]);
  expect(seen).toEqual([
    ["nothing", ["<circle-check> Daemon: connected · nothing in progress"], ["Daemon: connected · nothing in progress"]],
    ["just asked", ["<circle-check> Daemon: connected · nothing in progress"]],
    ["still under way", ["<icon> 1 Approving node"], ["Approving node"]],
    ["one of an extension", ["<icon> 2 2 operations in progress"], ["In progressApproving node1 sMMoving note0.7 s"]],
    [false, true],
    ["two", ["<icon> 2 2 operations in progress"], ["In progressApproving node3 sRetrying node1 s"]],
    [
      "two, and the link lost",
      ["<circle-x> Daemon: disconnected, reconnecting…, 2 operations in progress"],
      ["In progressApproving node4 sRetrying node2 sDaemon: disconnected, reconnecting…"],
    ],
    [
      "the link lost",
      ["<circle-x> Daemon: disconnected, reconnecting…"],
      ["Daemon: disconnected, reconnecting…Actions are refused until the daemon is back"],
    ],
    ["back", ["<circle-check> Daemon: connected · nothing in progress"], ["Daemon: connected · nothing in progress"]],
    ["<icon> 9+"],
  ]);
});

it("lets in who the daemon knows, sends the others to sign in, and does not wait for ever", async () => {
  vi.useFakeTimers();
  const assign = vi.fn();
  vi.stubGlobal("location", { ...window.location, pathname: "/", search: "", hash: "#/runs/r1", assign });
  const seen: unknown[] = [];
  const said = () => document.body.textContent;
  for (const [what, answer] of [
    ["known", async () => new Response(JSON.stringify({ actor: { kind: "identified", namespace: "test", id: "alice" }, display: { name: "Alice", avatar_url: null } }))],
    ["unknown", async () => new Response(JSON.stringify({ error: "unauthenticated", message: "authentication required", redirect: "/ext/test/sign-in" }), { status: 401 })],
    ["unknown, nowhere to sign in", async () => new Response(JSON.stringify({ error: "unauthenticated", message: "authentication required" }), { status: 401 })],
    ["no daemon", async () => Promise.reject(new TypeError("Failed to fetch"))],
    ["no answer", () => new Promise<Response>(() => {})],
  ] as [string, () => Promise<Response>][]) {
    resetSignInForTests();
    resetActorsForTests();
    vi.stubGlobal("fetch", vi.fn(answer));
    render(<SignInGate><p>the app</p></SignInGate>);
    const first = said();
    await settle(4900);
    const then = said();
    await settle(200);
    seen.push([what, first, then, said(), assign.mock.calls.splice(0).flat()]);
    cleanup();
  }
  vi.useRealTimers();
  vi.unstubAllGlobals();
  expect(seen).toEqual([
    ["known", "", "the app", "the app", []],
    ["unknown", "", "Redirecting to sign in…", "Redirecting to sign in…", ["/ext/test/sign-in?next=%2F%23%2Fruns%2Fr1"]],
    ["unknown, nowhere to sign in", "", "the app", "the app", []],
    ["no daemon", "", "the app", "the app", []],
    ["no answer", "", "", "the app", []],
  ]);
});
