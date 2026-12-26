/** The pages agents mount: their tabs, a directory or an app in the center, the reading guide, their place on a node. */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { subscribe, useDaemonSocket } from "../run/store/useDaemonSocket";
import { usePages } from "../shared/extensions/deepLink";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { useTabDrag } from "../shared/ui/useTabDrag";
import { registerTransientOverlay } from "../lib/overlays";
import { type FakeDaemon, fakeDaemon, later, settle, Status } from "../test/daemon";
import { seen } from "../test/seen";
import type { ListedPageMount } from "./api/pages";
import GuidePanel from "./components/GuidePanel";
import MountedPageView from "./components/MountedPageView";
import NodePagesSection, { OpenNodePageButton } from "./components/NodePagesSection";
import { PageTabActions, PageTabButtons } from "./components/PageTabs";
import { formatPageLink, guideTarget, parsePageLink } from "./model/mountedPage";
import { useActivePage, useMountedPages } from "./store/mountedPages";
import { useNodePages } from "./store/useNodePages";

const mount = (name: string, more: object = {}) => ({ name, run_id: "r1", node_id: "dev", created_at: "2026-12-01T09:00:00Z", owner: null, project_id: null, guide: null, directory: `/work/${name}`, ...more }) as unknown as ListedPageMount;
const GUIDE = [{ title: "The report", text: "What changed", link: "#totals" }, { title: "Its Run", text: "", link: "#/runs/r1" }, { title: "Another page", text: "", link: "details/one.html?x=1" }];
const report = mount("report", { guide: GUIDE });
const shop = mount("shop", {
  directory: undefined, port: 5150, runner: "aws-2", entry: "https://pdo.example.net/pages/shop/open", origin: "https://shop.pages.example.net/", created_at: "2026-12-01T10:00:00Z",
  guide: [{ title: "Log in", text: "", link: "/login?as=manager" }, { title: "Live line", text: "", link: "#notifs" }],
});
const bare = mount("local-app", { directory: undefined, port: 3000, run_id: null, node_id: null });

let daemon: FakeDaemon;
let mounts: ListedPageMount[];
let copied: string[];
beforeEach(() => {
  mounts = [report, shop, bare];
  copied = [];
  daemon = fakeDaemon({
    "GET /pages": () => mounts,
    "GET /pages/*/answers": { answers: true },
    "GET /settings": { public_url: { effective: "https://pdo.example.net/" } },
  });
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: async (text: string) => void copied.push(text) } });
  localStorage.clear();
  useMountedPages.getState().reset();
  resetToasts();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const followed: unknown[] = [];
/** The workbench as the app lays it out for pages: the strip, the tools of the tab shown, every page kept loaded, the guide. */
function Desk() {
  const tabs = useMountedPages((s) => s.tabs);
  const active = useActivePage();
  const guideOpen = useMountedPages((s) => s.guideOpen);
  const movePage = useMountedPages((s) => s.movePage);
  const drag = useTabDrag((_, name, index) => movePage(name, index));
  return (
    <>
      <div role="tablist"><PageTabButtons drag={drag} /></div>
      <div data-testid="tools">{active && <PageTabActions name={active.name} />}</div>
      {tabs.map((page) => <MountedPageView key={page.name} page={page} shown={page.name === active?.name} />)}
      {active?.guide && guideOpen && <GuidePanel key={active.name} page={active} navigation={{ runName: (id) => (id === "r1" ? "Nightly" : null), openInPdo: (target) => followed.push(target) }} />}
    </>
  );
}
async function desk(...open: ListedPageMount[]) {
  followed.length = 0;
  render(<Desk />);
  for (const page of open) useMountedPages.getState().openPage(page);
  await settle();
}
const press = async (target: Element | string) => {
  fireEvent.click(typeof target === "string" ? screen.getByTestId(target) : target);
  await settle();
};
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const strip = () => seen(screen.getByRole("tablist"), { titles: true });
const tools = () => seen(screen.getByTestId("tools"), { titles: true });
const view = (name: string) => [...document.querySelectorAll<HTMLElement>('[data-testid="mounted-page-view"]')].find((el) => el.dataset.page === name)!;
const frame = (name: string) => view(name).querySelector("iframe")!;
const toasts = () => useToasts.getState().toasts.map((t) => `${t.kind}: ${String(t.message)}`);

it("pages open in tabs beside each other, each kept loaded behind the one shown", async () => {
  await desk(report, shop, bare);
  const kept = frame("report");
  expect([strip(), ["report", "shop", "local-app"].map((name) => [view(name).hidden, frame(name).getAttribute("src"), frame(name).title])]).toEqual([
    [
      "[<book-open> report <x>‹Close›]‹/pages/report/› [<app-window> shop <x>‹Close›]‹https://shop.pages.example.net/ · port 5150 on Runner aws-2› [on <app-window> local-app <x>‹Close›]‹local-app · port 3000 on the daemon's machine›",
    ],
    [[true, "/pages/report/", "report"], [true, "/pages/shop/open", "shop"], [false, "/pages/local-app/open", "local-app"]],
  ]);
  await press("page-tab-report");
  expect([strip()[0], view("report").hidden, view("local-app").hidden, frame("report") === kept, tools()]).toEqual([
    "[on <book-open> report <x>‹Close›]‹/pages/report/› [<app-window> shop <x>‹Close›]‹https://shop.pages.example.net/ · port 5150 on Runner aws-2› [<app-window> local-app <x>‹Close›]‹local-app · port 3000 on the daemon's machine›",
    false,
    true,
    true,
    ["[<link2> Copy link] <external-link>"],
  ]);
  // Its app started again elsewhere since: its tab says where as soon as it is shown.
  mounts = [report, { ...shop, port: 5151, runner: "aws-3" }, bare];
  await press("page-tab-shop");
  expect([strip()[0].match(/shop <x>‹Close›\]‹([^›]*)›/)![1], tools()[0]]).toEqual([
    "https://shop.pages.example.net/ · port 5151 on Runner aws-3",
    "<loader-circle> aws-3 · :5151‹Port 5151 on aws-3› [<rotate-cw> Reload] [<link2> Copy a link] <external-link>",
  ]);
  mounts = [report, shop, bare];
  await press("page-tab-shop");
  // One opened again keeps its place, with what is new of it.
  useMountedPages.getState().openPage(shop);
  await settle();
  const guided = screen.queryByTestId("guide-panel") !== null;
  useMountedPages.getState().openPage({ ...shop, guide: null });
  await settle();
  expect([guided, screen.queryByTestId("guide-panel")]).toEqual([true, null]);
  expect([strip(), seen(view("shop"))]).toEqual([
    [
      "[<book-open> report <x>‹Close›]‹/pages/report/› [on <app-window> shop <x>‹Close›]‹https://shop.pages.example.net/ · port 5150 on Runner aws-2› [<app-window> local-app <x>‹Close›]‹local-app · port 3000 on the daemon's machine›",
    ],
    ["<app-window> Opening shop"],
  ]);
  const drag = (kind: "dragStart" | "dragOver" | "drop", name: string) => fireEvent[kind](screen.getByTestId(`page-tab-${name}`), { dataTransfer: { setData: () => {} } });
  drag("dragStart", "local-app");
  drag("drop", "report");
  expect(strip()).toEqual([
    "[<app-window> local-app <x>‹Close›]‹local-app · port 3000 on the daemon's machine› [<book-open> report <x>‹Close›]‹/pages/report/› [on <app-window> shop <x>‹Close›]‹https://shop.pages.example.net/ · port 5150 on Runner aws-2›",
  ]);
  await press("page-tab-close-local-app");
  expect(view("shop").hidden).toBe(false);
  await press("page-tab-close-shop");
  expect([strip(), tools(), view("report").hidden, useMountedPages.getState().active]).toEqual([["[<book-open> report <x>‹Close›]‹/pages/report/›"], [], true, null]);
});

it("an app runs in a sandbox, tells where it runs and whether it answers, and is asked again only while it shows", async () => {
  await desk(report, shop);
  const asked = () => daemon.asked(/answers/).length;
  expect([frame("shop").getAttribute("sandbox")!.split(" ").sort(), frame("shop").name, seen(view("shop"))]).toEqual([["allow-downloads", "allow-forms", "allow-modals", "allow-popups", "allow-popups-to-escape-sandbox", "allow-same-origin", "allow-scripts"], "pdo-frame-shop", ["<app-window> Opening shop"]]);
  fireEvent.load(frame("shop"));
  const up = [seen(view("shop")), tools(), asked()];
  daemon.on("GET /pages/shop/answers", { answers: false, reason: "connection refused" });
  await settle(9_999);
  const before = asked();
  await settle(1);
  const down = [before, asked(), tools(), screen.getByTestId("port-mount-chip").dataset.state];
  daemon.on("GET /pages/shop/answers", new Status(500));
  await settle(10_000); // the daemon itself does not say: what was known stays
  const unsure = screen.getByTestId("port-mount-chip").dataset.state;
  const slow = later({ answers: true });
  daemon.on("GET /pages/shop/answers", slow.answer);
  await settle(30_000);
  const waiting = asked();
  slow.release();
  await settle();
  const back = screen.getByTestId("port-mount-chip").dataset.state;
  await press("page-tab-report");
  const left = asked();
  await settle(60_000);
  expect([up, down, unsure, waiting, back, asked() - left]).toEqual([
    [[], ["<loader-circle> aws-2 · :5150‹Port 5150 on aws-2› [<rotate-cw> Reload] [<link2> Copy a link] <external-link>"], 1],
    [1, 2, ["<circle-x> aws-2 · :5150‹The app on port 5150 of aws-2 does not answer: connection refused› [<rotate-cw> Reload] [<link2> Copy a link] <external-link>"], "down"],
    "down",
    4,
    "up",
    0,
  ]);
  useMountedPages.getState().openPage(bare);
  await settle();
  const own = tools();
  daemon.on("GET /pages/local-app/answers", { answers: false });
  await settle(10_000);
  expect([own, tools()]).toEqual([
    ["<loader-circle> daemon · :3000‹Port 3000 on the daemon's machine› [<rotate-cw> Reload] [<link2> Copy a link] <external-link>"],
    ["<circle-x> daemon · :3000‹The app on port 3000 of the daemon's machine does not answer: › [<rotate-cw> Reload] [<link2> Copy a link] <external-link>"],
  ]);
  // Reloaded, though no guide ever moved it.
  const old = frame("local-app");
  await press(button("Reload"));
  expect(frame("local-app")).not.toBe(old);
});

it("the reading guide moves the page, or leads into the product; Reload comes back where it led", async () => {
  await desk(shop, report);
  expect(seen(screen.getByTestId("guide-panel"), { titles: true })).toEqual([
    "<book-open> Reading guide 3 [<panel-right-close> Fold the guide]",
    "<bot> dev Nightly‹Mounted by the agent of node dev of « Nightly »›",
    "1",
    "The report What changed [<hash> #totals]‹Show in the page: #totals›",
    "2",
    "Its Run [<external-link> Run · Nightly]‹Open: #/runs/r1›",
    "3",
    "Another page [<hash> details/one.html?x=1]‹Show in the page: details/one.html?x=1›",
  ]);
  // The page's own document: an anchor it has is scrolled to, another one goes in its address.
  const inside = document.implementation.createHTMLDocument();
  const hashes: string[] = [];
  const place = { set hash(to: string) { hashes.push(to); } };
  Object.defineProperties(frame("report"), { contentDocument: { value: inside }, contentWindow: { value: { location: place } } });
  inside.body.innerHTML = '<h2 id="totals">Totals</h2><a name="old way">Old</a>';
  const scrolled: string[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { scrolled.push(this.textContent!); };
  try {
    await press("guide-link-0");
    const { goInPage } = useMountedPages.getState();
    for (const link of ["#old%20way", "#%E0%A4%A", "#none"]) goInPage("report", link);
    await settle();
  } finally {
    delete (Element.prototype as Partial<Element>).scrollIntoView;
  }
  await press("guide-link-1");
  const current = [...document.querySelectorAll("[data-current]")].map((el) => el.getAttribute("data-testid"));
  await press("guide-link-2");
  expect([scrolled, hashes, current, followed, frame("report").getAttribute("src")]).toEqual([["Totals", "Old"], ["#%E0%A4%A", "#none"], ["guide-entry-1"], [{ kind: "run", runId: "r1" }], "/pages/report/details/one.html?x=1"]);

  // A tab closed, then opened again: the page starts at its beginning, and its guide still moves it.
  await press("page-tab-close-report");
  useMountedPages.getState().openPage(report);
  await settle();
  const again = [frame("report").getAttribute("src")];
  await press("guide-link-2");
  expect([...again, frame("report").getAttribute("src")]).toEqual(["/pages/report/", "/pages/report/details/one.html?x=1"]);
  await press("page-tab-shop");
  fireEvent.load(frame("shop"));
  const went = [];
  for (const link of ["guide-link-1", "guide-link-0", "guide-link-1"]) {
    await press(link);
    went.push(frame("shop").getAttribute("src"));
  }
  const old = frame("shop");
  await press(button("Reload"));
  expect([went, frame("shop") === old, frame("shop").getAttribute("src"), seen(view("shop"))]).toEqual([
    ["https://shop.pages.example.net/#notifs", "https://shop.pages.example.net/login?as=manager", "https://shop.pages.example.net/login?as=manager#notifs"],
    false,
    "https://shop.pages.example.net/login?as=manager#notifs",
    ["<app-window> Opening shop"],
  ]);
  // Whatever a guide's link says, it leads into the app.
  const inApp = [];
  for (const link of ["orders?id=3", "//evil.example/x", "https://evil.example/y#z"]) {
    useMountedPages.getState().goInPage("shop", link);
    await settle();
    inApp.push(frame("shop").getAttribute("src"));
  }
  expect(inApp).toEqual(["https://shop.pages.example.net/orders?id=3", "https://shop.pages.example.net/x", "https://shop.pages.example.net/y#z"]);
  // An app reached through the product's own address, folded guide, a page without one.
  useMountedPages.getState().openPage(bare);
  await settle();
  useMountedPages.getState().goInPage("local-app", "/a?b=1#c");
  await settle();
  expect([frame("local-app").getAttribute("src"), screen.queryByTestId("guide-panel")]).toEqual(["/pages/local-app/open?to=%2Fa%3Fb%3D1%23c", null]);
  await press("page-tab-report");
  await press("guide-fold");
  const folded = [seen(view("report"), { titles: true }), screen.queryByTestId("guide-panel"), localStorage.getItem("pdo.pages.guide")];
  // Folded for the next pages too, after a reload.
  useMountedPages.getState().reset();
  await settle();
  useMountedPages.getState().openPage(report);
  await settle();
  expect(screen.queryByTestId("guide-panel")).toBeNull();
  await press(view("report").querySelector("button")!);
  expect([folded, screen.queryByTestId("guide-panel") !== null, localStorage.getItem("pdo.pages.guide")]).toEqual([[["‹report›", "[<book-open> Guide · 3]‹Show the reading guide›"], null, "closed"], true, "open"]);
});

it("a link of a guide is read for what it names, and a page's own address however it is written", () => {
  const links = ["#/runs/r%201", "#/runs/r1/", "#/runs/r1/nodes/dev", "#/runs/r1/nodes/dev/iter/3", "#/runs/r1/nodes/dev/iter/0", "#/runs/r1/nodes/dev/artifacts/report", "/runs/r1/review?file=src%2Fa.ts", "/runs/r1/review", "#/ext/demo/topbar/end", "#a%20b", "#%E0", "sub/page.html"];
  expect(Object.fromEntries(links.map((link) => [link, guideTarget(link)]))).toEqual({
    "#/runs/r%201": { kind: "run", runId: "r 1" },
    "#/runs/r1/": { kind: "run", runId: "r1" },
    "#/runs/r1/nodes/dev": { kind: "node", runId: "r1", nodeId: "dev", iter: null },
    "#/runs/r1/nodes/dev/iter/3": { kind: "node", runId: "r1", nodeId: "dev", iter: 3 },
    "#/runs/r1/nodes/dev/iter/0": { kind: "node", runId: "r1", nodeId: "dev", iter: null },
    "#/runs/r1/nodes/dev/artifacts/report": { kind: "artifact", runId: "r1", nodeId: "dev", port: "report" },
    "/runs/r1/review?file=src%2Fa.ts": { kind: "review", runId: "r1", file: "src/a.ts", href: "/runs/r1/review?file=src%2Fa.ts" },
    "/runs/r1/review": { kind: "review", runId: "r1", file: null, href: "/runs/r1/review" },
    "#/ext/demo/topbar/end": { kind: "extension", href: "#/ext/demo/topbar/end" },
    "#a%20b": { kind: "anchor", anchor: "a b" },
    "#%E0": { kind: "anchor", anchor: "%E0" },
    "sub/page.html": { kind: "path", path: "sub/page.html" },
  });
  const shownAs = links.map((link, i) => ({ title: `${i}`, text: "", link }));
  render(<GuidePanel page={mount("x", { guide: shownAs, node_id: null, run_id: "r2" })} navigation={{ runName: (id) => (id === "r1" ? "Nightly" : null), openInPdo: () => {} }} />);
  const by = [screen.getByTestId("guide-panel").children[1]];
  render(<GuidePanel page={mount("y", { guide: null, node_id: null, run_id: null })} navigation={{ runName: () => null, openInPdo: () => {} }} />);
  by.push(screen.getAllByTestId("guide-panel")[1].children[1]);
  expect(by.map((el) => seen(el, { titles: true }))).toEqual([["<bot> r2‹Mounted by the agent of « r2 »›"], ["Mounted by hand"]]);
  expect(links.map((_, i) => screen.getByTestId(`guide-link-${i}`).textContent)).toEqual([
    "Run · r 1",
    "Run · Nightly",
    "Run · Nightly › dev",
    "Run · Nightly › dev",
    "Run · Nightly › dev",
    "Artifact · dev › report",
    "Review · src/a.ts",
    "Review · Nightly",
    "Page · demo/topbar/end",
    "#a b",
    "#%E0",
    "sub/page.html",
  ]);
  expect(["#/pages/report", "https://pdo.example.net/#/pages/report/", "#/pages/Report", "#/pages/", "#/pages/a/b", "#/runs/r1", `#/pages/${"a".repeat(65)}`].map(parsePageLink)).toEqual(["report", "report", null, null, null, null, null]);
  expect(formatPageLink("report")).toBe("#/pages/report");
});

it("its link is copied under the public address, with its guide or the app alone, or says why it cannot", async () => {
  await desk(shop, report);
  await press("page-copy-link");
  const done = tools()[0];
  await settle(1500);
  await press("page-tab-shop");
  const entries = [];
  for (const i of [0, 1]) {
    await press("page-copy-link");
    const entry = screen.getAllByRole("menuitem")[i];
    entries.push(entry.textContent);
    await press(entry);
    entries.push(tools()[0]);
    await settle(1500);
  }
  expect([done, tools(), entries, copied, toasts()]).toEqual([
    "[<check> Copied] <external-link>",
    ["<loader-circle> aws-2 · :5150‹Port 5150 on aws-2› [<rotate-cw> Reload] [<link2> Copy a link] <external-link>"],
    [
      "Link to this tab, with the guide",
      "<loader-circle> aws-2 · :5150‹Port 5150 on aws-2› [<rotate-cw> Reload] [<check> Copied] <external-link>",
      "Link to the app alone",
      "<loader-circle> aws-2 · :5150‹Port 5150 on aws-2› [<rotate-cw> Reload] [<check> Copied] <external-link>",
    ],
    ["https://pdo.example.net/#/pages/report", "https://pdo.example.net/#/pages/shop", "https://pdo.example.net/pages/shop/open"],
    [],
  ]);
  cleanup();
  const said = [];
  for (const settings of [{ public_url: { effective: null } }, new Status(500)]) {
    daemon.on("GET /settings", settings);
    resetToasts();
    await desk(report);
    await press("page-copy-link");
    said.push(toasts());
    cleanup();
  }
  daemon.on("GET /settings", { public_url: { effective: "https://pdo.example.net" } });
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: () => Promise.reject(new Error("denied")) } });
  document.execCommand = () => false;
  resetToasts();
  await desk(report);
  await press("page-copy-link");
  delete (document as Partial<Document>).execCommand;
  expect([said, toasts(), copied.length]).toEqual([
    [["error: The link could not be copied: the instance's Public URL could not be read."], ["error: The link could not be copied: the instance's Public URL could not be read."]],
    ["error: The link could not be copied: the browser refused the clipboard."],
    3,
  ]);
});

it("an app opens alone in a browser tab of its own, that the next press brings back", async () => {
  const name = `app-${Math.floor(performance.now() * 1000)}`; // the page remembers the tabs it opened
  const tab = { closed: false, opener: "us" as unknown, focus: vi.fn(), location: { href: "" } };
  const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
  await desk(mount(name, { directory: undefined, port: 3000 }));
  const link = () => screen.getByTestId("page-open-alone");
  /** `false`: the browser does not follow the link by itself. */
  const click = (init: object = {}) => fireEvent.click(link(), init);
  const first = [click(), tab.opener, tab.location.href.replace(name, "NAME"), open.mock.calls[0][0], open.mock.calls.length, tab.focus.mock.calls.length];
  const second = [click(), open.mock.calls.length, tab.focus.mock.calls.length];
  tab.closed = true;
  const third = [click(), open.mock.calls.length];
  const own = ["ctrlKey", "metaKey", "shiftKey", "altKey"].map((held) => click({ [held]: true }));
  tab.closed = true;
  open.mockReturnValue(null); // the browser refuses: the link itself is followed
  expect([first, second, third, own, click(), link().getAttribute("target")!.replace(name, "NAME"), link().getAttribute("href")!.replace(name, "NAME"), link().getAttribute("rel")]).toEqual([[false, null, "/pages/NAME/open", "", 1, 0], [false, 1, 1], [false, 2], [true, true, true, true], true, "pdo-page-NAME", "/pages/NAME/open", "noopener"]);
  Object.defineProperty(tab, "location", { get: () => { throw new Error("another origin"); } });
  open.mockReturnValue(tab as unknown as Window);
  expect(click()).toBe(true);
  useMountedPages.getState().openPage(report);
  await settle();
  expect([link().getAttribute("href"), link().getAttribute("target"), link().getAttribute("rel"), link().getAttribute("aria-label")]).toEqual(["/pages/report/", "_blank", "noreferrer", "Open page alone"]);
});

it("a page unmounted since says so in its tab, once, and is closed from there; mounted again, it comes back", async () => {
  await desk(shop, report);
  mounts = [shop];
  daemon.on("GET /pages/shop/answers", new Status(404));
  const gone = [];
  await press("page-tab-report");
  gone.push([seen(view("report")), tools(), toasts()]);
  await press("page-tab-shop"); // the app says it itself, by its probe
  gone.push([seen(view("shop")), tools(), toasts().length]);
  await press("page-tab-report");
  gone.push(toasts().length);
  await press(button("Close the tab"));
  expect([gone, strip()]).toEqual([
    [[["<unplug> report is no longer mounted [Close the tab]"], [], ["error: Page “report” is no longer mounted."]], [["<unplug> shop is no longer mounted [Close the tab]"], [], 2], 2],
    ["[<app-window> shop <x>‹Close›]‹https://shop.pages.example.net/ · port 5150 on Runner aws-2›"],
  ]);
  daemon.on("GET /pages/shop/answers", { answers: true });
  useMountedPages.getState().openPage(shop);
  await settle();
  const again = view("shop").querySelector("iframe") !== null;
  // The list cannot be read, or the tab was left meanwhile: nothing is said.
  resetToasts();
  daemon.on("GET /pages", new Status(500));
  await press("page-tab-shop");
  const slow = later([]);
  daemon.on("GET /pages", slow.answer);
  useMountedPages.getState().openPage(report);
  await settle();
  await press("page-tab-shop");
  await press("page-tab-report");
  daemon.on("GET /pages", () => mounts);
  useMountedPages.getState().showPage(null);
  slow.release();
  await settle();
  expect([again, toasts()]).toEqual([true, []]);
});

it("a node lists the pages its agent mounted, the newest first, read again when it mounts one, and opens them in the center", async () => {
  const Stream = () => (useDaemonSocket(), null);
  function Node({ run = "r1" }: { run?: string }) {
    const pages = useNodePages(run, "dev");
    return <><Stream /><section aria-label="node"><NodePagesSection pages={pages} />{pages[0] && <OpenNodePageButton page={pages[0]} />}</section><Desk /></>;
  }
  mounts = [mount("other-node", { node_id: "qa" }), mount("other-run", { run_id: "r2" }), report, shop, mount("twin", { created_at: "2026-12-01T09:00:00Z" })];
  vi.setSystemTime(new Date("2026-12-01T12:00:00Z"));
  const { rerender } = render(<Node />);
  await settle();
  const node = () => seen(screen.getByRole("region", { name: "node" }), { titles: true, roles: true });
  const listed = node();
  const links = screen.getAllByTestId("node-page-open-alone").map((el) => [el.getAttribute("href"), el.getAttribute("target"), el.getAttribute("aria-label")]);
  expect([listed, links]).toEqual([
    [
      "[open <chevron-down> Pages 3]",
      "<app-window> [shop =Open shop in PDO] mounted 2 h ago <external-link> [<arrow-right> Open shop in PDO]",
      "<app-window> [report =Open report in PDO] mounted 3 h ago <external-link> [<arrow-right> Open report in PDO]",
      "<app-window> [twin =Open twin in PDO] mounted 3 h ago <external-link> [<arrow-right> Open twin in PDO]",
      "[<app-window> Open shop]‹Open shop in PDO›",
    ],
    [["/pages/shop/open", "pdo-page-shop", "Open shop alone"], ["/pages/report/", "_blank", "Open report alone"], ["/pages/twin/", "_blank", "Open twin alone"]],
  ]);
  const read = () => daemon.asked(/^GET .pages$/).length;
  const reads = [read()];
  const heard: string[] = [];
  const hush = subscribe((message) => heard.push(message.type));
  const event = (run_id: string, kind: string, command?: string) => ({ type: "event", event: { run_id, kind, payload: command === undefined ? null : { command } } });
  for (const message of [event("r1", "command_issued", "page_mount.create"), event("r1", "run_archived"), { type: "resync" }, event("r2", "command_issued", "page_mount.create"), event("r1", "command_issued", "artifact.write"), event("r1", "node_done"), { type: "event" }, { type: "heartbeat" }]) {
    await daemon.emit(message);
    await settle(2_000);
    reads.push(read());
  }
  hush();
  expect(heard).toEqual(["event", "event", "resync", "event", "event", "event", "event"]); // it keeps none of them from the rest of the page
  mounts = mounts.filter((page) => page !== shop);
  await daemon.emit(event("r1", "command_issued", "page_mount.delete"));
  await settle(2_000);
  const fewer = screen.getAllByTestId("node-page-row").map((el) => el.dataset.page);
  daemon.on("GET /pages", new Status(500));
  await daemon.emit({ type: "resync" });
  await settle(2_000);
  expect([reads, fewer, screen.getAllByTestId("node-page-row").length]).toEqual([[1, 2, 3, 4, 4, 4, 4, 4, 4], ["report", "twin"], 2]);

  daemon.on("GET /pages", () => mounts);
  const overlay = vi.fn();
  const unregister = registerTransientOverlay(overlay);
  usePages.setState({ open: { key: "x" } as never });
  await press(screen.getAllByTestId("node-page-mounted")[0]); // anywhere on its row
  const opened = [strip(), usePages.getState().open, overlay.mock.calls.length];
  unregister();
  await press(screen.getAllByRole("button", { name: /^Open twin in / })[1]); // the arrow at the end of its row
  expect(strip()[0]).toContain("[on <book-open> twin");
  expect(screen.getByTestId("awaiting-open-page")).toHaveClass("ri-banner__page"); // its name is cut in a narrow panel, not the banner
  await press("awaiting-open-page");
  mounts = mounts.filter((page) => page !== report);
  await press("awaiting-open-page");
  // Closed before the list is read again: nothing to say of it.
  const slow = later([]);
  daemon.on("GET /pages", slow.answer);
  await press(screen.getAllByRole("button", { name: /^Open twin in / })[0]);
  await press("page-tab-close-twin");
  slow.release();
  await settle();
  daemon.on("GET /pages", () => mounts);
  expect([opened, strip(), toasts()]).toEqual([[["[on <book-open> report <x>‹Close›]‹/pages/report/›"], null, 1], ["[<book-open> report <x>‹Close›]‹/pages/report/›"], ["error: Page “report” is no longer mounted."]]);
  rerender(<Node run="r3" />);
  await settle();
  expect(screen.queryByTestId("node-pages-section")).toBeNull();
  // Nobody listens for the first Run any more.
  const before = read();
  await daemon.emit(event("r1", "run_archived"));
  await settle(2_000);
  expect(read()).toBe(before);
});
