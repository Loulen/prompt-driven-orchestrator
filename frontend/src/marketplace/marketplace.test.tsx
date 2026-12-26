/**
 * The Marketplace: what the Sources publish, one extension open, and what a person does with it
 * (install, update, roll back, remove, delete its data), over a daemon in memory.
 */
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { announceInstalledExtensionsChanged } from "../settings/store/useInstalledExtensions";
import { resetPages, usePages } from "../shared/extensions/deepLink";
import { resetExtensions } from "../shared/extensions/store";
import type { ExtensionListing } from "../shared/generated/ExtensionListing";
import type { InstalledView } from "../shared/generated/InstalledView";
import type { SourceView } from "../shared/generated/SourceView";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { type Asked, fakeDaemon, type FakeDaemon, later, Status } from "../test/daemon";
import { hint } from "../test/hands";
import { anExtension, at as contributes, serveExtensions } from "../test/extension";
import { at, click, control, look, press, settle, type, why } from "../test/steps";
import MarketplaceSurface from "./components/MarketplaceSurface";
import { useMarketplaceStore } from "./store/marketplaceStore";
import { useMarketplaceBadge } from "./store/useMarketplaceBadge";
import { useSourcesStore } from "./store/sourcesStore";
import { useVersionChangeStore } from "./store/versionChangeStore";
import { listing, powers, source, version } from "./testing";

const MIRROR = "https://mirror.example.org/pdo/index.json";
const NO_BUILD = { kind: "platform" as const, short: "No build for this platform", reason: "this version has no executable for x86_64-unknown-linux-gnu" };
const RIGHTS = { group: "rights" as const, label: "Decides who may do what in every Projet", origin: "authorize" };
const TOLD = { group: "does" as const, label: "Is told of everything that happens", origin: "on_event" };
const SCREEN = { group: "adds" as const, label: "Adds a screen to the top bar", origin: "screen" };
const runs = (at: string, over: Partial<InstalledView> = {}): InstalledView => ({ version: at, state: "running", powers: powers([TOLD, SCREEN]), ...over });
const publishes = (...versions: string[]) => versions.map((v) => version({ version: v, powers: powers([TOLD, SCREEN]) }));

let daemon: FakeDaemon;
let listings: ExtensionListing[];
let sources: SourceView[];
/** The sentence of a refused gesture, by what it is asked on: `installed_extension purge`. */
let denied: Record<string, string>;
const README = "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/README.md";
/** The daemon does what it is asked: the extension of the body, now at the version of the body. */
const swaps = ({ body }: Asked) => {
  const { id, source: from, version: to } = body as { id: string; source: string; version: string };
  const found = listings.find((l) => l.id === id && l.source === from)!;
  found.installed = runs(to);
  delete found.kept_data;
  return { id, name: found.name, version: to, kind: "installed", state: "running", source: from };
};

beforeEach(() => {
  localStorage.clear();
  vi.stubEnv("TZ", "UTC");
  denied = {};
  sources = [source({ repo: "acme/tools" })];
  listings = [listing({ id: "demo", versions: publishes("0.2.0", "0.1.0") })];
  daemon = fakeDaemon({
    "GET /ext": [],
    "GET /marketplace": () => ({ extensions: structuredClone(listings) }),
    "GET /marketplace/readme": { markdown: "# Hello", base: README },
    "GET /extension-sources": () => sources,
    "GET /installed-extensions": [],
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { resource: string; verb: string | { action: string } }[] }).operations.map(({ resource, verb }) => {
        const sentence = denied[`${resource} ${typeof verb === "string" ? verb : verb.action}`];
        return sentence ? { decision: "deny", reason: "the rules", sentence } : { decision: "allow" };
      }),
    }),
    "POST /marketplace/install": swaps,
    "POST /marketplace/update": swaps,
    "DELETE /installed-extensions/*": ({ path }: Asked) => {
      const gone = listings.find((l) => path.endsWith(`/${l.id}`))!;
      delete gone.installed;
      gone.kept_data = { path: `/home/me/.pdo/extensions/${gone.id}`, bytes: 2048 };
      return new Response(null, { status: 204 });
    },
    "DELETE /installed-extensions/*/data": () => {
      const kept = listings[0].kept_data;
      delete listings[0].kept_data;
      return kept;
    },
  });
  vi.setSystemTime("2026-12-10T10:00:00Z");
  useMarketplaceStore.setState({ listings: null, error: null });
  useSourcesStore.setState({ sources: null, error: null });
  useVersionChangeStore.setState({ pending: {}, refusals: {} });
});
afterEach(() => {
  cleanup();
  resetToasts();
  resetPages();
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  expect(daemon.unknown.join()).toBe("");
});

/** The surface open, and what it asked of the app around it. */
async function open(over: Partial<Parameters<typeof MarketplaceSurface>[0]> = {}) {
  const said: string[] = [];
  const page = (props = over) => (
    <>
      <MarketplaceSurface open onClose={() => said.push("closed")} onOpenSettings={(to) => said.push(`Settings ${to.category}`)} {...props} />
      <Toaster />
    </>
  );
  const { rerender } = render(page());
  await settle(50);
  return { said: () => said.splice(0), show: (props: typeof over) => rerender(page(props)) };
}
const ALL = { roles: true };
const column = () => look("marketplace-list", ALL)!;
/** The rows, without the bar above them. */
const rows = () => look(screen.getByRole("listbox", { name: "Extensions" }), ALL)!;
const detail = () => look("marketplace-detail", ALL)!;
/** Its version and its gestures. */
const head = () => detail().slice(3, 5);
/** The name of the extension that is open. */
const name = () => at("marketplace-detail").querySelector("h2")!.textContent!;
const row = (id: string) => at(`marketplace-row-${id}`);
const dialog = () => document.querySelector<HTMLElement>("dialog, [role=dialog][aria-modal=true]:not([data-testid=marketplace-surface])");
/** Whether a button is the one that stands out. */
const main = (el: Element) => el.classList.contains("d-btn--primary");
const button = (name: string | RegExp, area?: string | Element) => control("button", name, area);
const tab = (name: RegExp) => click(control("tab", name, "marketplace-detail"));
const show = (which: RegExp) => click(control("radio", which, "marketplace-list"));
const choice = async (menu: string, entry: string) => {
  await click(button(menu));
  await click(control("menuitem", new RegExp(`^${entry}`)));
  await settle(300);
};
const toasts = () => screen.queryAllByTestId(/^toast-(info|success|warning|error)$/).map((toast) => `${toast.dataset.testid!.slice(6)}: ${look(toast, { titles: false })!.join(" ")}`);
/** What the person asked the daemon to change. */
const sent = () => daemon.asked(/^(POST|PUT|DELETE) (?!\/authorize)/);

it("each extension has its row: the version it would run here, where it comes from, and what can be done", async () => {
  const slow = later(null);
  daemon.on("GET /marketplace", () => slow.answer().then(() => ({ extensions: listings })));
  sources.push(source({ repo: "acme/private", access: "private", error: "GitHub refused the token (401)" }));
  listings = [
    listing({ id: "demo", siblings: [{ id: "gap", name: "Gap" }, { id: "gone", name: "Gone" }] }),
    listing({ id: "gap", versions: [version({ version: "0.4.0", compatible: false, incompatibility: NO_BUILD }), version({ version: "0.3.0" })] }),
    listing({ id: "nowhere", versions: [version({ version: "1.0.0", compatible: false, incompatibility: NO_BUILD })] }),
    listing({ id: "bare", versions: [] }),
    listing({ id: "gap", name: "Mirrored", source: MIRROR }),
    listing({ id: "kept", installed: runs("0.3.0", { update_available: "0.4.0" }) }),
    listing({ id: "moving", installed: runs("0.3.0", { update_available: "0.4.0", updating: { version: "0.4.0", phase: "starting" } }) }),
  ];
  const app = await open();
  expect(look("marketplace-surface", ALL)).toEqual([
    "<store>Marketplace",
    "[<x> Close Marketplace]",
    "(Show) [Installed]‹Installed› [on Discover]‹Discover›",
    "[<search> Search] [<ellipsis> Marketplace actions]",
    "(Extensions)",
    "Reading the Sources…",
    "status! <store> Select an extension",
  ]);
  slow.release();
  await settle();
  expect(column()).toEqual([
    "(Show) [Installed · 2 updates]‹Installed · 2 updates› [on Discover]‹Discover›",
    "[<search> Search] [<ellipsis> Marketplace actions]",
    "(Extensions) [on D Demo 0.2.0 The demo extension. acme/tools‹acme/tools› [Install]]",
    "[G Gap 0.3.0 The gap extension. acme/tools‹acme/tools› [Install]]",
    "[N Nowhere 1.0.0 The nowhere extension. acme/tools‹acme/tools› <circle-x> No build for this platform]",
    "[B Bare The bare extension. acme/tools‹acme/tools› <circle-x> No version]",
    "[M Mirrored 0.2.0 The gap extension. <globe> mirror.example.org/pdo/index.json‹https://mirror.example.org/pdo/index.json› [Install]]",
    "[K Kept 0.3.0 The kept extension. acme/tools‹acme/tools› [Update]]",
    "[M Moving 0.3.0 The moving extension. acme/tools‹acme/tools› <loader-circle: 0.4.0 · Starting…>0.4.0 · Starting…]",
  ]);
  expect([await hint(at("marketplace-why-nowhere")), await hint(at("marketplace-why-bare"))]).toEqual([["this version has no executable for x86_64-unknown-linux-gnu"], ["The Source lists no version."]]);
  // Each letter has the colour of its extension.
  expect(["demo", "nowhere"].map((id) => row(id).firstElementChild!.getAttribute("style"))).toEqual(["--av-h: var(--av-h2);", "--av-h: var(--av-h5);"]);
  // A Source that cannot be read is for Settings to say.
  expect(document.body.textContent).not.toMatch(/refused the token|acme\/private/);
  await click(button("Close Marketplace"));
  expect(app.said()).toEqual(["closed"]);
  app.show({ open: false });
  expect(screen.queryByTestId("marketplace-surface")).toBeNull();
});

it("the list is cut by tab and by search, and says why it is empty", async () => {
  listings = [
    listing({ id: "demo" }),
    listing({ id: "kept", installed: runs("0.3.0", { update_available: "0.4.0" }) }),
    listing({ id: "calm", source: MIRROR, installed: runs("0.2.0") }),
  ];
  const app = await open();
  const names = () => screen.queryAllByRole("option").map((r) => r.dataset.testid!.slice(16));
  await show(/^Installed/);
  expect([names(), column()[0]]).toEqual([["kept", "calm"], "(Show) [on Installed · 1 update]‹Installed · 1 update› [Discover]‹Discover›"]);
  await click(button("Search"));
  const field = () => screen.queryByRole("textbox", { name: "Search extensions" });
  expect(document.activeElement).toBe(field());
  expect(column().slice(1, 3)).toEqual(["[on <search> Search] [<ellipsis> Marketplace actions]", "{Search extensions: (Search extensions)}"]);
  const found: Record<string, string[]> = {};
  for (const words of [" KEPT ", "calm exten", "mirror.example", "acme", "nothing", " "]) {
    await type(field()!, words);
    found[words] = screen.queryAllByRole("option").length ? names() : rows();
  }
  expect(found).toEqual({ " KEPT ": ["kept"], "calm exten": ["calm"], "mirror.example": ["calm"], acme: ["kept"], nothing: ["(Extensions)", "status! <store> No match"], " ": ["kept", "calm"] });
  await type(field()!, "demo");
  await press("a");
  expect(field()).not.toBeNull();
  // Escape leaves the search, not the Marketplace.
  expect(await press("Escape")).toBe(false);
  expect([field(), names(), app.said()]).toEqual([null, ["kept", "calm"], []]);
  await click(button("Search"));
  await type(field()!, "kept");
  await click(button("Search"));
  expect([field(), names()]).toEqual([null, ["kept", "calm"]]);
  expect(row("kept").tabIndex, "the rows are reached by Tab").toBe(0);
  // By the keyboard: Enter and Space open a row, another key does not.
  await show(/^Discover/);
  const opened = async (key: string, id: string) => [await press(key, {}, row(id)), name()];
  expect([await opened("Enter", "kept"), await opened(" ", "calm"), await opened("x", "demo")]).toEqual([[false, "Kept"], [false, "Calm"], [true, "Calm"]]);
  await click(row("demo"));
  expect(rows().filter((line) => line.includes("[on "))).toEqual(["(Extensions) [on D Demo 0.2.0 The demo extension. acme/tools‹acme/tools› [Install]]"]);

  const empty = async () => (act(() => void useMarketplaceStore.getState().reload()), await settle(), look("marketplace-surface")!.slice(-3));
  listings[1].installed!.update_available = undefined;
  listings[0].installed = runs("0.1.0", { update_available: "0.2.0" });
  listings[2].installed!.update_available = "0.3.0";
  await empty();
  expect(column()[0]).toEqual("(Show) [Installed · 2 updates]‹Installed · 2 updates› [on Discover]‹Discover›");
  listings = [];
  const nothing = [await empty()];
  await show(/^Installed/);
  nothing.push(await empty());
  await click(button("Search"));
  await type(field()!, " ");
  nothing.push(await empty());
  expect(nothing).toEqual([
    ["[<search> Search] [<ellipsis> Marketplace actions]", "<store> Nothing published", "<store> Select an extension"],
    ["[<search> Search] [<ellipsis> Marketplace actions]", "<store> Nothing installed yet", "<store> Select an extension"],
    ["{Search extensions: }", "<store> Nothing installed yet", "<store> Select an extension"],
  ]);
});

it("says when there is no Source, or why the Marketplace cannot be read", async () => {
  listings = [];
  sources = [];
  await open();
  expect(rows()).toEqual(["(Extensions)", "status! <store> No Source yet"]);
  cleanup();
  useMarketplaceStore.setState({ listings: null, error: null });
  daemon.on("GET /marketplace", new Status(500, { error: "the index is broken" }));
  await open();
  expect(rows()).toEqual(["(Extensions)", "the index is broken"]);
  daemon.on("GET /marketplace", {});
  await act(() => useMarketplaceStore.getState().reload());
  expect(rows()).toEqual(["(Extensions)", "status! <store> No Source yet"]);
});

it("an extension opens on its README, then shows its versions and what it may do", async () => {
  listings = [
    listing({
      id: "demo",
      siblings: [{ id: "other", name: "Other" }, { id: "unlisted", name: "Unlisted" }],
      versions: [
        version({ version: "0.3.0", compatible: false, incompatibility: NO_BUILD, contract: "0.60.0" }),
        version({ version: "0.2.0", powers: powers([SCREEN, RIGHTS, { group: "does", label: "Uses the hook on_dream", origin: "on_dream", unknown: true }, TOLD]) }),
        version({ version: "0.1.0", published_at: "2026-11-01T23:30:00Z", on_disk: true }),
        version({ version: "0.0.9", published_at: undefined, compatible: false }),
      ],
    }),
    listing({ id: "other", versions: [version({ version: "1.0.0", compatible: false, incompatibility: NO_BUILD, powers: powers([RIGHTS]) })] }),
    listing({ id: "other", name: "Elsewhere", source: MIRROR, siblings: [{ id: "twin", name: "Twin" }], versions: [] }),
    listing({ id: "twin", source: MIRROR, siblings: [{ id: "other", name: "Elsewhere" }], installed: runs("0.1.0") }),
  ];
  await open();
  expect(detail()).toEqual([
    "D",
    "Demo",
    "The demo extension.",
    "acme/tools‹acme/tools› 0.2.0 Extension API 0.52.0 Published 2026-12-03",
    "[<download>Install 0.2.0]",
    "Also from tools: [OOther]",
    "(Extension) [on Readme] [Versions 4] [Capabilities 4]",
    "Hello",
  ]);
  await tab(/^Versions/);
  expect(detail().slice(-5)).toEqual([
    "(Extension) [Readme] [on Versions 4] [Capabilities 4]",
    "0.3.0 2026-12-03 <circle-x> No build for this platform",
    "0.2.0 2026-12-03 <circle-check> Compatible",
    "0.1.0 2026-11-01 On disk‹This version is on disk: choosing it needs no download› <circle-check> Compatible",
    "0.0.9 <circle-x> Not compatible",
  ]);
  expect(await hint(control("tab", /^Versions/).closest(".mk-detail")!.querySelector(".mk-versions__no")!)).toEqual(["this version has no executable for x86_64-unknown-linux-gnu"]);
  await tab(/^Capabilities/);
  expect(look("marketplace-capabilities", ALL)).toEqual([
    "<shield-half>Rights and identity",
    "<circle-check> Decides who may do what in every Projet authorize",
    "<circle-check> Adds a screen to the top bar screen",
    "<circle-question-mark> Uses the hook on_dream on_dream",
    "<circle-check> Is told of everything that happens on_event",
    "status! <shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
  ]);
  // The rights are framed apart; a hook the core cannot describe has its own mark.
  expect(look("marketplace-rights", ALL)).toEqual(["<shield-half>Rights and identity", "<circle-check> Decides who may do what in every Projet authorize"]);
  expect([...document.querySelectorAll("[data-unknown=true]")].map((li) => li.textContent)).toEqual(["Uses the hook on_dreamon_dream"]);
  await click(button("Other", "marketplace-siblings"));
  expect(detail()).toEqual([
    "O",
    "Other",
    "The other extension.",
    "acme/tools‹acme/tools› 1.0.0 Extension API 0.52.0 Published 2026-12-03",
    "[off <download>Install]",
    "(Extension) [on Readme] [Versions 1] [Capabilities 1]",
    "Hello",
  ]);
  expect(await why(button("Install", "marketplace-detail"))).toEqual("this version has no executable for x86_64-unknown-linux-gnu");
  await click(document.querySelectorAll<HTMLElement>("[data-testid=marketplace-row-other]")[1]);
  expect(detail()).toEqual([
    "E",
    "Elsewhere",
    "The other extension.",
    "<globe> mirror.example.org/pdo/index.json‹https://mirror.example.org/pdo/index.json›",
    "[off <download>Install]",
    "Also from mirror.example.org: [TTwin]",
    "(Extension) [on Readme] [Versions 0] [Capabilities 0]",
    "Hello",
  ]);
  await tab(/^Capabilities/);
  expect(look("marketplace-capabilities")).toBeNull();
  // A sibling is found even from the Installed tab, which does not list it.
  await show(/^Installed/);
  await click(button("Elsewhere", "marketplace-siblings"));
  expect([column()[0], detail()[1]]).toEqual(["(Show) [Installed]‹Installed› [on Discover]‹Discover›", "Elsewhere"]);
});

it("a README reads as on GitHub: its HTML kept and made safe, its addresses from where it is", async () => {
  listings = [listing({ id: "demo" }), listing({ id: "other" }), listing({ id: "third" })];
  const slow = later(null);
  const texts: Record<string, () => unknown> = {
    demo: () => ({
      markdown: [
        '<h1 align="center">Demo</h1>',
        "",
        '<p><picture><source srcset="docs/a.gif 2x" media="(min-width: 1px)" type="image/gif"><img src="docs/a.jpg" alt="A walkthrough" width="100%" height="9" align="left"></picture></p>',
        "",
        "See [the CLI](docs/cli.md?plain=1#top), [the root](../../README.md), [below](#below), [mail](mailto:a@example.com), [PDO](https://example.com/pdo) and [host](//example.com/x).",
        "",
        '<a name="here">anchor</a><img alt="nothing"><img src="x.png" onerror="alert(1)"><script>alert(2)</script>',
        "",
        "| a | b |",
        "|---|---|",
        "| 1 | 2 |",
      ].join("\n"),
      base: README,
    }),
    other: () => slow.answer().then(() => ({ markdown: "late", base: README })),
    third: () => new Status(404, { error: "`third` has no README" }),
    mirrored: () => ({ markdown: "[doc](a/b.md) ![pic](c.png)", base: MIRROR }),
    broken: () => ({ markdown: "[doc](a/b.md)", base: "" }),
  };
  daemon.on("GET /marketplace/readme", ({ query }: Asked) => texts[query.id]());
  await open();
  const readme = at("marketplace-readme");
  expect(look(readme)).toEqual(["Demo", "See the CLI, the root, below, mail, PDO and host.", "anchor", "a b", "1 2"]);
  const tags = (names: string, ...attributes: string[]) => [...at("marketplace-readme").querySelectorAll(names)].map((el) => attributes.map((a) => el.getAttribute(a)));
  expect(tags("a[href^=http]", "target"), "a link leaves the app where it is").toEqual([["_blank"], ["_blank"], ["_blank"]]);
  expect(tags("a", "href")).toEqual([
    ["https://github.com/acme/tools/blob/v0.2.0/extensions/demo/docs/cli.md?plain=1#top"],
    ["https://github.com/acme/tools/blob/v0.2.0/README.md"],
    ["#below"],
    ["mailto:a@example.com"],
    ["https://example.com/pdo"],
    ["//example.com/x"],
    [null],
  ]);
  expect(tags("h1, img, source", "align", "src", "srcset", "media", "type", "alt", "width", "height", "onerror")).toEqual([
    ["center", null, null, null, null, null, null, null, null],
    [null, null, "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/docs/a.gif 2x", "(min-width: 1px)", "image/gif", null, null, null, null],
    ["left", "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/docs/a.jpg", null, null, null, "A walkthrough", "100%", "9", null],
    [null, null, null, null, null, "nothing", null, null, null],
    [null, "https://raw.githubusercontent.com/acme/tools/v0.2.0/extensions/demo/x.png", null, null, null, null, null, null, null],
  ]);
  expect(readme.querySelector("script")).toBeNull();
  expect(readme.textContent).not.toContain("alert");
  // The next one is slow, and the person is elsewhere when it answers.
  await click(row("other"));
  const waiting = detail().at(-1);
  await click(row("third"));
  slow.release();
  await settle();
  expect([waiting, detail().at(-1)]).toEqual(["Reading the README…", "This extension has no README."]);
  listings = [listing({ id: "mirrored", source: MIRROR }), listing({ id: "broken", source: MIRROR })];
  await act(() => useMarketplaceStore.getState().reload());
  await settle();
  expect(tags("a, img", "href", "src")).toEqual([["https://mirror.example.org/pdo/a/b.md", null], [null, "https://mirror.example.org/pdo/c.png"]]);
  await click(row("broken"));
  expect(tags("a, img", "href", "src")).toEqual([["a/b.md", null]]);
  expect(daemon.asked(/readme/)).toEqual([
    "GET /marketplace/readme?source=acme/tools&id=demo",
    "GET /marketplace/readme?source=acme/tools&id=other",
    "GET /marketplace/readme?source=acme/tools&id=third",
    "GET /marketplace/readme?source=https://mirror.example.org/pdo/index.json&id=mirrored",
    "GET /marketplace/readme?source=https://mirror.example.org/pdo/index.json&id=broken",
  ]);
});

it("installs the version a person takes, once they read what it will do", async () => {
  listings = [
    listing({
      id: "demo",
      versions: [
        version({ version: "0.3.0", compatible: false, incompatibility: NO_BUILD }),
        version({ version: "0.2.0", powers: powers([RIGHTS]) }),
        version({ version: "0.1.0", powers: powers([SCREEN]) }),
        version({ version: "0.0.1", compatible: false }),
      ],
    }),
    listing({ id: "other" }),
  ];
  serveExtensions(daemon, [anExtension("demo", [contributes("topbar/start", "screen", "Page")])], { demo: { Page: () => null } });
  const app = await open();
  await click(row("other"));
  await click(button("Install", row("demo")));
  // The row is open behind the window.
  expect([detail()[1], look(dialog()!, ALL)]).toEqual([
    "Demo",
    [
      "D",
      "Install Demo‹Install Demo›",
      "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
      "Version‹Version›",
      "[0.2.0 <chevron-down> =Version]‹0.2.0›",
      "<shield-half>Rights and identity",
      "<circle-check> Decides who may do what in every Projet authorize",
      "status! <shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
      "[Cancel] [<download>Install 0.2.0]",
    ],
  ]);
  await click(button("Cancel", dialog()!));
  expect(dialog()).toBeNull();
  await click(button("Install", row("demo")));
  await press("Escape", {}, dialog()!);
  await settle(300);
  expect([dialog(), app.said()], "Escape leaves the window, not the Marketplace").toEqual([null, []]);
  expect(main(button("Install 0.2.0", "marketplace-detail"))).toBe(true);
  await click(button("Install 0.2.0", "marketplace-detail"));
  expect([main(button("Install 0.2.0", dialog()!)), main(button("Cancel", dialog()!))]).toEqual([true, false]);
  await click(button(/^Version/, dialog()!));
  const versions = screen.getAllByRole("listbox").at(-1)!;
  expect(look(versions)).toEqual(["[off 0.3.0 · latest No build for this platform]‹this version has no executable for x86_64-unknown-linux-gnu›", "[on <check> 0.2.0]", "[0.1.0]", "[off 0.0.1]"]);
  await click(control("option", "0.1.0", versions));
  expect(look(dialog()!)!.slice(3)).toEqual([
    "Version‹Version›",
    "[0.1.0 <chevron-down>]‹0.1.0›",
    "<circle-check> Adds a screen to the top bar screen",
    "<shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
    "[Cancel] [<download>Install 0.1.0]",
  ]);
  expect(sent()).toEqual([]);

  const slow = later(null);
  daemon.on("POST /marketplace/install", () => slow.answer().then(() => new Status(400, { error: "The download does not match the manifest." })));
  await click(button("Install 0.1.0", dialog()!));
  const during = look(dialog()!, ALL)!.slice(-1);
  await press("Escape");
  expect(dialog(), "it stays open while it installs").not.toBeNull();
  slow.release();
  await settle();
  expect([during, look(dialog()!, ALL)!.slice(-4), toasts()]).toEqual([
    ["[Cancel] [off <loader-circle>Installing…]"],
    [
      "<circle-check> Adds a screen to the top bar screen",
      "status! <shield-alert> Runs with PDO's rights, unconfined It can read and change everything PDO can on this machine, the other extensions' data and secrets included. Install it only from a Source you trust.",
      "alert! <circle-x> Not installed The download does not match the manifest.‹The download does not match the manifest.›",
      "[Cancel] [<download>Install 0.1.0]",
    ],
    ["error: <circle-alert> Installing extension failed: The download does not match the manifest. [<x> Dismiss]"],
  ]);
  const again = later(null);
  daemon.on("POST /marketplace/install", (asked: Asked) => again.answer().then(() => swaps(asked)));
  await press("Enter", { ctrlKey: true }, dialog()!);
  expect(look(dialog()!)!.join()).not.toContain("does not match");
  again.release();
  await settle(300);
  expect([dialog(), sent(), rows()[0], detail()[1]]).toEqual([
    null,
    [
      "POST /marketplace/install {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"0.1.0\",\"confirmed\":true}",
      "POST /marketplace/install {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"0.1.0\",\"confirmed\":true}",
    ],
    "(Extensions) [on D Demo 0.1.0 The demo extension. acme/tools‹acme/tools›]",
    "Demo",
  ]);
  expect(toasts()).toEqual(["error: <circle-alert> Installing extension failed: The download does not match the manifest. [<x> Dismiss]", "success: <circle-check> Demo 0.1.0 is installed. [Open] [<x> Dismiss]"]);
  await click(button("Open"));
  expect([app.said(), usePages.getState().open]).toEqual([["closed"], { key: "demo:Page", extension: "demo", location: "topbar/start", path: "" }]);
});

it("updates in one click, from the row or from the detail, and keeps the reason of a refusal", async () => {
  listings = [
    listing({ id: "demo", versions: publishes("1.3.0", "1.2.0"), installed: runs("1.2.0", { update_available: "1.3.0" }) }),
    listing({ id: "kept", versions: publishes("2.0.0", "1.0.0"), installed: runs("1.0.0", { update_available: "2.0.0" }) }),
  ];
  serveExtensions(daemon, [anExtension("kept", [contributes("topbar/start", "screen", "Page")])], { kept: { Page: () => null } });
  const app = await open();
  expect(head()).toEqual(["acme/tools‹acme/tools› 1.2.0 Extension API 0.52.0 Published 2026-12-03", "[<circle-arrow-up>Update to 1.3.0] [<chevron-down> Demo actions]"]);
  const slow = later(null);
  daemon.on("POST /marketplace/update", (asked: Asked) => slow.answer().then(() => swaps(asked)));
  await click("marketplace-update-kept");
  expect([rows(), head()]).toEqual([
    [
      "(Extensions) [D Demo 1.2.0 The demo extension. acme/tools‹acme/tools› [Update]]",
      "[on K Kept 1.0.0 The kept extension. acme/tools‹acme/tools› <loader-circle: 2.0.0 · Downloading…>2.0.0 · Downloading…]",
    ],
    ["acme/tools‹acme/tools› 1.0.0 Extension API 0.52.0 Published 2026-12-03", "[off <loader-circle>2.0.0 · Downloading…] [<chevron-down> Kept actions]"],
  ]);
  await tab(/^Versions/);
  expect(look("marketplace-versions", ALL)).toEqual(["2.0.0 2026-12-03 [off <loader-circle>Changing…]", "1.0.0 2026-12-03 <circle-check> Current"]);
  slow.release();
  await settle();
  expect([rows()[1], head(), look("marketplace-versions", ALL), toasts(), sent()]).toEqual([
    "[on K Kept 2.0.0 The kept extension. acme/tools‹acme/tools›]",
    ["acme/tools‹acme/tools› 2.0.0 Extension API 0.52.0 Published 2026-12-03", "[off Installed] [<chevron-down> Kept actions]"],
    ["2.0.0 2026-12-03 <circle-check> Current", "1.0.0 2026-12-03 [Roll back to this]"],
    ["success: <circle-check> Kept now runs 2.0.0. [Open] [<x> Dismiss]"],
    ["POST /marketplace/update {\"source\":\"acme/tools\",\"id\":\"kept\",\"version\":\"2.0.0\",\"confirmed\":true}"],
  ]);
  expect([main(at("marketplace-primary")), main(at("marketplace-update-demo"))], "nothing left to do on the one that is up to date").toEqual([false, true]);
  expect(await why("marketplace-primary")).toEqual("2.0.0 is the newest version that runs here");
  await click(button("Open"));
  expect([app.said(), usePages.getState().open]).toEqual([["closed"], { key: "kept:Page", extension: "kept", location: "topbar/start", path: "" }]);

  daemon.on("POST /marketplace/update", new Status(400, { error: "1.3.0 was refused: handshake failed. The previous version, 1.2.0, was kept." }));
  await click("marketplace-update-demo");
  expect([rows(), detail().slice(1, 9)]).toEqual([
    [
      "(Extensions) [on D Demo 1.2.0 The demo extension. acme/tools‹acme/tools› [Update] alert! <circle-x> Update refused [Dismiss] 1.3.0 was refused: handshake failed. The previous version, 1.2.0, was kept.]",
      "[K Kept 2.0.0 The kept extension. acme/tools‹acme/tools›]",
    ],
    [
      "Demo",
      "The demo extension.",
      "acme/tools‹acme/tools› 1.2.0 Extension API 0.52.0 Published 2026-12-03",
      "[<circle-arrow-up>Update to 1.3.0] [<chevron-down> Demo actions]",
      "alert! <circle-x> Update refused [Dismiss] 1.3.0 was refused: handshake failed. The previous version, 1.2.0, was kept.",
      "(Extension) [on Readme] [Versions 2] [Capabilities 2]",
      "Hello",
    ],
  ]);
  // To dismiss is not to open the row: the other one stays open.
  await click(row("kept"));
  await click(button("Dismiss", row("demo")));
  expect([name(), screen.queryAllByText("Update refused").length]).toEqual(["Kept", 0]);
  await click(row("demo"));
  await click(button("Update to 1.3.0"));
  await click(button("Dismiss", "marketplace-detail"));
  expect([name(), screen.queryAllByText("Update refused").length]).toEqual(["Demo", 0]);
  // Each extension keeps its own.
  listings[1].installed = runs("2.0.0", { update_available: "3.0.0" });
  await act(() => useMarketplaceStore.getState().reload());
  await click("marketplace-update-demo");
  await click("marketplace-update-kept");
  expect(rows().filter((line) => line.includes("Update refused")).length).toBe(2);
  await click(button("Dismiss", row("kept")));
  expect([rows().filter((line) => line.includes("Update refused")).length, toasts().at(-1)]).toEqual([1, "error: <circle-alert> Updating extension failed: 1.3.0 was refused: handshake failed. The previous version, 1.2.0, was kept. [<x> Dismiss]"]);
  await click(row("demo"));
  await click(button("Dismiss", row("demo")));
  // The next try takes the reason of the last one away.
  await click("marketplace-update-demo");
  expect(screen.queryAllByText("Update refused").length).toBe(2);
  daemon.on("POST /marketplace/update", () => swaps({ body: { id: "demo", source: "acme/tools", version: "1.3.0" } } as Asked));
  await click("marketplace-update-demo");
  // It has no screen to open.
  expect([screen.queryAllByText("Update refused").length, detail()[1], toasts().at(-1)]).toEqual([0, "Demo", "success: <circle-check> Demo now runs 1.3.0. [<x> Dismiss]"]);
});

it("asks before a roll back, and before an update that does more or decides rights", async () => {
  listings = [
    listing({
      id: "demo",
      versions: [
        ...publishes("1.3.0", "1.2.0"),
        { ...publishes("1.1.4")[0], on_disk: true },
        version({ version: "0.9.0", compatible: false, incompatibility: { kind: "contract", short: "Built for an older PDO", reason: "built for extension API 0.1" } }),
        version({ version: "0.8.0", compatible: false }),
      ],
      installed: runs("1.2.0", { update_available: "1.3.0" }),
    }),
  ];
  await open();
  await choice("Demo actions", "Choose a version…");
  expect(look("marketplace-versions", ALL)).toEqual([
    "1.3.0 2026-12-03 [Update to this]",
    "1.2.0 2026-12-03 <circle-check> Current",
    "1.1.4 2026-12-03 On disk‹This version is on disk: choosing it needs no download› [Roll back to this]",
    "0.9.0 2026-12-03 <circle-x> Built for an older PDO [off Roll back to this]",
    "0.8.0 2026-12-03 <circle-x> Not compatible [off Roll back to this]",
  ]);
  const version_ = (v: string) => at(`marketplace-version-${v}`);
  // The button of the menu, which has the focus again, may say its name too.
  const reason = async (v: string) => (await hint(button("Roll back to this", version_(v)))).at(-1);
  expect([await reason("0.9.0"), await reason("0.8.0")]).toEqual(["built for extension API 0.1", "Not compatible"]);
  await click(button("Roll back to this", version_("1.1.4")));
  expect(look(dialog()!, ALL)).toEqual([
    "Roll back Demo?‹Roll back Demo?›",
    "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
    "Content written by 1.2.0 may not read in 1.1.4.",
    "1.2.0 → 1.1.4‹1.2.0 → 1.1.4›",
    "[Cancel] [Roll back]",
  ]);
  expect(button("Roll back", dialog()!).className).toContain("danger");
  await click(button("Cancel", dialog()!));
  expect([dialog(), sent()]).toEqual([null, []]);
  await click(button("Roll back to this", version_("1.1.4")));
  await click(button("Roll back", dialog()!));
  expect([dialog(), sent(), toasts(), detail()[1]]).toEqual([null, ["POST /marketplace/update {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"1.1.4\",\"confirmed\":true}"], ["success: <circle-check> Demo now runs 1.1.4. [<x> Dismiss]"], "Demo"]);

  listings[0].installed = runs("1.2.0", { update_available: "1.3.0", answers_rights: true });
  await act(() => useMarketplaceStore.getState().reload());
  await click("marketplace-update-demo");
  expect(look(dialog()!, ALL)).toEqual([
    "Update Demo?‹Update Demo?›",
    "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
    "Requests are refused during the swap.",
    "1.2.0 → 1.3.0‹1.2.0 → 1.3.0›",
    "It decides rights and identity: who is who, who may do what.",
    "[Cancel] [Update]",
  ]);
  expect(button("Update", dialog()!).className).not.toContain("danger");
  await click(button("Cancel", dialog()!));
  listings[0].installed = runs("1.2.0", { update_available: "1.3.0" });
  listings[0].versions[0].powers = powers([RIGHTS, TOLD, SCREEN]);
  await act(() => useMarketplaceStore.getState().reload());
  await click(button("Update to 1.3.0", "marketplace-detail"));
  expect(look(dialog()!, ALL)).toEqual([
    "Update Demo?‹Update Demo?›",
    "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
    "1.3.0 does more than 1.2.0:",
    "1.2.0 → 1.3.0‹1.2.0 → 1.3.0›",
    "Decides who may do what in every Projet (authorize)",
    "[Cancel] [Update]",
  ]);
  await click(button("Update", dialog()!));
  expect([dialog(), sent().slice(1)]).toEqual([null, ["POST /marketplace/update {\"source\":\"acme/tools\",\"id\":\"demo\",\"version\":\"1.3.0\",\"confirmed\":true}"]]);
});

it("removes an extension and keeps its data, then deletes the data when asked", async () => {
  listings = [listing({ id: "demo", installed: runs("0.2.0") }), listing({ id: "other" })];
  await open();
  await show(/^Installed/);
  await click(button("Demo actions"));
  expect(look(screen.getByRole("menu"), ALL)).toEqual(["(Demo actions) [<list-tree> Choose a version…]", "[<trash2> Remove…]"]);
  await click(control("menuitem", "Remove…"));
  await settle(300);
  expect(look(dialog()!, ALL)).toEqual(["Remove Demo?‹Remove Demo?›", "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]", "Its screen, routes and CLI verbs disappear at once.", "Its data is kept.", "[Cancel] [Remove]"]);
  await click(button("Cancel", dialog()!));
  await choice("Demo actions", "Remove…");
  await click(button("Remove", dialog()!));
  await settle(300);
  expect([dialog(), sent(), toasts(), rows()]).toEqual([null, ["DELETE /installed-extensions/demo?confirmed=true"], ["success: <circle-check> Demo removed. Its data is kept. [<x> Dismiss]"], ["(Extensions)", "status! <store> Nothing installed yet"]]);
  await show(/^Discover/);
  expect(detail().slice(0, 9)).toEqual([
    "D",
    "Demo",
    "The demo extension.",
    "acme/tools‹acme/tools› 0.2.0 Extension API 0.52.0 Published 2026-12-03",
    "[<download>Install 0.2.0]",
    "status! <circle-question-mark> Its data is still here Install finds it again. [<trash2>Purge its data…] /home/me/.pdo/extensions/demo · 2 KB",
    "(Extension) [on Readme] [Versions 2] [Capabilities 2]",
    "Hello",
  ]);
  await click(button("Purge its data…"));
  expect(look(dialog()!, ALL)).toEqual([
    "Delete Demo's data?‹Delete Demo's data?›",
    "[100% =Modal zoom 100%] [<maximize2> Expand] [<x> Close]",
    "This cannot be undone.",
    "2 KB · /home/me/.pdo/extensions/demo‹2 KB · /home/me/.pdo/extensions/demo›",
    "[Cancel] [Delete]",
  ]);
  await click(button("Cancel", dialog()!));
  expect([dialog(), sent().length]).toEqual([null, 1]);
  await click(button("Purge its data…"));
  expect(button("Delete", dialog()!).className).toContain("danger");
  await click(button("Delete", dialog()!));
  await settle(300);
  expect([dialog(), sent().slice(1), toasts(), screen.queryByText("Its data is still here")]).toEqual([null, ["DELETE /installed-extensions/demo/data"], ["success: <circle-check> Demo removed. Its data is kept. [<x> Dismiss]", "success: <circle-check> Demo's data is deleted. [<x> Dismiss]"], null]);
});

it("an installed extension with a page of Settings has its cog, on the row and in the detail", async () => {
  listings = [listing({ id: "demo", installed: runs("0.2.0") }), listing({ id: "plain", installed: runs("0.2.0") }), listing({ id: "board" })];
  serveExtensions(
    daemon,
    [anExtension("board", [contributes("settings/page", "tab", "Page")]), anExtension("demo", [contributes("settings/page", "tab", "Page")])],
    { board: { Page: () => null }, demo: { Page: () => null } },
  );
  const app = await open();
  expect([rows(), head()]).toEqual([
    [
      "(Extensions) [on D Demo 0.2.0 The demo extension. acme/tools‹acme/tools› [<icon> Demo settings]]",
      "[P Plain 0.2.0 The plain extension. acme/tools‹acme/tools›]",
      "[B Board 0.2.0 The board extension. acme/tools‹acme/tools› [Install]]",
    ],
    ["acme/tools‹acme/tools› 0.2.0 Extension API 0.52.0 Published 2026-12-03", "[off Installed] [<chevron-down> Demo actions] [<icon> Demo settings]"],
  ]);
  await click(row("plain"));
  expect(head()).toEqual(["acme/tools‹acme/tools› 0.2.0 Extension API 0.52.0 Published 2026-12-03", "[off Installed] [<chevron-down> Plain actions]"]);
  await click(button("Demo settings", row("demo")));
  // The cog of a row does not open the row.
  expect([app.said(), detail()[1]]).toEqual([["Settings demo:Page"], "Plain"]);
  await click(row("demo"));
  await click(button("Demo settings", "marketplace-detail"));
  expect(app.said()).toEqual(["Settings demo:Page"]);
});

it("the menu adds a Source, shows the Sources, reads them again, and installs from a file", async () => {
  sources = [source({ repo: "acme/tools" }), source({ repo: MIRROR })];
  const app = await open();
  await click(button("Marketplace actions"));
  expect(look(screen.getByRole("menu"), ALL)).toEqual(["(Marketplace actions) [<plus> Add a Source…]", "[<folder-git2> Manage Sources 2]", "[<refresh-cw> Read Sources again]", "---", "[<file-up> Install from a file…]"]);
  await click(control("menuitem", "Add a Source…"));
  await settle(300);
  const add = async (repo: string, over: Partial<SourceView>) => {
    daemon.on("POST /extension-sources", () => (sources.push(source({ repo, ...over })), sources.at(-1)));
    await type(dialog()!.querySelector("input")!, repo);
    await click(button("Add", dialog()!));
    await settle(300);
  };
  await add("acme/new", {});
  expect([dialog(), sent(), toasts()]).toEqual([null, ["POST /extension-sources {\"repo\":\"acme/new\"}"], ["success: <circle-check> acme/new added. [<x> Dismiss]"]]);
  await choice("Marketplace actions", "Add a Source…");
  await add("https://acme.example/index.json", { error: "unreachable" });
  expect(toasts()).toEqual(["success: <circle-check> acme/new added. [<x> Dismiss]", "error: <circle-alert> acme.example/index.json added, but it could not be read. [<x> Dismiss]"]);
  await choice("Marketplace actions", "Add a Source…");
  await click(control("radio", "Private, with a token", dialog()!));
  await type(dialog()!.querySelectorAll("input")[1], "s3cret");
  await add("acme/private", {});
  expect(sent().at(-1)).toEqual("POST /extension-sources {\"repo\":\"acme/private\",\"token\":\"s3cret\"}");
  sources.pop();
  await act(() => useSourcesStore.getState().reload());
  await choice("Marketplace actions", "Add a Source…");
  await click(button("Cancel", dialog()!));
  expect(dialog()).toBeNull();

  await click(button("Marketplace actions"));
  await click(control("menuitem", /^Manage Sources/));
  await settle(300);
  expect(look("marketplace-sources-drawer", ALL)).toEqual([
    "Sources",
    "Esc returns to the Marketplace",
    "[<x> Close panel]",
    "Source Access Extensions Read",
    "<folder-git2> acme/tools‹acme/tools› Public 1 5 d ago [<ellipsis> acme/tools actions]",
    "<globe> mirror.example.org/pdo/index.json‹https://mirror.example.org/pdo/index.json› Public 1 5 d ago [<ellipsis> https://mirror.example.org/pdo/index.json actions]",
    "<folder-git2> acme/new‹acme/new› Public 1 5 d ago [<ellipsis> acme/new actions]",
    "<globe> acme.example/index.json‹https://acme.example/index.json› Public 1 Unreadable [<ellipsis> https://acme.example/index.json actions]",
    "alert! <circle-x> Could not be read [<refresh-cw>Read again] unreachable",
  ]);
  // Each gesture on a Source names it whole, an address with its slashes included.
  for (const [method, path] of [["POST", "refresh"], ["PUT", "token"]]) daemon.on(`${method} /extension-sources/*/${path}`, source({ repo: MIRROR }));
  daemon.on("DELETE /extension-sources/*", () => ((sources = []), new Response(null, { status: 204 })));
  await click(button("Read again", "marketplace-sources-drawer"));
  await click(button(`${MIRROR} actions`));
  expect(screen.getAllByRole("menuitem").map((entry) => look(entry)!.join())).toEqual(["[<refresh-cw> Read again]", "[<key-round> Replace the token…]", "[<trash2> Remove…]"]);
  await click(control("menuitem", /token/));
  await settle(300);
  expect(look(dialog()!)).toEqual([
    "Replace the token‹Replace the token›",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "Source‹Source›",
    "{: https://mirror.example.org/pdo/index.json}",
    "Token‹It is stored on the daemon's machine and never shown again.›",
    "{Paste the new token: (Paste the new token)}",
    "[Cancel] [off Replace]",
  ]);
  await type(dialog()!.querySelectorAll("input")[1], "t0k");
  await click(button("Replace", dialog()!));
  await settle(300);
  await choice(`${MIRROR} actions`, "Remove…");
  await click(button("Remove", dialog()!));
  await settle(300);
  expect(sent().slice(3)).toEqual([
    "POST /extension-sources/https://acme.example/index.json/refresh",
    "PUT /extension-sources/https://mirror.example.org/pdo/index.json/token {\"token\":\"t0k\"}",
    "DELETE /extension-sources/https://mirror.example.org/pdo/index.json",
  ]);
  await click(button("Add a Source…", "marketplace-sources-drawer"));
  expect(look(dialog()!)![0]).toEqual("Add a Source‹Add a Source›");
  await click(button("Cancel", dialog()!));
  await settle(300);
  expect(look("marketplace-sources-drawer")!.at(-1)).toEqual("No Source yet. [Add a Source…]");
  daemon.on("GET /extension-sources", new Status(500, { error: "the store is locked" }));
  await act(() => useSourcesStore.getState().reload());
  expect(look("marketplace-sources-drawer")!.slice(3)).toEqual(["Source Access Extensions Read", "the store is locked", "No Source yet. [Add a Source…]"]);
  // Escape leaves the drawer first, the Marketplace after.
  await press("Escape");
  await settle(300);
  expect([screen.queryByTestId("marketplace-sources-drawer"), app.said()]).toEqual([null, []]);
  await press("Escape");
  expect(app.said()).toEqual(["closed"]);
  await choice("Marketplace actions", "Manage Sources");
  await click(button("Close panel"));
  await settle(300);
  expect([screen.queryByTestId("marketplace-sources-drawer"), app.said()]).toEqual([null, []]);

  daemon.on("POST /extension-sources/refresh", () => (listings.push(listing({ id: "fresh" })), sources));
  await choice("Marketplace actions", "Read Sources again");
  expect([sent().slice(-1), toasts().slice(-1), rows().length]).toEqual([["POST /extension-sources/refresh"], ["success: <circle-check> Sources read again. [<x> Dismiss]"], 2]);
  daemon.on("POST /extension-sources/refresh", new Status(500, { error: "no network" }));
  await choice("Marketplace actions", "Read Sources again");
  expect(toasts().slice(-1)).toEqual(["error: <circle-alert> Reading Sources failed: no network [<x> Dismiss]"]);
  await choice("Marketplace actions", "Install from a file…");
  expect(look(dialog()!)!.slice(0, 3)).toEqual(["Install from a file‹Install from a file›", "[100%] [<maximize2> Expand] [<x> Close]", "Folder or executable‹A path on the machine the daemon runs on.›"]);
  await click(button("Cancel", dialog()!));
  expect(dialog()).toBeNull();
  await choice("Marketplace actions", "Install from a file…");
  daemon.on("POST /installed-extensions", () => (listings.push(listing({ id: "local", installed: runs("0.9.0") })), { id: "local", name: "Local", version: "0.9.0", kind: "installed", state: "running", source: "From a file" }));
  await type(dialog()!.querySelector("input")!, "/srv/local");
  await click(button("Install", dialog()!));
  await settle(300);
  expect([dialog(), toasts().slice(-1), rows().at(-1)]).toEqual([null, ["success: <circle-check> Local 0.9.0 is installed. [<x> Dismiss]"], "[L Local 0.9.0 The local extension. acme/tools‹acme/tools›]"]);
});

it("a person without the right sees each gesture greyed, with the reason", async () => {
  for (const what of ["installed_extension create", "installed_extension update", "installed_extension delete", "installed_extension purge", "extension_source create", "extension_source refresh"]) denied[what] = `You can't: ${what}.`;
  listings = [
    listing({ id: "demo", versions: publishes("1.3.0", "1.2.0"), installed: runs("1.2.0", { update_available: "1.3.0" }) }),
    listing({ id: "fresh", kept_data: { path: "/data/fresh", bytes: 12 } }),
  ];
  await open();
  await tab(/^Versions/);
  const greyed: Record<string, (string | null)[]> = {};
  const ask = async (gesture: string, el: Element) => {
    greyed[gesture] = [look(el)!.join(), await why(el)];
    await click(el);
  };
  await ask("update on the row", at("marketplace-update-demo"));
  await ask("update in the detail", button("Update to 1.3.0"));
  await ask("update to a version", button("Update to this"));
  await click(button("Demo actions"));
  expect(look(screen.getByRole("menu").parentElement!)).toEqual(["[<list-tree> Choose a version…]", "[off <trash2> Remove…]", "<lock> You can't: installed_extension delete."]);
  await click(control("menuitem", "Remove…"));
  await press("Escape");
  await settle(300);
  await ask("install on the row", button("Install", row("fresh")));
  await click(row("fresh"));
  await ask("install in the detail", button("Install 0.2.0"));
  await ask("purge", button("Purge its data…"));
  await click(button("Marketplace actions"));
  for (const entry of ["Add a Source…", "Read Sources again", "Install from a file…"]) await ask(entry, control("menuitem", entry));
  expect(greyed).toEqual({
    "update on the row": ["[off Update]", "You can't: installed_extension update."],
    "update in the detail": ["[off <circle-arrow-up>Update to 1.3.0]", "You can't: installed_extension update."],
    "update to a version": ["[off Update to this]", "You can't: installed_extension update."],
    "install on the row": ["[off Install]", "You can't: installed_extension create."],
    "install in the detail": ["[off <download>Install 0.2.0]", "You can't: installed_extension create."],
    purge: ["[off <trash2>Purge its data…]", "You can't: installed_extension purge."],
    "Add a Source…": ["[off <plus> Add a Source…]", "You can't: extension_source create."],
    "Read Sources again": ["[off <refresh-cw> Read Sources again]", "You can't: extension_source refresh."],
    "Install from a file…": ["[off <file-up> Install from a file…]", "You can't: installed_extension create."],
  });
  expect([dialog(), sent()]).toEqual([null, []]);
});

it("« Open in the Marketplace » lands on the extension asked, in the tab that lists it", async () => {
  listings = [
    listing({ id: "first", installed: runs("0.2.0") }),
    listing({ id: "demo", name: "Demo here" }),
    listing({ id: "demo", name: "Demo there", source: MIRROR, installed: runs("0.2.0") }),
    listing({ id: "other" }),
  ];
  useMarketplaceStore.setState({ listings });
  const landed: Record<string, string[]> = {};
  for (const [id, from] of [["demo", MIRROR], ["demo", "acme/tools"], ["gone", "acme/tools"]]) {
    await open({ initialSelection: { source: from, id } });
    landed[`${id} of ${from}`] = [column()[0], name()];
    cleanup();
  }
  expect(landed).toEqual({
    "demo of https://mirror.example.org/pdo/index.json": ["(Show) [on Installed]‹Installed› [Discover]‹Discover›", "Demo there"],
    "demo of acme/tools": ["(Show) [Installed]‹Installed› [on Discover]‹Discover›", "Demo here"],
    "gone of acme/tools": ["(Show) [Installed]‹Installed› [on Discover]‹Discover›", "First"],
  });
});

it("what a Source refuses is said, and changes nothing", async () => {
  sources = [source({ repo: MIRROR, error: "unreachable" })];
  await open();
  await choice("Marketplace actions", "Manage Sources");
  const no = new Status(500, { error: "no network" });
  for (const route of ["POST /extension-sources/*/refresh", "PUT /extension-sources/*/token", "DELETE /extension-sources/*", "POST /extension-sources"]) daemon.on(route, no);
  await click(button("Read again", "marketplace-sources-drawer"));
  await choice(`${MIRROR} actions`, "Replace the token…");
  await type(dialog()!.querySelectorAll("input")[1], "t0k");
  await click(button("Replace", dialog()!));
  await press("Escape", {}, dialog()!);
  await settle(300);
  await choice(`${MIRROR} actions`, "Remove…");
  await click(button("Remove", dialog()!));
  expect(look(dialog()!)).toEqual([
    "Remove this Source?‹Remove this Source?›",
    "[100%] [<maximize2> Expand] [<x> Close]",
    "<circle-x> Remove failed no network‹no network›",
    "https://mirror.example.org/pdo/index.json‹https://mirror.example.org/pdo/index.json›",
    "No installed extension came from it.",
    "[Cancel] [Retry]",
  ]);
  await press("Escape", {}, dialog()!);
  await settle(300);
  await choice("Marketplace actions", "Add a Source…");
  await type(dialog()!.querySelector("input")!, "acme/tools");
  await click(button("Add", dialog()!));
  expect(toasts()).toEqual([
    "error: <circle-alert> Reading Source failed: no network [<x> Dismiss]",
    "error: <circle-alert> Replacing token failed: no network [<x> Dismiss]",
    "error: <circle-alert> Adding Source failed: no network [<x> Dismiss]",
  ]);
  expect(useSourcesStore.getState().sources).toEqual(sources);
});

it("the badge counts the updates, and counts again when the daemon says the extensions changed", async () => {
  listings = [listing({ id: "demo", installed: runs("0.1.0", { update_available: "0.2.0" }) }), listing({ id: "kept", installed: runs("0.1.0", { update_available: "0.2.0" }) }), listing({ id: "calm", installed: runs("0.2.0") })];
  const Badge = () => <p>{useMarketplaceBadge()}</p>;
  const { container, unmount } = render(<Badge />);
  const counts = [container.textContent];
  await settle();
  counts.push(container.textContent);
  delete listings[0].installed!.update_available;
  act(announceInstalledExtensionsChanged);
  await settle();
  counts.push(container.textContent);
  expect(counts).toEqual(["0", "2", "1"]);
  unmount();
  const asked = daemon.asked(/marketplace/).length;
  announceInstalledExtensionsChanged();
  await settle();
  expect(daemon.asked(/marketplace/).length).toBe(asked);
});
