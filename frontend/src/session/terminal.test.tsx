import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ITheme } from "@xterm/xterm";
import type { ComponentProps } from "react";
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { setTheme } from "../hooks/useTheme";
import { DEFAULT_UI_SCALE, setUiScale } from "../lib/uiScale";
import Toaster from "../shared/ui/Toaster";
import { resetToasts } from "../shared/ui/toast";
import { fakeDaemon, later, refused, settle, Status, type FakeDaemon } from "../test/daemon";
import frames from "../test/fixtures/b771-pty-frames.json";
import { hint } from "../test/hands";
import { seen } from "../test/seen";
import { gridOf, hands, layTerminalsOut, rowsOf, paste } from "../test/terminals";
import SessionTools from "./components/SessionTools";
import TmuxTerminal from "./components/TmuxTerminal";
import { armTerminalFocusOnMouse } from "./model/terminalFocusIntent";
import { requestTakeControl } from "./model/terminalRole";

const S = "pdo-r1-impl-iter-1";
const PANE = "GET /runs/r1/nodes/impl/pane";
const paneSource = { runId: "r1", nodeId: "impl", iter: 1 };

let daemon: FakeDaemon;
let terms: ReturnType<typeof layTerminalsOut>;
let copied: string[];

beforeEach(() => {
  localStorage.setItem("pdo.poste", "poste-A");
  daemon = fakeDaemon();
  terms = layTerminalsOut();
  copied = [];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text: string) => void copied.push(text) }, configurable: true });
});
afterEach(() => {
  cleanup();
  expect(daemon.unknown).toEqual([]);
  resetToasts();
  localStorage.clear();
  delete (navigator as { clipboard?: unknown }).clipboard;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

type Props = Partial<ComponentProps<typeof TmuxTerminal>>;
const ui = (props: Props) => (
  <>
    <TmuxTerminal session={S} status="running" {...props} />
    <Toaster />
  </>
);
/** Twice: what an answer changes on screen has work of its own (the pane read, then written). */
const settled = async () => (await settle(20), settle(20));
/** Show a terminal, and let it attach. */
async function open(props: Props = {}) {
  const view = render(ui(props));
  await settled();
  return { ...view, change: async (next: Props) => (view.rerender(ui(next)), settled()) };
}
const pty = (session = S) => daemon.socket(`/sessions/${session}/pty`);
const print = async (text: string) => (pty().print(text), settle(20));
const say = async (frame: string | object) => (pty().say(frame), settle(20));
const role = (role: string, more = {}) => say({ type: "role", role, ...more });
const sized = (cols: number, rows: number) => `{"type":"resize","cols":${cols},"rows":${rows}}`;
/** Everything on screen but the terminal's own cells: the bar, what covers the pane, the toasts. */
function look(titles = false) {
  const copy = document.body.cloneNode(true) as HTMLElement;
  for (const cells of copy.querySelectorAll(".xterm")) cells.remove();
  return seen(copy, { titles });
}
const tool = (name: RegExp) => screen.getByRole("button", { name });
const TOOLS = "[off <copy> Copy selection] [<external-link> Detach to OS terminal]";

it("attaches through the probe at the pane's size, shows the output, sends the keys, and leaves with the page", async () => {
  const mark = vi.spyOn(performance, "mark");
  const view = render(ui({}));
  expect(look()).toEqual([`<lock> ${S} disconnected ${TOOLS}`]);
  expect(daemon.sockets).toEqual([]);

  await settle(20);
  expect(look(true)).toEqual([`<keyboard> ${S}‹${S}› attached · live ${TOOLS}`]);
  expect(daemon.sockets.map((s) => [s.path, s.binaryType])).toEqual([[`/sessions/${S}/pty?poste=poste-A`, "arraybuffer"]]);
  expect(gridOf(terms.last)).toBe("80x24 at 13.2px");
  expect(pty().received.splice(0)).toEqual([sized(80, 24)]);

  await print("$ ls\r\n");
  await print("notes.md");
  await say("a text frame");
  await say({ type: "heartbeat" });
  expect(rowsOf(terms.last)).toEqual(["$ ls", "notes.mda text frame"]);
  expect(mark.mock.calls.filter(([name]) => name === "terminal:pret")).toHaveLength(1);

  hands.press(terms.last, "l");
  hands.press(terms.last, "Enter");
  hands.press(terms.last, "c", { ctrlKey: true });
  terms.last.paste("é");
  expect(pty().received.splice(0)).toEqual(['"l"', '"\\r"', '"\\u0003"', '"Ã©"']);

  view.unmount();
  expect(pty().closedWith).toBe(1000);
  expect(daemon.asked()).toEqual([]);
});

it("Shift+Enter inserts a new line, once, and Enter still submits (CORE-284)", async () => {
  await open();
  pty().received.length = 0;
  expect(hands.press(terms.last, "Enter", { shiftKey: true })).toBe(true);
  // A browser that sends the keypress all the same.
  fireEvent.keyPress(terms.last.textarea!, { key: "Enter", charCode: 13, shiftKey: true });
  expect(pty().received.splice(0)).toEqual(['"\\u001b\\r"']);
  hands.press(terms.last, "Enter");
  hands.press(terms.last, "Enter", { altKey: true });
  expect(pty().received).toEqual(['"\\r"', '"\\u001b\\r"']);
});

it("a mouse report leaves as raw bytes, past column 95 too", async () => {
  terms.area.width = 1300;
  await open();
  await print("\x1b[?1000h");
  pty().received.length = 0;
  hands.drag(terms.last, [130, 2], [130, 2], { button: 1 });
  expect(pty().received).toEqual([JSON.stringify(`\x1b[M!${String.fromCharCode(32 + 131, 32 + 3)}`), JSON.stringify(`\x1b[M#${String.fromCharCode(32 + 131, 32 + 3)}`)]);
});

it("the grid follows the pane, the UI scale and the zoom, and a pane without a size sends nothing", async () => {
  const { change } = await open({ fontScale: 1 });
  const grids: string[] = [];
  const now = () => grids.push(`${gridOf(terms.last)}: ${pty().received.splice(0).join(" ")}`);
  now();
  await terms.resize({ width: 1286, height: 774 });
  now();
  await terms.resize({ width: Number.NaN });
  now();
  await terms.resize({ width: 649, height: 390 });
  now();
  await terms.resize({ width: 652 });
  now();
  await act(async () => setUiScale(100));
  await settle(20);
  now();
  await change({ fontScale: 2 });
  now();
  await act(async () => setUiScale(DEFAULT_UI_SCALE));
  await settle(20);
  now();
  expect(grids).toEqual([
    `80x24 at 13.2px: ${sized(80, 24)}`,
    `160x48 at 13.2px: ${sized(160, 48)}`,
    "160x48 at 13.2px: ", // not laid out: the grid stays, nothing is sent
    `79x24 at 13.2px: ${sized(79, 24)}`, // the first column is inset by 4 px (#911)
    `80x24 at 13.2px: ${sized(80, 24)}`,
    `96x27 at 11px: ${sized(96, 27)}`,
    `48x14 at 22px: ${sized(48, 14)}`,
    `40x12 at 26.4px: ${sized(40, 12)}`,
  ]);
  expect(terms.all).toHaveLength(1);
  // xterm measures its cells out of the page's typography and zoom (#876).
  const pane = screen.getByTestId("xterm-container");
  expect([pane.style.letterSpacing, pane.style.fontFeatureSettings, pane.classList.contains("pdo-unzoom")]).toEqual(["normal", "normal", true]);
  // The normal size is the type scale's own.
  document.documentElement.style.setProperty("--fs-xs", "10px");
  await change({ fontScale: 1 });
  expect(gridOf(terms.last)).toBe("88x26 at 12px");
  document.documentElement.style.removeProperty("--fs-xs");
  // jsdom lays nothing out: what makes the pane fill its parent is read from its classes.
  const fills = () => [pane, screen.getByTestId("tmux-terminal")].map((el) => [el.classList.contains("flex-1"), el.style.height]);
  expect(fills()).toEqual([[true, ""], [true, ""]]);
  await change({ expanded: true });
  expect(fills()).toEqual([[true, ""], [true, ""]]);
});

it("the wheel scrolls the terminal's own lines, and is tmux's when it tracks the mouse", async () => {
  await open();
  await print(Array.from({ length: 100 }, (_, i) => `line ${i}`).join("\r\n"));
  pty().received.length = 0;
  const steps: [string, number, WheelEventInit?][] = [
    ["up", -100],
    ["up a little", -3],
    ["down a little", 3],
    ["down", 75],
    ["past the last line", 900],
    // With a modifier, the wheel is xterm's: its own step, or the browser's.
    ["with Ctrl", -100, { ctrlKey: true }],
    ["with Shift", -100, { shiftKey: true }],
    ["with Meta", -100, { metaKey: true }],
  ];
  const moved = steps.map(([name, deltaY, init]) => {
    const kept = hands.wheel(terms.last, deltaY, init);
    return `${name}: ${kept ? "kept" : "left"}, line ${terms.last.buffer.active.viewportY}`;
  });
  expect(moved).toEqual([
    "up: kept, line 72",
    "up a little: kept, line 71",
    "down a little: kept, line 72",
    "down: kept, line 75",
    "past the last line: kept, line 76",
    "with Ctrl: kept, line 68",
    "with Shift: left, line 68",
    "with Meta: kept, line 60",
  ]);
  // An application on the alternate screen: no arrow key leaves for it.
  await print("\x1b[?1049h\x1b[?1h");
  expect(hands.wheel(terms.last, -100)).toBe(true);
  expect(pty().received).toEqual([]);
  // tmux tracks the mouse: the wheel is reported to it.
  await print("\x1b[?1003h\x1b[?1006h");
  hands.wheel(terms.last, -100);
  expect(pty().received).toEqual([JSON.stringify("\x1b[<64;4;2M")]);
});

/** Claude Code's answer, as its screen draws it. */
const ANSWER = "● Run this:\r\n  sudo systemctl restart docker\r\n    --now   \r\nend";

it("a plain drag selects, even under tmux's mouse mode, and the selection holds while the pointer moves (#772, #788)", async () => {
  await open();
  await print(ANSWER);
  /** What a drag selects, what reaches the pty, and who has the mousedown. */
  const drags = async (init: MouseEventInit = {}) => {
    pty().received.length = 0;
    act(() => terms.last.clearSelection());
    const left = hands.drag(terms.last, [2, 1], [16, 1], init);
    await settle(20);
    hands.hover(terms.last, [20, 2]);
    await settle(20);
    return `${terms.last.getSelection() || "nothing"}, ${pty().received.length} reports, ${left ? "the browser's" : "the page's"}`;
  };
  const said = { plain: await drags(), tracked: "", "tracked, Shift": "", "tracked, middle button": "" };
  await print("\x1b[?1003h\x1b[?1006h");
  said.tracked = await drags();
  said["tracked, Shift"] = await drags({ shiftKey: true });
  // The middle button is tmux's; so is the hover, without a selection to keep.
  said["tracked, middle button"] = await drags({ button: 1 });
  expect(said).toEqual({
    "plain": "sudo systemctl, 0 reports, the page's",
    "tracked": "sudo systemctl, 0 reports, the page's",
    "tracked, Shift": "sudo systemctl, 0 reports, the page's",
    "tracked, middle button": "nothing, 4 reports, the page's",
  });
});

/** The browser's own copy (Ctrl+Shift+C, the menu): what the page puts on the clipboard, `null` when it leaves the event. */
function nativeCopy() {
  const event = new Event("copy", { bubbles: true, cancelable: true });
  const data: Record<string, string> = {};
  Object.assign(event, { clipboardData: { setData: (type: string, text: string) => (data[type] = text) } });
  return terms.last.textarea!.dispatchEvent(event) ? null : data["text/plain"];
}

it("every way to copy gives the text without Claude Code's margin (#1046)", async () => {
  await open();
  await print(ANSWER);
  const whole = "Run this:\nsudo systemctl restart docker\n  --now";
  // From the answer's bullet, then from the command's first character.
  for (const [from, text] of [
    [[0, 0], whole],
    [[2, 1], "sudo systemctl restart docker\n  --now"],
  ] as [[number, number], string][]) {
    copied.length = 0;
    const select = async (end: number) => (hands.drag(terms.last, from, [end, 2]), settle(20));

    await select(12);
    expect(nativeCopy()).toBe(text);
    pty().received.length = 0;
    expect(hands.press(terms.last, "c", { ctrlKey: true })).toBe(true);
    // A copy is no interruption: the agent hears nothing of it.
    expect(pty().received).toEqual([]);
    // The selection is gone: a late copy (macOS's Edit menu) still gets the text, for a second.
    expect([terms.last.hasSelection(), nativeCopy()]).toEqual([false, text]);
    await settle(1000);
    expect(nativeCopy()).not.toBe(text);

    await select(11);
    expect(look()).toEqual([`<keyboard> ${S} attached · live [<copy> Copy selection] [<external-link> Detach to OS terminal]`]);
    fireEvent.click(tool(/Copy selection/));
    await settle();
    expect(look()).toEqual([`<keyboard> ${S} attached · live [off <copy> Copied] [<external-link> Detach to OS terminal]`]);
    expect(copied).toEqual([text, text]);
    await settle(1000);
    expect(look()).toEqual([`<keyboard> ${S} attached · live [off <copy> Copied] [<external-link> Detach to OS terminal]`]);
    await settle(500);
    expect(look()).toEqual([`<keyboard> ${S} attached · live ${TOOLS}`]);
  }
  // Two copies in a row: the second is said for as long as the first, which does not cut it short.
  for (const end of [9, 10]) {
    hands.drag(terms.last, [2, 1], [end, 2]);
    await settle(20);
    fireEvent.click(tool(/Copy selection|Copied/));
    await settle(1000);
  }
  expect(look()).toEqual([`<keyboard> ${S} attached · live [off <copy> Copied] [<external-link> Detach to OS terminal]`]);
  await settle(500);
  expect(look()).toEqual([`<keyboard> ${S} attached · live ${TOOLS}`]);
});

it("a copy the browser refuses says how to copy by hand", async () => {
  Object.assign(navigator.clipboard, { writeText: () => Promise.reject(new Error("denied")) });
  await open();
  await print("one two");
  hands.drag(terms.last, [0, 0], [3, 0]);
  await settle(20);
  fireEvent.click(tool(/Copy selection/));
  await settle();
  expect(look()).toEqual([`<keyboard> ${S} attached · live [<copy> Copy failed: select and press Ctrl+Shift+C] [<external-link> Detach to OS terminal]`]);
  expect(tool(/Copy failed/).dataset.feedback).toBe("failed");
  expect(terms.last.getSelection()).toBe("one");
});

const png = () => new File(["png"], "shot.png", { type: "image/png" });
const drop = (target: Element, type: string, files: File[] = [png()]) =>
  fireEvent(target, Object.assign(new Event(type, { bubbles: true, cancelable: true }), { dataTransfer: { types: ["Files"], files, items: files.map(() => ({ kind: "file" })) } }));

it("files given to the node: pasted, dropped, or asked for with the button; a text paste is the terminal's (CORE-280)", async () => {
  const onImportFiles = vi.fn();
  const given = () => onImportFiles.mock.calls.splice(0).map(([files]) => (files as File[]).map((f) => f.name));
  const { change } = await open({ onImportFiles });
  const input = terms.last.textarea!;
  const bar = `<keyboard> ${S} attached · live [<file-up> Import files into this node] ${TOOLS}`;
  expect(look()).toEqual([bar]);
  pty().received.length = 0;

  // Ctrl+V is the browser's paste, never ^V, which Claude Code reads as « paste image ».
  expect(hands.press(terms.last, "v", { ctrlKey: true })).toBe(false);
  expect(paste(input, [png()], "shot.png")).toBe(true);
  expect(pty().received).toEqual([]);
  paste(input, [], "ls");
  expect(pty().received.splice(0)).toEqual(['"ls"']);
  // A paste in a field of the bar is that field's.
  expect(paste(screen.getByTestId("term-toolbar"), [png()])).toBe(false);
  fireEvent.click(tool(/Import files/));
  expect(given()).toEqual([["shot.png"], []]);

  drop(input, "dragenter", [png(), png()]);
  expect(look()).toEqual(["Drop to import 2 files into this node", "You review them before anything is written", bar]);
  drop(input, "drop");
  expect([look(), given()]).toEqual([[bar], [["shot.png"]]]);

  // A node that cannot take them now: the button says why, the drop still opens the window, which says it too.
  await change({ onImportFiles, importDisabledReason: "The node is not running" });
  fireEvent.click(tool(/The node is not running/));
  expect(given()).toEqual([]);
  drop(input, "dragenter");
  expect(look()).toEqual([
    "Drop to import 1 file into this node",
    "The node is not running",
    `<keyboard> ${S} attached · live [off <file-up> The node is not running] ${TOOLS}`,
  ]);
  drop(input, "dragleave");

  // What the host now gives takes the files, not what it gave before.
  const next = vi.fn();
  await change({ onImportFiles: next });
  drop(input, "drop");
  paste(input, [png()]);
  expect([given(), next.mock.calls.length]).toEqual([[], 2]);

  // No import here (the Run shell): nothing is claimed.
  await change({});
  expect(paste(input, [png()])).toBe(false);
  drop(input, "dragenter");
  expect([look(), given()]).toEqual([[`<keyboard> ${S} attached · live ${TOOLS}`], []]);
});

it("a terminal shared between browsers: watched, taken over, watching the pilot's whole screen, taken back (#867, #870)", async () => {
  const onSpectatingChange = vi.fn();
  const onImportFiles = vi.fn();
  await open({ onSpectatingChange, onImportFiles });
  terms.last.focus();
  const pane = screen.getByTestId("xterm-container");
  const tools = `[<file-up> Import files into this node] ${TOOLS}`;
  const sent = () => pty().received.splice(0);
  const shown = () => [...look(), `${gridOf(terms.last)} ${pane.dataset.role} ${pane.className.includes("overflow-auto") ? "scrolls" : "fits"}`, ...sent()];
  sent();

  await role("solo");
  expect(shown()).toEqual([`<keyboard> ${S} attached · live ${tools}`, "80x24 at 13.2px solo fits", sized(80, 24)]);
  expect(await hint(pane)).toEqual([]);
  await role("pilot", { spectators: 1 });
  expect(await hint(screen.getByTestId("term-watchers"))).toEqual(["Watched from 1 other browser"]);
  await role("pilot", { spectators: 2 });
  expect(shown()).toEqual([`<keyboard> ${S} You pilot <eye>2 watching ${tools}`, "80x24 at 13.2px pilot fits", sized(80, 24), sized(80, 24)]);
  expect(await hint(screen.getByTestId("term-watchers"))).toEqual(["Watched from 2 other browsers"]);
  expect(screen.getByTestId("term-watchers")).toHaveAccessibleName("Watched from 2 other browsers");
  expect([...screen.getByTestId("term-mode").children].map((el) => el.className)).toEqual(["ri-term-bar__role-dot", "", "ri-term-bar__role-sep", ""]);
  // Who drives has the chip in colour, who watches has it plain.
  const chip = () => [screen.getByTestId("term-mode").className, screen.getByTestId("term-mode").dataset.role];
  const driving = chip();

  // Another browser takes control: its grid, in a font that fits this pane; the notice goes after 4 s.
  await role("spectator", { pilot: { cols: 120, rows: 30 } });
  const watching = `<keyboard> ${S} <eye>Watching [<hand>Take control]`.replace("keyboard", "eye");
  expect(shown()).toEqual([`${watching} Another browser took control ${tools}`, "120x30 at 8.5px spectator scrolls", sized(120, 30)]);
  expect(screen.getByRole("status")).toHaveTextContent("Another browser took control");
  expect([driving, chip()]).toEqual([["ri-term-bar__role", "pilot"], ["ri-term-bar__role", "spectator"]]);
  await settle(3900);
  expect(look()).toEqual([`${watching} Another browser took control ${tools}`]);
  await settle(100);
  expect(look()).toEqual([`${watching} ${tools}`]);
  expect(await hint(pane)).toEqual(["Read-only — another browser has control. Take control from the terminal bar."]);
  hands.press(terms.last, "l");
  await print("\x1b[?1000h");
  hands.wheel(terms.last, -100);
  expect(sent()).toEqual([]);
  // It imports all the same: the window says to take control to send.
  paste(terms.last.textarea!, [png()]);
  expect(onImportFiles).toHaveBeenCalledTimes(1);

  // The pilot's window changes: its grid is followed, down to a font of 7.2 px, then the pane scrolls.
  await role("spectator", { pilot: { cols: 60, rows: 20 } });
  await role("spectator", { pilot: { cols: 400, rows: 50 } });
  expect(shown()).toEqual([`${watching} ${tools}`, "400x50 at 7.2px spectator scrolls", sized(60, 20), sized(400, 50)]);
  // A frame this version does not know, or a pilot without a size, changes nothing.
  await role("spectator", { pilot: { cols: 0, rows: 9 } });
  await role("emperor");
  expect(shown()).toEqual([`${watching} ${tools}`, "400x50 at 7.2px spectator scrolls"]);

  // Take control, from the bar or from a refused send's toast: only this session's.
  fireEvent.click(tool(/Take control/));
  expect(sent()).toEqual(['{"type":"take_control"}']);
  act(() => requestTakeControl("another-session"));
  expect(sent()).toEqual([]);
  act(() => requestTakeControl(S));
  expect(sent()).toEqual(['{"type":"take_control"}']);
  await role("pilot", { spectators: 1 });
  hands.press(terms.last, "l");
  expect(shown()).toEqual([`<keyboard> ${S} You pilot <eye>1 watching ${tools}`, "80x24 at 13.2px pilot fits", sized(80, 24), '"l"']);

  // Taken over and back within the 4 s: the notice does not outlive it. The end of the socket ends the role.
  await role("spectator", { pilot: { cols: 80, rows: 24 } });
  await role("pilot", { spectators: 1 });
  expect(look()).toEqual([`<keyboard> ${S} You pilot <eye>1 watching ${tools}`]);
  // Taken over twice in a row: the second notice has its own 4 s.
  await role("spectator", { pilot: { cols: 80, rows: 24 } });
  await settle(2000);
  await role("pilot", { spectators: 1 });
  await role("spectator", { pilot: { cols: 80, rows: 24 } });
  await settle(3000);
  expect(look()).toEqual([`${watching} Another browser took control ${tools}`]);
  await settle(1000);
  expect(look()).toEqual([`${watching} ${tools}`]);
  await role("solo");
  await role("spectator", { pilot: { cols: 80, rows: 24 } });
  expect(look()).toEqual([`${watching} ${tools}`]);
  pty().end(1000);
  expect(shown().slice(0, 2)).toEqual([`<lock> ${S} disconnected ${tools}`, "80x24 at 13.2px solo fits"]);
  expect(onSpectatingChange.mock.calls.flat()).toEqual([false, true, false, true, false, true, false, true, false, true, false]);
});

it("a browser that may only read says why, whatever it does (its sentence is the daemon's)", async () => {
  const onImportFiles = vi.fn();
  await open({ onImportFiles });
  terms.last.focus();
  const why = "Only the owner of the Run drives its terminals.";
  pty().received.length = 0;
  const pane = screen.getByTestId("xterm-container");
  const bar = `<eye> ${S} <eye>Watching [off <hand>Take control] [off <copy> Copy selection]`;
  for (const [frame, grid] of [
    [{ role: "solo" }, sized(80, 24)],
    [{ role: "spectator", pilot: { cols: 100, rows: 24 } }, sized(100, 24)],
  ] as const) {
    await say({ type: "role", ...frame, read_only: why });
    expect(look()).toEqual([bar]);
    expect(await hint(pane)).toEqual([`Read-only — you can't type in this terminal. ${why}`]);
    expect(await hint(tool(/Take control/))).toEqual([`Take control${why}`]);
    fireEvent.click(tool(/Take control/));
    act(() => requestTakeControl(S));
    hands.press(terms.last, "l");
    expect(paste(terms.last.textarea!, [png()])).toBe(true);
    drop(terms.last.textarea!, "dragenter");
    expect(look()).toEqual([bar]);
    drop(terms.last.textarea!, "drop");
    expect(pty().received.splice(0)).toEqual([grid]);
  }
  expect(onImportFiles).not.toHaveBeenCalled();
});

const VEIL = "Terminal connection closed [<refresh-cw>Reconnect]";
const DOWN = [`<lock> ${S} disconnected ${TOOLS}`];
const UP = [`<keyboard> ${S} attached · live ${TOOLS}`];
/** The tab is hidden, or shows again. */
async function tab(state: "hidden" | "visible") {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  act(() => void document.dispatchEvent(new Event("visibilitychange")));
  await settle(20);
}

it("a connection that falls is veiled after 2 s, and comes back by itself or at once on a gesture (ADR-0083)", async () => {
  const onLiveSocketChange = vi.fn();
  await open({ onLiveSocketChange, paneSource });
  await print("before the fall");
  const count = () => daemon.sockets.length;

  // Back within the grace: nothing shows.
  pty().end();
  expect(look()).toEqual(DOWN);
  await settle(1999);
  expect([look(), count()]).toEqual([UP, 2]);
  expect(pty().received).toEqual([sized(80, 24)]);
  await settle(5000);
  expect(look()).toEqual(UP);

  // Tries fail before one opens, all within the grace: no veil comes later over the open terminal.
  daemon.down = true;
  pty().end();
  await settle(700);
  expect(look()).toEqual(DOWN);
  daemon.down = false;
  await settle(1200);
  expect(look()).toEqual(UP);
  await settle(5000);
  expect([look(), count()]).toEqual([UP, 3]);

  // The daemon stopped: the veil, the pane readable underneath, then the probe finds it again.
  daemon.down = true;
  pty().end(1001);
  await settle(1999);
  expect(look()).toEqual(DOWN);
  await settle(1);
  expect(look()).toEqual([...DOWN, VEIL]);
  expect(screen.getByRole("status")).toHaveTextContent("Terminal connection closed");
  hands.press(terms.last, "l");
  daemon.down = false;
  await settle(30_000);
  expect([look(), count(), pty().received]).toEqual([UP, 4, [sized(80, 24)]]);

  // The daemon ended the session itself: no way back but a gesture, each with a socket of its own.
  for (const [name, gesture] of [
    ["the button", () => void fireEvent.click(tool(/Reconnect/))],
    ["back on the tab", () => tab("visible")],
    ["back online", () => void act(() => void window.dispatchEvent(new Event("online")))],
  ] as const) {
    const before = count();
    pty().end(1000);
    await settle(60_000);
    expect([name, look(), count()]).toEqual([name, [...DOWN, VEIL], before]);
    await tab("hidden");
    expect(count()).toBe(before);
    await tab("hidden");
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
    await gesture();
    // Veiled until the new socket opens.
    await settle(20);
    expect([name, look(), count()]).toEqual([name, UP, before + 1]);
    // Up again, the tab and the network open nothing more.
    await tab("visible");
    act(() => void window.dispatchEvent(new Event("online")));
    expect(count()).toBe(before + 1);
  }

  // Still trying after a drop when the button is pressed: the one that tried gives up, and says nothing of it later.
  daemon.down = true;
  pty().end(1006);
  await settle(5_000);
  expect(look()).toEqual([...DOWN, VEIL]);
  daemon.down = false;
  const tried = count();
  fireEvent.click(tool(/Reconnect/));
  await settle(20);
  expect([look(), count()]).toEqual([UP, tried + 1]);
  await settle(60_000);
  expect([look(), count()]).toEqual([UP, tried + 1]);

  // Half-open: 30 s without a beat, and the socket counts as fallen; a beat keeps it.
  const quiet = pty();
  await settle(60_000);
  daemon.mute = true;
  await settle(24_000);
  expect([look(), pty() === quiet]).toEqual([UP, true]);
  await settle(6_000);
  expect(look()).toEqual(DOWN);
  await settle(1_900);
  expect(quiet.closedWith).toBe(1005);
  expect([look(), pty() === quiet]).toEqual([UP, false]);

  // One xterm all along: what it showed is still there. The parent followed.
  expect([terms.all.length, rowsOf(terms.last)]).toEqual([1, ["before the fall"]]);
  expect(onLiveSocketChange.mock.calls.flat()).toEqual([false, ...Array.from({ length: 8 }, () => [true, false]).flat(), true]);
});

it("a fallen terminal reconnects when its node goes live again, and only then", async () => {
  const { change } = await open({ status: "running" });
  const reconnects = async (from: string | undefined, to: string | undefined) => {
    await change({ status: from });
    if (!look().includes(VEIL)) pty().end(1000);
    await settle(2000);
    const before = daemon.sockets.length;
    await change({ status: to });
    return `${from} -> ${to}: ${daemon.sockets.length > before ? "reconnects" : "stays"}`;
  };
  expect([
    await reconnects("running", "awaiting_user"),
    await reconnects("awaiting_user", "running"),
    await reconnects("running", "interrupted"),
    await reconnects("interrupted", "failed"),
    await reconnects("failed", "running"),
    await reconnects("interrupted", "awaiting_user"),
    await reconnects(undefined, "running"),
    await reconnects("running", undefined),
  ]).toEqual([
    "running -> awaiting_user: stays",
    "awaiting_user -> running: stays",
    "running -> interrupted: stays",
    "interrupted -> failed: stays",
    "failed -> running: reconnects",
    "interrupted -> awaiting_user: reconnects",
    "undefined -> running: stays",
    "running -> undefined: stays",
  ]);
  // Open, it has nothing to come back to.
  fireEvent.click(tool(/Reconnect/));
  await settle(20);
  const before = daemon.sockets.length;
  await change({ status: "failed" });
  await change({ status: "running" });
  expect(daemon.sockets).toHaveLength(before);
});

it("a session restarted in place is attached again once its old socket fell, and nothing else is (CORE-653)", async () => {
  const [T1, T2] = ["2026-12-24T11:49:22.204Z", "2026-12-24T11:49:28.334Z"];
  /** From an open terminal, how many sockets were opened after each step, and whether the veil is there. */
  const steps = async (...told: (Props | "falls" | "2 s")[]) => {
    const { change, unmount } = await open({ sessionStart: T1 });
    let on = S;
    const seen: string[] = [];
    for (const step of told) {
      if (step === "falls") act(() => pty(on).end(1000));
      else if (step === "2 s") {
        await settle(2000);
        await settled();
      } else {
        on = step.session ?? S;
        await change(step);
      }
      seen.push(`${daemon.sockets.length}${look().includes(VEIL) ? " veiled" : ""}`);
    }
    unmount();
    daemon.sockets.length = 0;
    return seen;
  };
  expect({
    // Not at once: the new session may not exist yet when its start is written.
    "before the veil": await steps("falls", { sessionStart: T2 }, "2 s"),
    "after the veil": await steps("falls", "2 s", { sessionStart: T2 }),
    "the same start, asking then answered": await steps("falls", "2 s", { status: "awaiting_user", sessionStart: T1 }, { sessionStart: T1 }),
    "its socket never fell": await steps({ sessionStart: T2 }, "2 s", "2 s"),
    "another session shown meanwhile": await steps("falls", { sessionStart: T2 }, { session: "second", sessionStart: T2 }, "2 s"),
    "the node is not live any more": await steps({ sessionStart: T2 }, { status: "interrupted", sessionStart: T2 }, "falls", "2 s"),
    "another session with its own start, which falls": await steps({ session: "second", sessionStart: T2 }, "falls", "2 s"),
  }).toEqual({
    "before the veil": ["1", "1", "2"],
    "after the veil": ["1", "1 veiled", "2"],
    "the same start, asking then answered": ["1", "1 veiled", "1 veiled", "1 veiled"],
    "its socket never fell": ["1", "1", "1"],
    // The second socket is that session's own.
    "another session shown meanwhile": ["1", "1", "2", "2"],
    "the node is not live any more": ["1", "1", "1", "1 veiled"],
    "another session with its own start, which falls": ["2", "2", "2 veiled"],
  });
});

it("a terminal refused at its opening says why over the empty pane, and offers nothing that would fail", async () => {
  const ACCESS = "GET /sessions/*/pty/access";
  const bar = (session: string) => `<lock> ${session} disconnected [off <copy> Copy selection]`;
  daemon.refuses = (path) => !path.includes("open-one");
  daemon.on(ACCESS, refused("Only the team of this Project opens its terminals."));
  const { change } = await open({ onImportFiles: vi.fn(), title: undefined });
  expect(look()).toEqual([bar(S), "<lock> Only the team of this Project opens its terminals."]);
  expect(screen.getByRole("status")).toHaveTextContent("Only the team of this Project opens its terminals.");
  await settle(60_000);
  expect(daemon.sockets).toHaveLength(1);

  // Concealed: not available, without naming why. A breakdown, or an access that would be granted, refuses nothing.
  const quiet = `<lock> other disconnected [<file-up> Import files into this node] ${TOOLS}`;
  const sees = async (session: string, answer: unknown) => {
    daemon.on(ACCESS, answer);
    await change({ session, onImportFiles: vi.fn() });
    return look().map((l) => l.replace(`${session} `, "other "));
  };
  expect(await sees("concealed", new Status(404, { error: "not found" }))).toEqual([bar("other"), "<lock> This terminal is not available to you."]);
  expect(await sees("broken", new Status(500, { error: "boom" }))).toEqual([quiet]);
  expect(await sees("granted", { access: "drives" })).toEqual([quiet]);

  // The answer about one session arrives once another shows: it is about the first.
  const late = later(refused("About the first."));
  await sees("first", late.answer);
  expect(await sees("second", refused("About the second."))).toEqual([bar("other"), "<lock> About the second."]);
  late.release();
  await settle(20);
  expect(look()).toEqual([bar("second"), "<lock> About the second."]);
  // Even when the first one would be let in.
  const granted = later({ access: "drives" });
  await sees("third", granted.answer);
  await sees("fourth", refused("About the fourth."));
  granted.release();
  await settle(20);
  expect(look()).toEqual([bar("fourth"), "<lock> About the fourth."]);

  // Open first, then refused at its reopening: the refusal takes the place of the veil.
  const asks = daemon.asked(/access/).length;
  await change({ session: "open-one" });
  expect(daemon.asked(/access/)).toHaveLength(asks);
  const up = [`<keyboard> open-one attached · live ${TOOLS}`];
  const reopened = async (answer: unknown) => {
    daemon.refuses = () => true;
    daemon.on(ACCESS, answer);
    daemon.socket("/sessions/open-one/").end();
    await settle(5000);
    fireEvent.click(tool(/Reconnect/));
    await settled();
  };
  const ended = refused("Your access ended.");
  await reopened(ended);
  expect(look()).toEqual([bar("open-one"), "<lock> Your access ended."]);
  // Let in again: the refusal goes as the terminal opens.
  daemon.on(ACCESS, () => new Promise(() => {}));
  daemon.refuses = () => false;
  await tab("visible");
  expect(look()).toEqual(up);
  // Let in before the reason of its refusal comes: nothing covers the open terminal.
  const crossed = later(ended);
  await reopened(crossed.answer);
  expect(look()).toEqual([`<lock> open-one disconnected ${TOOLS}`, VEIL]);
  daemon.refuses = () => false;
  await tab("visible");
  crossed.release();
  await settled();
  expect(look()).toEqual(up);
  await reopened(ended);
  // Allowed again, the daemon still away: the veil, no refusal any more.
  daemon.on(ACCESS, { access: "drives" });
  await tab("visible");
  expect(look()).toEqual([`<lock> open-one disconnected ${TOOLS}`, VEIL]);
  daemon.refuses = () => false;
  await tab("visible");
  expect(look()).toEqual(up);
});

it("a session left as its connection falls, then shown again at once, is not veiled by the old fall", async () => {
  const { change } = await open({ title: undefined });
  pty().end(1000);
  await change({ session: "elsewhere" });
  await change({ session: S });
  await settle(5000);
  expect([look(), daemon.sockets.length]).toEqual([UP, 3]);
});

it("the window button opens the session in the OS terminal, or says why it did not", async () => {
  daemon.on(`POST /sessions/${S}/attach`, null);
  await open();
  const click = async () => {
    fireEvent.click(tool(/Detach/));
    await settle(20);
    return look().slice(1);
  };
  expect(await click()).toEqual([]);
  expect(daemon.asked()).toEqual([`POST /sessions/${S}/attach`]);
  daemon.on(`POST /sessions/${S}/attach`, refused("No window on this machine."));
  expect(await click()).toEqual(["<circle-alert> No window on this machine. [<x> Dismiss]"]);
});

const pane = (source: string, content = "") => ({ content, source, session_name: S, resumed: source === "resumed", stale: false });
const frozen = (label: string) => `<lock> ${S} ${label} [off <copy> Copy selection]`;

it("a finished node shows the pane kept for it, with no socket (#617)", async () => {
  // A script's few lines, then the empty rows of the pane; a TUI's painted last row is not empty.
  daemon.on(PANE, pane("snapshot", "\x1b[32mdone\x1b[0m\n  2 files\r\n\n\x1b[0m\n \x1b[39m\x1b[49m \n\x1b[m\n"));
  const { change } = await open({ status: "completed", paneSource });
  expect(look()).toEqual([frozen("snapshot · session reaped")]);
  expect(rowsOf(terms.last)).toEqual(["done", "  2 files"]);
  expect(terms.last.buffer.active.cursorY).toBe(1);
  expect([terms.last.options.cursorBlink, terms.last.options.disableStdin]).toEqual([false, true]);
  await terms.resize({ width: 334 });
  expect(gridOf(terms.last)).toBe("39x24 at 13.2px");
  act(() => terms.last.select(2, 1, 7));
  hands.press(terms.last, "c", { ctrlKey: true });
  expect(copied).toEqual(["2 files"]);
  // Read once, whatever the parent's rhythm.
  await change({ status: "completed", paneSource: { ...paneSource } });
  expect([daemon.asked(), daemon.sockets]).toEqual([["GET /runs/r1/nodes/impl/pane?iter=1"], []]);

  // A retry is a new session: live again, and nothing left to copy. Then the painted row of a TUI.
  await settle(1000);
  act(() => terms.last.select(2, 1, 7));
  expect(nativeCopy()).toBe("2 files");
  await change({ session: "retry", status: "running", paneSource: { ...paneSource, iter: 2 } });
  expect(nativeCopy()).toBeNull();
  expect(look()).toEqual([`<keyboard> retry attached · live ${TOOLS}`]);
  expect([terms.last.options.cursorBlink, terms.last.options.disableStdin]).toEqual([true, false]);
  daemon.on(PANE, pane("snapshot", "top\n\x1b[44m  \x1b[0m\n\n"));
  await change({ status: "stale", paneSource: { ...paneSource, iter: 3 } });
  expect(terms.last.buffer.active.cursorY).toBe(1);
});

it("without a kept pane it says so; a session still up is attached after all", async () => {
  const sees = async (answer: unknown) => {
    daemon.on(PANE, answer);
    const view = await open({ status: "failed", paneSource });
    const seen = [...look(), ...rowsOf(terms.last), `${daemon.sockets.splice(0).length} socket`];
    view.unmount();
    return seen;
  };
  expect(await sees(pane("unavailable", "Pane gone."))).toEqual([frozen("no pane kept"), "Pane gone.", "0 socket"]);
  expect(await sees(new Status(500))).toEqual([frozen("no pane kept"), "Pane unavailable.", "0 socket"]);
  const live = `<keyboard> ${S} connected ${TOOLS}`;
  expect(await sees(pane("live", "ignored"))).toEqual([live, "1 socket"]);
  expect(await sees(pane("resumed", "ignored"))).toEqual([live, "1 socket"]);
  // Attached after all, it is a live terminal: its session ends, the pane kept for it takes its place.
  const attached = await open({ status: "failed", paneSource });
  daemon.on(PANE, pane("snapshot", "the end"));
  pty().end(1000);
  await settled();
  expect([look(), rowsOf(terms.last)]).toEqual([[frozen("snapshot · session reaped")], ["the end"]]);
  attached.unmount();
  // While it reads; and the answer about a pane no longer shown is dropped.
  const slow = later(pane("snapshot", "late"));
  daemon.on(PANE, slow.answer);
  const { change } = await open({ status: "failed", paneSource });
  expect([look(), terms.all.length]).toEqual([[`<lock> ${S} reading pane… ${TOOLS}`], 6]);
  await change({ session: "other", status: "running", paneSource });
  slow.release();
  await settle(20);
  expect(look()).toEqual([`<keyboard> other attached · live ${TOOLS}`]);
  // The Run shell has no node: it attaches, whatever the status.
  await change({ session: "shell", status: "completed" });
  expect(look()).toEqual([`<keyboard> shell connected ${TOOLS}`]);
});

it("a node that settles under the user's eyes goes from its live terminal to its kept pane, without a veil", async () => {
  daemon.on(PANE, pane("snapshot", "the end"));
  const { change } = await open({ paneSource });
  // The status first: the live screen stays while its socket is open.
  await change({ status: "completed", paneSource });
  expect(look()).toEqual([`<keyboard> ${S} connected ${TOOLS}`]);
  pty().end(1000);
  await settled();
  expect([look(), rowsOf(terms.last)]).toEqual([[frozen("snapshot · session reaped")], ["the end"]]);
  await settle(5000);
  expect(look()).toEqual([frozen("snapshot · session reaped")]);

  // The socket first, its status within the 2 s.
  await change({ session: "second", paneSource });
  daemon.socket("/sessions/second").end(1000);
  await settle(1500);
  await change({ session: "second", status: "failed", paneSource });
  await settle(5000);
  expect(look()).toEqual([frozen("snapshot · session reaped").replace(S, "second")]);
  expect(daemon.asked()).toHaveLength(2);
});

it("a node that runs again on the same lap leaves its kept pane for the new session (CORE-655)", async () => {
  const kept = [frozen("snapshot · session reaped")];
  daemon.on(PANE, pane("snapshot", "the old conversation"));
  for (const status of ["running", "awaiting_user"]) {
    const { change, unmount } = await open({ status: "stopped", paneSource });
    expect([look(), daemon.sockets.length]).toEqual([kept, 0]);
    // The Run is open again, its node not launched yet.
    await change({ status: "pending", paneSource });
    expect([look(), daemon.sockets.length]).toEqual([kept, 0]);
    // Straight to the session: to read the pane of a live node may launch its agent.
    const reads = daemon.asked(/pane/).length;
    await change({ status, paneSource });
    expect([look(), daemon.sockets.length, daemon.asked(/pane/).length - reads]).toEqual([UP, 1, 0]);
    unmount();
    daemon.sockets.length = 0;
  }
  // The pane kept for it comes once it runs again.
  const late = later(pane("snapshot", "late"));
  daemon.on(PANE, late.answer);
  const slow = await open({ status: "stopped", paneSource });
  await slow.change({ paneSource });
  late.release();
  await settled();
  expect([look(), rowsOf(terms.last), daemon.sockets.length]).toEqual([UP, [], 1]);
  slow.unmount();
  daemon.sockets.length = 0;
  // Its connection fell before it was stopped: one socket more, and never the veil of that fall, not
  // even before the new one opens.
  daemon.on(PANE, pane("snapshot", "the old conversation"));
  const { change, rerender } = await open({ paneSource });
  act(() => pty().end(1000));
  await settle(2000);
  await change({ status: "stopped", paneSource });
  expect(look()).toEqual(kept);
  rerender(ui({ paneSource }));
  expect(look()).toEqual(DOWN);
  await settled();
  expect([look(), daemon.sockets.length]).toEqual([UP, 2]);
});

it("a node set aside shows its last screen, why, and what resumes it; resumed, it is live again (ADR-0133)", async () => {
  daemon.on(PANE, pane("snapshot", "waiting for you"));
  const held = { as: "set aside", footer: <p>Resume it</p> };
  const onLiveSocketChange = vi.fn();
  const { change } = await open({ status: "awaiting_user", paneSource, onLiveSocketChange });
  expect([look(), onLiveSocketChange.mock.lastCall]).toEqual([UP, [true]]);
  await change({ status: "awaiting_user", paneSource, held, onLiveSocketChange });
  expect(onLiveSocketChange.mock.lastCall).toEqual([false]);
  const [bar, ...under] = look();
  expect([bar.replace(/^<\w+>/, "<lock>"), under, rowsOf(terms.last)]).toEqual([frozen("snapshot · set aside"), ["Resume it"], ["waiting for you"]]);
  expect(pty().closedWith).toBe(1000);
  // Held, it keeps that screen whatever its status becomes.
  await change({ status: "running", paneSource, held });
  expect([look()[0].replace(/^<\w+>/, "<lock>"), daemon.sockets.length]).toEqual([frozen("snapshot · set aside"), 1]);
  await change({ status: "awaiting_user", paneSource });
  expect(look()).toEqual(UP);
});

it("the bar: the session or its identity, the slots, the full screen, the tools in another row", async () => {
  const onExpand = vi.fn();
  const { change } = await open({ onExpand });
  expect(look()).toEqual([`<keyboard> ${S} attached · live [off <copy> Copy selection] [<maximize2> Expand terminal] [<external-link> Detach to OS terminal]`]);
  fireEvent.click(tool(/Expand terminal/));
  expect(onExpand).toHaveBeenCalledTimes(1);
  expect(await hint(tool(/Expand terminal/))).toEqual(["Expand terminal"]);
  expect(await hint(tool(/Copy selection/))).toEqual(["Copy selection (Ctrl+Shift+C)"]);

  await change({ onExpand, expanded: true, title: "Fix login › impl", toolbarActions: <button>Approve</button>, toolbarEnd: <button>End session</button> });
  expect(await hint(tool(/Collapse terminal/))).toEqual(["Collapse terminal (Esc)"]);
  expect(look(true)).toEqual([
    `<keyboard> Fix login › impl‹Fix login › impl› [<terminal> tmux session: ${S} (click to copy, for tmux attach -t)] attached · live [Approve] ` +
      "[off <copy> Copy selection] [<minimize2> Collapse terminal] [<external-link> Detach to OS terminal] [End session]",
  ]);
  await change({ onExpand, expandKbd: "Ctrl+Shift+Enter", title: "Fix login › impl", toolbarIdentity: <b>impl, iteration 2</b>, toolsTarget: null });
  expect(look(true)).toEqual([`impl, iteration 2 [<terminal> tmux session: ${S} (click to copy, for tmux attach -t)] attached · live`]);
  const row = document.body.appendChild(document.createElement("nav"));
  await change({ onExpand, expandKbd: "Ctrl+Shift+Enter", toolsTarget: row });
  expect(seen(row)).toEqual(["[off <copy> Copy selection] [<maximize2> Expand terminal] [<external-link> Detach to OS terminal]"]);
  expect(seen(screen.getByTestId("term-toolbar"))).toEqual([`<keyboard> ${S} attached · live`]);
  expect(await hint(tool(/Expand terminal/))).toEqual(["Expand terminal (Ctrl+Shift+Enter)"]);
  // Enlarged, the shortcut takes the place of Esc, which is the agent's.
  await change({ onExpand, expandKbd: "Ctrl+Shift+Enter", expanded: true });
  expect(await hint(tool(/Collapse terminal/))).toEqual(["Collapse terminal (Ctrl+Shift+Enter)"]);
  row.remove();
  cleanup();
  render(<SessionTools hasSelection={false} copyFeedback={null} onCopy={() => {}} onExpand={onExpand} expanded expandLabels={{ expand: "Expand conversation", collapse: "Collapse conversation" }} />);
  expect(await hint(tool(/conversation/))).toEqual(["Collapse conversation (Esc)"]);
});

it("two terminals side by side each have their own role", async () => {
  await open();
  render(<TmuxTerminal session="other" status="running" />);
  await settled();
  await role("spectator", { pilot: { cols: 90, rows: 30 } });
  pty("other").say({ type: "role", role: "pilot", spectators: 1 });
  await settle(20);
  pty().received.length = pty("other").received.length = 0;
  fireEvent.click(tool(/Take control/));
  expect([pty().received, pty("other").received]).toEqual([['{"type":"take_control"}'], []]);
});

it("the session's name is copied from its chip, which says so inside the bar (CORE-509)", async () => {
  await open({ title: "Fix login › impl" });
  const chip = screen.getByTestId("term-session-chip");
  const said = async () => {
    fireEvent.click(chip);
    await settle();
    return look().map((line) => line.replace(` ${TOOLS}`, "").replace(/.*impl /, ""));
  };
  expect(await said()).toEqual(["[<terminal> Session name copied] Session name copied attached · live"]);
  expect(screen.getByRole("status")).toHaveTextContent("Session name copied");
  expect(copied).toEqual([S]);
  await settle(1000);
  await said();
  await settle(1000);
  expect(look()[0]).toContain("Session name copied");
  await settle(500);
  expect(look()[0]).toContain("click to copy");
  Object.assign(navigator.clipboard, { writeText: () => Promise.reject(new Error("denied")) });
  const worked = screen.queryByTestId("term-session-notice")?.dataset.feedback;
  expect(await said()).toEqual([`[<terminal> Copy failed, tmux session: ${S}] Copy failed attached · live`]);
  // In red, over the bar.
  const notice = screen.getByTestId("term-session-notice");
  expect([worked, notice.dataset.feedback, notice.className]).toEqual([undefined, "failed", "ri-term-bar__copy-notice"]);

  // Beside the chip when it fits, else moved left by its overflow, never past the bar's left edge.
  const box = { bar: [0, 500], notice: [300, 400] };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const shift = parseFloat((this as HTMLElement).style.getPropertyValue("--copy-notice-shift")) || 0;
    const [left, right] = (this.classList.contains("ri-term-bar") ? box.bar : box.notice).map((x) => x + shift);
    return { left, right } as DOMRect;
  });
  const shifts = [];
  for (const notice of [[300, 400], [380, 496], [420, 520], [10, 900]]) {
    box.notice = notice;
    await settle(1500);
    await said();
    shifts.push(screen.getByTestId("term-session-notice").style.getPropertyValue("--copy-notice-shift"));
  }
  // One notice taking the place of another is measured where it stands unmoved.
  Object.assign(navigator.clipboard, { writeText: () => Promise.resolve() });
  await said();
  shifts.push(screen.getByTestId("term-session-notice").style.getPropertyValue("--copy-notice-shift"));
  expect(shifts).toEqual(["0px", "0px", "-24px", "-6px", "-6px"]);
});

it("a terminal shown by a mouse click takes the keyboard, once; nobody's focus is stolen (CORE-494)", async () => {
  const button = document.body.appendChild(document.createElement("button"));
  const field = document.body.appendChild(document.createElement("input"));
  const focused = async (detail: number) => {
    button.focus();
    armTerminalFocusOnMouse({ detail, currentTarget: button });
    const views = [render(ui({}))];
    await settle(20);
    const has = document.activeElement?.classList.contains("xterm-helper-textarea");
    // The intent is spent: the next terminal leaves the focus where it is.
    field.focus();
    views.push(render(ui({})));
    await settle(20);
    const again = document.activeElement !== field;
    views.forEach((v) => v.unmount());
    return [has, again];
  };
  expect({ click: await focused(1), keyboard: await focused(0) }).toEqual({ click: [true, false], keyboard: [false, false] });
  button.remove();
  field.remove();
});

it("the palette is read from the terminal's own tokens, again on a switch of Theme (ADR-0093)", async () => {
  daemon.on("PUT /actors/me/appearance", {});
  await open();
  const slots = Object.keys(terms.last.options.theme!) as (keyof ITheme)[];
  const { style } = document.documentElement;
  const token = (slot: string) => `--term-${slot.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`;
  const tokens = slots.map((slot) => style.getPropertyValue(token(slot)));
  onTestFinished(() => {
    slots.forEach((slot, i) => style.setProperty(token(slot), tokens[i]));
    setTheme("acogni");
  });
  slots.forEach((slot, i) => style.setProperty(token(slot), `#0000${10 + i}`));
  act(() => setTheme("classic"));
  expect(terms.last.options.theme).toEqual(Object.fromEntries(slots.map((slot, i) => [slot, `#0000${10 + i}`])));
  expect(slots).toHaveLength(21);
});

it("#771: the traffic captured on a real node, its pane made taller, redraws every row", async () => {
  await open();
  for (const { dir, s } of frames as { dir: string; s: string }[]) {
    if (dir === "in") await print(s.replaceAll("ESC", "\x1b"));
    else {
      const { cols, rows } = JSON.parse(s) as { cols: number; rows: number };
      await terms.resize({ width: cols * 7.92 + 19, height: rows * 16 });
      expect(gridOf(terms.last)).toBe(`${cols}x${rows} at 13.2px`);
    }
  }
  const rows = rowsOf(terms.last);
  expect(rows).toHaveLength(46);
  expect(new Set(rows).size).toBeGreaterThan(30);
  expect([rows[0], rows[44]]).toEqual([expect.stringContaining("ChatGPT ?"), expect.stringContaining("bypass permissions on")]);
  const { type, baseY } = terms.last.buffer.active;
  const { applicationCursorKeysMode, bracketedPasteMode, mouseTrackingMode } = terms.last.modes;
  expect([type, baseY, applicationCursorKeysMode, bracketedPasteMode, mouseTrackingMode]).toEqual(["alternate", 0, true, true, "any"]);
});

it("the same pane goes to another session: its terminal starts anew, nothing of the first one stays", async () => {
  const { change, rerender } = await open();
  await print("of the first\x1b[?1003h\x1b[?1006h");
  await role("spectator", { pilot: { cols: 90, rows: 30 } });
  hands.drag(terms.last, [0, 0], [6, 0]);
  await settle(20);
  expect(look()[0]).toBe(`<eye> ${S} <eye>Watching [<hand>Take control] [<copy> Copy selection] [<external-link> Detach to OS terminal]`);
  const first = pty();
  await change({ session: "pdo-r1-review-iter-1" });
  expect([look(), rowsOf(terms.last), first.closedWith]).toEqual([[UP[0].replace(S, "pdo-r1-review-iter-1")], [], 1000]);
  const second = pty("pdo-r1-review-iter-1");
  expect(second.received.splice(0)).toEqual([sized(80, 24)]);
  // The pointer is the second one's alone, whatever the first one was tracking or had selected.
  second.print("\x1b[?1003h\x1b[?1006h");
  await settle(20);
  hands.hover(terms.last, [20, 2]);
  expect(second.received).toEqual([JSON.stringify("\x1b[<35;21;3M")]);
  second.print("\x1b[?1003l");
  second.say({ type: "role", role: "spectator", pilot: { cols: 90, rows: 30 } });
  second.received.length = 0;
  act(() => (requestTakeControl(S), requestTakeControl("pdo-r1-review-iter-1")));
  expect(second.received).toEqual(['{"type":"take_control"}']);
  // Back to the first one: it was left, it did not fall, and the wheel is its own.
  await settle(5000);
  rerender(ui({ session: S }));
  expect(look()).toEqual(UP);
  await settled();
  await print(Array.from({ length: 100 }, (_, i) => `line ${i}`).join("\r\n"));
  hands.wheel(terms.last, -100);
  expect(terms.last.buffer.active.viewportY).toBe(72);
});

it("a web address of the output opens in a new tab", async () => {
  await open();
  await print("See https://example.org/r/1 for more");
  const tab = { opener: window as unknown, location: { href: "" } };
  vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
  const cell = terms.last.element!.querySelector(".xterm-screen")!;
  const over = async (at: [number, number]) => {
    hands.hover(terms.last, at);
    await settle(50);
    fireEvent.mouseDown(cell, { ...hands.at(terms.last, at) });
    fireEvent.mouseUp(cell, { ...hands.at(terms.last, at) });
    await settle(20);
    return tab.location.href;
  };
  expect([await over([1, 0]), await over([10, 0])]).toEqual(["", "https://example.org/r/1"]);
});
