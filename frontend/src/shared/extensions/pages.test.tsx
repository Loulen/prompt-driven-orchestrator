/** The full-window pages of the extensions: their addresses, their header, and what a page asks before it closes (ADR-0081). */
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Star } from "lucide-react";
import { useEffect } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import { registerTransientOverlay } from "../../lib/overlays";
import { resetToasts, useToasts } from "../ui/toast";
import { isLeaving, releaseCloseGuard, requestLeave, resetCloseGuards, setCloseGuard } from "./closeGuard";
import type { PageProps } from "./contract";
import { followDeepLink, openPage, resetPages } from "./deepLink";
import ExtensionContextProvider from "./ExtensionContextProvider";
import ExtensionNavigation from "./ExtensionNavigation";
import ExtensionPageHost from "./ExtensionPageHost";
import ExtensionTopbarEnd from "./ExtensionTopbarEnd";
import { resetExtensions } from "./store";

let guard: (() => boolean | Promise<boolean>) | null;
/** Shows what it is given, and offers what its shell does. */
function Board({ extension, context, navigate, shell }: PageProps) {
  const { path, run, project, location } = context;
  useEffect(() => {
    shell.setBreadcrumb(path ? path.split("/") : []);
    if (path === "alpha") shell.setTitle("Alpha", Star);
    if (path === "beta") shell.setTitle("Beta", "/ext/demo/beta.svg");
    if (path === "gamma") shell.setTitle("Gamma");
    shell.setActions(path === "alpha" ? <button>Share</button> : null);
  }, [shell, path]);
  useEffect(() => shell.setCloseGuard(guard), [shell]);
  return (
    <section>
      <p>{`${extension.name}, ${location}: ${run?.id ?? "no Run"} in ${project?.name ?? "no Project"}, at ${path || "its first screen"}`}</p>
      {["/alpha", "beta", "gamma", "a/b"].map((to) => <button key={to} onClick={() => navigate(to)}>{to}</button>)}
      <button onClick={() => shell.setTitle(null)}>untitled</button>
      <button onClick={() => shell.setCloseGuard(null)}>saved</button>
      <button onClick={() => shell.close()}>save and close</button>
    </section>
  );
}
const Plain = ({ context }: PageProps) => <p>{`plain, at ${context.path || "its first screen"}`}</p>;

let daemon: ReturnType<typeof fakeDaemon>;
beforeEach(() => {
  guard = null;
  daemon = fakeDaemon();
  serveExtensions(
    daemon,
    [
      anExtension("demo", [
        at("topbar/end", "panel", "inbox"), at("topbar/end", "page", "board", { label: "Board", component: "Board" }), at("topbar/end", "page", "plain", { label: "Plain", component: "Plain" }),
        at("topbar/start", "page", "home", { label: "Home", component: "Board" }), at("topbar/start", "page", "lazy", { label: "Lazy", component: "Plain" }),
      ]),
      anExtension("other", [at("topbar/start", "page", "theirs", { label: "Theirs", component: "Plain" })]),
      anExtension("old", [at("topbar/end", "page", "p")], { react_major: 1 }),
    ],
    { demo: { inbox: () => <p>the inbox</p>, Board, Plain }, other: { Plain } },
  );
});
afterEach(() => {
  cleanup();
  resetExtensions();
  resetPages();
  resetCloseGuards();
  resetToasts();
  window.history.replaceState(null, "", "/");
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const RUNS = [{ run_id: "r1", project_id: "p1" }, { run_id: "r2" }];
const app = (run: string | null) => (
  <ExtensionContextProvider selectedRun={run ? ({ run_id: run, pipeline_name: "ship", status: "running" } as never) : null} runs={RUNS as never} projects={[{ id: "p1", name: "PDO", members: [] } as never]}>
    <ExtensionNavigation />
    <ExtensionTopbarEnd />
    <ExtensionPageHost />
  </ExtensionContextProvider>
);
async function open(address = "/", run: string | null = "r1") {
  window.history.replaceState(null, "", address);
  const view = render(app(run));
  await settle();
  return view;
}
/** The page in place, header (its icon without a drawing is a letter) and body, without the buttons of `Board`; the address; the errors said. */
function shown() {
  const page = screen.queryByTestId("extension-page");
  const lines = page ? seen(page).filter((line) => !line.startsWith("[/alpha]")) : null;
  return [lines, window.location.search + window.location.hash, ...useToasts.getState().toasts.map((t) => `${t.kind}: ${String(t.message)}`)];
}
const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const escape = () => fireEvent.keyDown(window, { key: "Escape" });
/** The browser's own way: « Back », or an address typed. */
const browse = (address: string) =>
  act(() => {
    window.history.replaceState(null, "", address);
    window.dispatchEvent(new PopStateEvent("popstate"));
  });
async function walk(steps: [() => unknown, unknown][]) {
  const got: unknown[] = [];
  for (const [gesture] of steps) {
    gesture();
    await settle();
    got.push(shown());
  }
  expect(got).toEqual(steps.map(([, after]) => after));
}

it("a page opens from its icon, follows its own path and the Run on screen, and leaves the address clean", async () => {
  const view = await open();
  await walk([
    [() => {}, [null, ""]],
    [() => click("Board"), [["BBoard", "[<x> Close Board]", "Demo, topbar/end: r1 in PDO, at its first screen"], "#/ext/demo/topbar/end"]],
    [() => view.rerender(app("r2")), [["BBoard", "[<x> Close Board]", "Demo, topbar/end: r2 in no Project, at its first screen"], "#/ext/demo/topbar/end"]],
    [() => view.rerender(app(null)), [["BBoard", "[<x> Close Board]", "Demo, topbar/end: no Run in no Project, at its first screen"], "#/ext/demo/topbar/end"]],
    [() => click("/alpha"), [["<star>Alpha", "alpha", "[Share]", "[<x> Close Alpha]", "Demo, topbar/end: no Run in no Project, at alpha"], "#/ext/demo/topbar/end/alpha"]],
    [() => click("beta"), [["BBeta", "beta", "[<x> Close Beta]", "Demo, topbar/end: no Run in no Project, at beta"], "#/ext/demo/topbar/end/beta"]],
    [() => click("gamma"), [["GGamma", "gamma", "[<x> Close Gamma]", "Demo, topbar/end: no Run in no Project, at gamma"], "#/ext/demo/topbar/end/gamma"]],
    // A screen that gives no title is named by the page, not by the screen before it.
    [() => click("a/b"), [["BBoard", "a <chevron-right> b", "[<x> Close Board]", "Demo, topbar/end: no Run in no Project, at a/b"], "#/ext/demo/topbar/end/a/b"]],
    [() => click("gamma"), [["GGamma", "gamma", "[<x> Close Gamma]", "Demo, topbar/end: no Run in no Project, at gamma"], "#/ext/demo/topbar/end/gamma"]],
    [() => click("untitled"), [["BBoard", "gamma", "[<x> Close Board]", "Demo, topbar/end: no Run in no Project, at gamma"], "#/ext/demo/topbar/end/gamma"]],
    [() => click("Plain"), [["PPlain", "[<x> Close Plain]", "plain, at its first screen"], "#/ext/demo/topbar/end"]],
    [() => click("Plain"), [null, ""]],
    [() => click("Board"), [["BBoard", "[<x> Close Board]", "Demo, topbar/end: no Run in no Project, at its first screen"], "#/ext/demo/topbar/end"]],
    [escape, [null, ""]],
  ]);
});

it("the pages at the start of the bar share one window, with a rail between them", async () => {
  await open("/?x=1");
  await walk([
    [() => click("Home"), [["Home", "[<x> Close Home]", "[on Home] [Lazy] [Theirs]", "Demo, topbar/start: r1 in PDO, at its first screen"], "?x=1#/ext/demo/topbar/start"]],
    [() => click("/alpha"), [["<star>Alpha", "alpha", "[Share]", "[<x> Close Alpha]", "[on Home] [Lazy] [Theirs]", "Demo, topbar/start: r1 in PDO, at alpha"], "?x=1#/ext/demo/topbar/start/alpha"]],
    [() => fireEvent.click(screen.getByRole("tab", { name: "Theirs" })), [["Theirs", "[<x> Close Theirs]", "[Home] [Lazy] [on Theirs]", "plain, at its first screen"], "?x=1#/ext/other/topbar/start"]],
    [() => fireEvent.keyDown(screen.getByRole("tablist"), { key: "ArrowUp" }), [["Lazy", "[<x> Close Lazy]", "[Home] [on Lazy] [Theirs]", "plain, at its first screen"], "?x=1#/ext/demo/topbar/start"]],
    [() => click("Close Lazy"), [null, "?x=1"]],
  ]);
});

it("an address opens its page, « Back » closes it, and one that opens nothing says why and is forgotten", async () => {
  const overlay = vi.fn();
  await open("/?x=1#/ext/demo/topbar/end/note/n-12");
  const unregister = registerTransientOverlay(overlay);
  const alpha = ["<star>Alpha", "alpha", "[Share]", "[<x> Close Alpha]", "[on Home] [Lazy] [Theirs]", "Demo, topbar/start: r1 in PDO, at alpha"];
  await walk([
    [() => {}, [["BBoard", "note <chevron-right> n-12", "[<x> Close Board]", "Demo, topbar/end: r1 in PDO, at note/n-12"], "?x=1#/ext/demo/topbar/end/note/n-12"]],
    [() => followDeepLink("#/ext/demo/topbar/start/alpha"), [alpha, "?x=1#/ext/demo/topbar/start/alpha"]],
    [() => browse("#/ext/demo/topbar/start/beta"), [["BBeta", "beta", "[<x> Close Beta]", "[on Home] [Lazy] [Theirs]", "Demo, topbar/start: r1 in PDO, at beta"], "?x=1#/ext/demo/topbar/start/beta"]],
    [() => browse("#/ext/demo/topbar/start/alpha"), [alpha, "?x=1#/ext/demo/topbar/start/alpha"]],
    [() => followDeepLink("#/ext/audit/journal"), [alpha, "?x=1#/ext/demo/topbar/start/alpha", "error: Extension “audit” is not installed: this link can't be opened."]],
    [() => (resetToasts(), followDeepLink("#/ext/old/topbar/end")), [alpha, "?x=1#/ext/demo/topbar/start/alpha", "error: The interface of the extension Old is not loaded: this link can't be opened."]],
    [() => (resetToasts(), browse("#/runs/r1")), [alpha, "?x=1#/runs/r1"]],
    [() => browse("#/pipelines/ship"), [alpha, "?x=1#/pipelines/ship"]],
    [() => browse("#/ext/demo/stats/tab"), [alpha, "?x=1#/ext/demo/stats/tab"]],
    [() => browse("/"), [null, ""]],
    [() => followDeepLink("#/ext/demo/settings/page"), [null, "", "error: The extension Demo has no page for this link: it can't be opened."]],
    [() => (resetToasts(), openPage({ key: "demo:inbox", extension: "demo", location: "topbar/end", path: "" })), [null, "#/ext/demo/topbar/end"]], // a panel is no page
  ]);
  expect(overlay).toHaveBeenCalledTimes(3); // at each page it opens
  unregister();
});

/** What a guard was asked, and what it answers. */
function asks(answer: () => boolean | Promise<boolean>) {
  const asked = vi.fn(answer);
  guard = asked;
  return asked;
}
const pageNow = () => (shown()[0] as string[] | null)?.find((line) => /, at /.test(line))?.replace(/.*, /, "") ?? "closed";

it("a page that has something to lose is asked at each way out, and « true » lets it go", async () => {
  let answer = false;
  const asked = asks(() => answer);
  await open("/#/ext/demo/topbar/start");
  const ways: Record<string, () => unknown> = {
    "✕": () => click("Close Home"),
    Escape: escape,
    "its own entry": () => click("Home"),
    "another page of the bar": () => click("Board"),
    "a page of the rail": () => fireEvent.click(screen.getByRole("tab", { name: "Lazy" })),
  };
  const said: unknown[] = [];
  for (const [way, gesture] of Object.entries(ways)) {
    asked.mockClear();
    gesture();
    await settle();
    said.push([way, asked.mock.calls.length, pageNow()]);
  }
  expect(said).toEqual(Object.keys(ways).map((way) => [way, 1, "at its first screen"]));
  asked.mockClear();
  click("a/b"); // its own screens are no way out
  await settle();
  expect([asked.mock.calls.length, pageNow()]).toEqual([0, "at a/b"]);
  answer = true;
  click("Close Home");
  expect([asked.mock.calls.length, pageNow()]).toEqual([1, "closed"]);
});

it("a page that takes its time to answer keeps one way out waiting, and « Back » forgets it", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  let settleGuard: { yes: (v: boolean) => void; no: (e: Error) => void };
  let throws = false;
  let mute = false;
  const asked = asks(() => {
    if (mute) return undefined as never;
    if (throws) throw new Error("boom");
    return new Promise<boolean>((yes, no) => (settleGuard = { yes, no }));
  });
  const reopen = async () => {
    browse("/#/ext/demo/topbar/end");
    await settle();
    asked.mockClear();
  };
  const story: unknown[] = [];
  const tell = async (what: string) => (await settle(), story.push([what, asked.mock.calls.length, pageNow()]));
  await open();
  await reopen();
  click("Close Board");
  click("Close Board");
  await tell("asked once for two clicks, still there");
  settleGuard!.yes(false);
  await tell("no: it stays");
  click("Close Board");
  await tell("and is asked again");
  settleGuard!.yes(true);
  await tell("yes: it closes");
  await reopen();
  click("Close Board");
  settleGuard!.no(new Error("boom"));
  await tell("a guard that fails lets it close");
  await reopen();
  click("Close Board");
  followDeepLink("#/ext/demo/topbar/start/a");
  await tell("a link takes it away meanwhile");
  settleGuard!.yes(true);
  await tell("the late answer closes nothing");
  throws = true;
  await reopen();
  click("Close Board");
  await tell("a guard that throws lets it close");
  mute = true;
  await reopen();
  click("Close Board");
  await tell("a guard that says nothing lets it close");
  expect(story).toEqual([
    ["asked once for two clicks, still there", 1, "at its first screen"],
    ["no: it stays", 1, "at its first screen"],
    ["and is asked again", 2, "at its first screen"],
    ["yes: it closes", 2, "closed"],
    ["a guard that fails lets it close", 1, "closed"],
    ["a link takes it away meanwhile", 1, "at a"],
    ["the late answer closes nothing", 1, "at a"],
    ["a guard that throws lets it close", 1, "closed"],
    ["a guard that says nothing lets it close", 1, "closed"],
  ]);
  expect(error.mock.calls.filter(([said]) => /close guard/.test(said))).toHaveLength(2);
});

it("a page that saved leaves without a question, by its own button or once it took its guard back", async () => {
  const asked = asks(() => false);
  await open("/#/ext/demo/topbar/end");
  click("save and close");
  const first = [pageNow(), asked.mock.calls.length];
  click("Board");
  await settle();
  click("saved");
  click("Close Board");
  expect([first, [pageNow(), asked.mock.calls.length]]).toEqual([["closed", 0], ["closed", 0]]);
});

it("the bar and the Settings each have their own guard, that only the page that set it takes back", async () => {
  const [first, second] = [{}, {}];
  const left: string[] = [];
  const leave = (slot: "topbar" | "settings", as: string) => requestLeave(slot, () => left.push(as), () => left.push(`${as} kept`));
  setCloseGuard("settings", first, () => false);
  leave("topbar", "bar");
  leave("settings", "settings");
  setCloseGuard("settings", second, () => false);
  releaseCloseGuard("settings", first); // it unmounts after the next one came
  leave("settings", "settings, next page");
  let answer: (value: boolean) => void = () => {};
  setCloseGuard("settings", second, () => new Promise((resolve) => (answer = resolve)));
  leave("settings", "asked");
  setCloseGuard("settings", second, null); // it takes its guard back, its answer is still due
  const waiting = [isLeaving("settings"), isLeaving("topbar")];
  answer(true);
  await settle();
  leave("settings", "free");
  expect([left, waiting, isLeaving("settings")]).toEqual([["bar", "settings kept", "settings, next page kept", "asked", "free"], [true, false], false]);
});
