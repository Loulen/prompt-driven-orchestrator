import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { HarnessCatalog, HarnessOption } from "../harness/model/catalog";
import { AA_TEXT, contrastRatio } from "../lib/contrast";
import type { AgentChoice } from "../shared/generated/AgentChoice";
import type { AgentProfile } from "../shared/generated/AgentProfile";
import { ApiError } from "../shared/http/client";
import { ALT_BUFFER_RESET, resizeAvoidingAltBufferCorruption, type ResizableTerminal } from "./model/altBufferResize";
import { choiceOf, configOf } from "./model/hostedConfig";
import { durationSince, folderLabel, isLive, kindLabel, livePreview, newestModification, stateLabel, stateSince, stateTone, type HostedSession } from "./model/hostedSession";
import { posteId, resetPosteForTests } from "./model/poste";
import { refusalOfAccess } from "./model/ptyRefusal";
import { spectatorFontSize } from "./model/spectatorFit";
import * as support from "./model/supportAgent";
import { cleanCopiedText, clipboardKeyAction, forcedSelectionEvent, isMacPlatform, pastedFiles, selectedText, swallowsMotionReport } from "./model/terminalClipboard";
import { isHeartbeatFrame, isVeiled, sessionCameBack } from "./model/terminalConnection";
import { armTerminalFocus, armTerminalFocusOnMouse, consumeTerminalFocus, resetTerminalFocusIntent } from "./model/terminalFocusIntent";
import { runLabel, sessionChipLabel, sessionCopyNotice, terminalTitle } from "./model/terminalIdentity";
import { newlineKeyAction } from "./model/terminalKeys";
import { frozenPaneText, paneIndicator, REAPED_STATUSES, sendResize, type PaneMode } from "./model/terminalPane";
import { isTakenOver, isWatching, parseRoleFrame, readOnlyOf, SOLO, watchedLabel, type TerminalRole } from "./model/terminalRole";
import { TERMINAL_INK, terminalTheme } from "./model/terminalTheme";
import { clampTerminalZoom, stepTerminalZoom, terminalFontFactor } from "./model/terminalZoom";
import { useTerminalOverlayOpen, useTerminalOverlayStore } from "./store/terminalOverlayStore";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** Each case of a table by its name, with what the rule answers. */
const table = <In, Out>(cases: Record<string, [In, Out]>, rule: (input: In) => Out) =>
  expect(Object.fromEntries(Object.entries(cases).map(([name, [input]]) => [name, rule(input)]))).toEqual(
    Object.fromEntries(Object.entries(cases).map(([name, [, out]]) => [name, out])),
  );

describe("what a copy puts on the clipboard (#1046)", () => {
  it("drops the margin the lines share, and nothing else", () => {
    table<[string, number?], string>(
      {
        "Claude Code's margin": [["  sudo ls"], "sudo ls"],
        "the relative indentation stays": [["  a:\n    b:\n      c"], "a:\n  b:\n    c"],
        "blank lines are not measured, and end empty": [["  a\n\n    b\n   "], "a\n\n  b\n"],
        "trailing spaces and CRLF": [["  echo hi   \r\n  ls\t"], "echo hi\nls"],
        "no margin": [["$ ls\n  child"], "$ ls\n  child"],
        nothing: [[""], ""],
        "nothing, past the margin": [["", 2], ""],
        "a drag from the first character": [["ls \\\n  && a\n  && b", 2], "ls \\\n&& a\n&& b"],
        "a block from its first character": [["nodes:\n    - id: a\n      type: b\n    - id: c", 2], "nodes:\n  - id: a\n    type: b\n  - id: c"],
        "a wrapped item keeps its offset": [["Title\n\n  1. One\n     more", 2], "Title\n\n1. One\n   more"],
        "spaces selected before the text": [[" ls\n    a\n    b", 1], "ls\n  a\n  b"],
        "the same, on the margin": [[" ls\n  a", 1], "ls\na"],
        "a drag deeper than the next lines": [["docker\n  && ok", 30], "docker\n&& ok"],
        "one line, both ends": [["  ls -la  ", 1], "ls -la"],
        "blank lines, from the first character": [["cd\n\n  make\n\n    all\n  ", 2], "cd\n\nmake\n\n  all\n"],
        "Claude Code's bullet is a margin": [["● Run:\n  npm \\\n    --watch"], "Run:\nnpm \\\n  --watch"],
        "its macOS bullet": [["⏺ git status"], "git status"],
        "a bullet the drag started on is text": [["● x\n  y", 2], "● x\ny"],
        "a bullet with no space is text": [["●foo\n  bar"], "●foo\n  bar"],
        "a bullet further on is text": [["see ● x\n  bar"], "see ● x\n  bar"],
      },
      ([text, startColumn]) => cleanCopiedText(text, { startColumn }),
    );
  });

  it("reads where the selection starts from xterm", () => {
    const term = (x?: number) => ({ getSelection: () => "ls\n  | grep", getSelectionPosition: () => (x === undefined ? undefined : { start: { x, y: 4 }, end: { x: 11, y: 5 } }) });
    expect([2, 0, undefined].map((x) => selectedText(term(x)))).toEqual(["ls\n| grep", "ls\n  | grep", "ls\n  | grep"]);
  });

  it("takes the files of a paste, but the empty ones with no type", () => {
    const names = (files: File[]) => files.map((file) => file.name);
    const png = new File(["x"], "a.png", { type: "image/png" });
    const [empty, typed, untyped] = [new File([], "a"), new File([], "b", { type: "text/plain" }), new File(["x"], "c")];
    expect(names(pastedFiles({ files: [png, empty, typed, untyped] } as unknown as DataTransfer))).toEqual(["a.png", "b", "c"]);
    expect([pastedFiles(null), pastedFiles({} as DataTransfer)]).toEqual([[], []]);
  });
});

describe("the mouse and the keys of a terminal", () => {
  const key = (keys: string, type = "keydown") => {
    const parts = keys.split("+");
    const has = (m: string) => parts.includes(m);
    return { type, key: parts.at(-1)!, ctrlKey: has("Ctrl"), metaKey: has("Cmd"), shiftKey: has("Shift"), altKey: has("Alt"), isComposing: has("IME") };
  };

  it("which keys copy and paste, on each platform", () => {
    const action = (keys: string, type?: string) =>
      [false, true].map((isMac) => [true, false].map((hasSelection) => clipboardKeyAction(key(keys, type), { hasSelection, isMac })).join("/")).join(" · ");
    const PASS = "pass/pass · pass/pass";
    expect(Object.fromEntries(["Ctrl+c", "Ctrl+C", "Cmd+c", "Ctrl+v", "Cmd+v", "Ctrl+Cmd+c", "Ctrl+Shift+c", "Ctrl+Alt+v", "Ctrl+x", "c"].map((k) => [k, action(k)]))).toEqual({
      "Ctrl+c": "copy/pass · pass/pass",
      "Ctrl+C": "copy/pass · pass/pass",
      "Cmd+c": "pass/pass · copy/pass",
      "Ctrl+v": "paste/paste · pass/pass",
      "Cmd+v": "pass/pass · paste/paste",
      "Ctrl+Cmd+c": PASS,
      "Ctrl+Shift+c": PASS,
      "Ctrl+Alt+v": PASS,
      "Ctrl+x": PASS,
      c: PASS,
    });
    expect(action("Ctrl+c", "keyup")).toBe(PASS);
  });

  it("Shift+Enter alone is a new line", () => {
    expect(["Shift+Enter", "Enter", "Shift+a", "Ctrl+Shift+Enter", "Alt+Shift+Enter", "Cmd+Shift+Enter", "IME+Shift+Enter"].map((k) => newlineKeyAction(key(k)))).toEqual([
      "newline", "pass", "pass", "pass", "pass", "pass", "pass",
    ]);
    expect(["keypress", "keyup"].map((type) => newlineKeyAction(key("Shift+Enter", type)))).toEqual(["swallow", "swallow"]);
  });

  it("a plain drag selects in the page while the terminal tracks the mouse (#772)", () => {
    const at = { bubbles: true, cancelable: true, composed: true, detail: 2, screenX: 1, screenY: 2, clientX: 3, clientY: 4, ctrlKey: true, metaKey: true, buttons: 1, relatedTarget: document.body };
    const force = (init: MouseEventInit, isMac = false, mouseTrackingActive = true) => forcedSelectionEvent(new MouseEvent("mousedown", { ...at, ...init }), { mouseTrackingActive, isMac });
    const fields = (e: MouseEvent | null) => e && Object.fromEntries(["type", "button", "altKey", "shiftKey", ...Object.keys(at)].map((k) => [k, e[k as keyof MouseEvent]]));
    expect(fields(force({}))).toEqual({ type: "mousedown", button: 0, altKey: false, shiftKey: true, ...at });
    expect(fields(force({}, true))).toEqual({ type: "mousedown", button: 0, altKey: true, shiftKey: false, ...at });
    expect([force({ button: 2 })?.button, force({ button: 2 })?.shiftKey, force({ altKey: true })?.altKey, force({ shiftKey: true }, true)?.shiftKey]).toEqual([2, true, true, true]);
    expect([force({ button: 1 }), force({ shiftKey: true }), force({ altKey: true }, true), force({}, false, false)]).toEqual([null, null, null, null]);
    expect(forcedSelectionEvent(force({}, true)!, { mouseTrackingActive: true, isMac: false })).toBeNull(); // its own
  });

  it("a hover is kept from the terminal while a selection shows (#788)", () => {
    const swallows = (type: string, buttons: number, hasSelection = true, mouseTrackingActive = true) => swallowsMotionReport({ type, buttons }, { hasSelection, mouseTrackingActive });
    expect([swallows("mousemove", 0), swallows("mousemove", 1), swallows("mousedown", 0), swallows("mousemove", 0, false), swallows("mousemove", 0, true, false)]).toEqual([true, false, false, false, false]);
  });

  it("knows a Mac by its platform or its browser", () => {
    const mac = (platform?: string, userAgent?: string) => isMacPlatform({ platform, userAgent } as Navigator);
    expect([mac("MacIntel", ""), mac("iPad", ""), mac("", "Mozilla (Macintosh; Intel Mac OS X 10_15)"), mac("Linux x86_64", "X11"), mac()]).toEqual([true, true, true, false, false]);
  });
});

describe("a terminal's size and font", () => {
  it("only a real size is sent", () => {
    const sent: string[] = [];
    for (const dims of [undefined, { cols: 0, rows: 5 }, { cols: 5, rows: 0 }, { cols: NaN, rows: 5 }, { cols: 5, rows: Infinity }, { cols: 1, rows: 1 }]) sendResize({ send: (d) => sent.push(d) > 0 }, dims);
    expect(sent).toEqual(['{"type":"resize","cols":1,"rows":1}']);
  });

  it("a spectator's font fits the pilot's grid, between the floor and the normal size", () => {
    // 1000 x 500 px; a cell is 0.6 x 1.2 of the font.
    const measure = (cell = (px: number) => px) => (size: number) => ({ cols: Math.floor(1000 / cell(size * 0.6)), rows: Math.floor(500 / cell(size * 1.2)) });
    table(
      {
        "it fits already": [{ cols: 100, rows: 30 }, 11],
        "it fits exactly": [{ cols: 151, rows: 37 }, 11],
        "too wide": [{ cols: 200, rows: 30 }, 8],
        "too high": [{ cols: 100, rows: 45 }, 9],
        "past the floor": [{ cols: 600, rows: 30 }, 6],
      },
      (pilot) => spectatorFontSize(pilot, measure()),
    );
    expect(spectatorFontSize({ cols: 170, rows: 30 }, measure(Math.ceil))).toBe(8); // cells of whole pixels: 9 is too big
    for (const area of [undefined, { cols: 0, rows: 10 }, { cols: 10, rows: 0 }]) expect(spectatorFontSize({ cols: 200, rows: 90 }, () => area)).toBe(11);
  });

  it("the alternate screen is reset before the change that would smear it (#771)", () => {
    const resize = (type: "normal" | "alternate", baseY: number, to: { cols: number; rows: number } | undefined) => {
      const log: string[] = [];
      let done = () => {};
      const term: ResizableTerminal = { cols: 80, rows: 24, buffer: { active: { type, baseY } }, write: (data, then) => (log.push(data), (done = then!)) };
      resizeAvoidingAltBufferCorruption(term, to, () => log.push("resize"));
      const before = log.length;
      done();
      return [before, ...log];
    };
    table<Parameters<typeof resize>, unknown[]>(
      {
        "poisoned, taller: once the reset is drawn": [["alternate", 1, { cols: 80, rows: 46 }], [1, ALT_BUFFER_RESET, "resize"]],
        "poisoned, wider": [["alternate", 1, { cols: 81, rows: 24 }], [1, ALT_BUFFER_RESET, "resize"]],
        "poisoned, the same size": [["alternate", 1, { cols: 80, rows: 24 }], [1, "resize"]],
        "poisoned, no size": [["alternate", 1, undefined], [1, "resize"]],
        healthy: [["alternate", 0, { cols: 80, rows: 46 }], [1, "resize"]],
        "a shell's scrollback": [["normal", 9, { cols: 80, rows: 46 }], [1, "resize"]],
      },
      (args) => resize(...args),
    );
  });

  it("the zoom of a session: its range, its steps, its host's own", () => {
    expect([40, 50, 87.6, 200, 300, NaN].map(clampTerminalZoom)).toEqual([50, 50, 88, 200, 200, 100]);
    expect([50, 60, 100, 150, 200].map((z) => [stepTerminalZoom(z, -1), stepTerminalZoom(z, 1)])).toEqual([[50, 75], [50, 75], [75, 125], [125, 200], [150, 200]]);
    expect([terminalFontFactor(150), terminalFontFactor(150, 0.5), terminalFontFactor(900, 2), terminalFontFactor(100, 0), terminalFontFactor(100, NaN), terminalFontFactor(100, -1)]).toEqual([1.5, 0.75, 4, 1, 1, 1]);
  });
});

describe("who types, and whether the connection holds", () => {
  it("reads the daemon's role frames", () => {
    const pilot = { cols: 80, rows: 24 };
    const role = (fields: object) => parseRoleFrame(JSON.stringify({ type: "role", ...fields }));
    expect({
      solo: role({ role: "solo" }),
      "solo, read-only": role({ role: "solo", read_only: "No." }),
      "an empty sentence": role({ role: "solo", read_only: "" }),
      pilot: role({ role: "pilot", spectators: 2 }),
      "pilot, no count": role({ role: "pilot", spectators: "many" }),
      "pilot, a wrong count": role({ role: "pilot", spectators: -1 }),
      spectator: role({ role: "spectator", pilot }),
      "spectator, read-only": role({ role: "spectator", pilot, read_only: "No." }),
      "spectator of no grid": role({ role: "spectator" }),
      "spectator of an empty grid": [role({ role: "spectator", pilot: { cols: 0, rows: 24 } }), role({ role: "spectator", pilot: { cols: 80, rows: 0 } })],
      "another role": role({ role: "boss" }),
      "another frame": parseRoleFrame('{"type":"heartbeat","role":"solo"}'),
      "no frame": ["null", "3", "$ ls"].map(parseRoleFrame),
    }).toEqual({
      solo: SOLO,
      "solo, read-only": { role: "solo", readOnly: "No." },
      "an empty sentence": SOLO,
      pilot: { role: "pilot", spectators: 2 },
      "pilot, no count": { role: "pilot", spectators: 0 },
      "pilot, a wrong count": { role: "pilot", spectators: 0 },
      spectator: { role: "spectator", pilot },
      "spectator, read-only": { role: "spectator", pilot, readOnly: "No." },
      "spectator of no grid": null,
      "spectator of an empty grid": [null, null],
      "another role": null,
      "another frame": null,
      "no frame": [null, null, null],
    });
  });

  it("who only watches, and why", () => {
    const pilot = { cols: 80, rows: 24 };
    const roles: TerminalRole[] = [SOLO, { role: "solo", readOnly: "No." }, { role: "pilot", spectators: 1 }, { role: "spectator", pilot }, { role: "spectator", pilot, readOnly: "No." }];
    expect(roles.map((r) => [isWatching(r), readOnlyOf(r)])).toEqual([[false, undefined], [true, "No."], [false, undefined], [true, undefined], [true, "No."]]);
    expect(roles.map((r) => [isTakenOver(roles[2], r), isTakenOver(r, roles[3])])).toEqual([[false, false], [false, false], [false, true], [true, false], [true, false]]);
    expect([1, 2].map(watchedLabel)).toEqual(["Watched from 1 other browser", "Watched from 2 other browsers"]);
  });

  it("the daemon's beat, the veil, and a session that comes back", () => {
    expect(['{"type":"heartbeat"}', '{"type":"role"}', "null", "7", "heartbeat"].map(isHeartbeatFrame)).toEqual([true, false, false, false, false]);
    expect([isVeiled("live", true, false), isVeiled("live", false, false), isVeiled("live", true, true), isVeiled("frozen", true, false), isVeiled("probing", true, false)]).toEqual([true, false, false, false, false]);
    const came = (was?: string, is?: string, from?: string | null, to?: string | null) => sessionCameBack({ status: was, startedAt: from }, { status: is, startedAt: to });
    expect([came("interrupted", "running"), came("failed", "awaiting_user"), came("running", "awaiting_user"), came("awaiting_user", "running"), came(undefined, "running"), came("running", "failed"), came("failed", undefined)]).toEqual([true, true, false, false, false, false, false]);
    // Restarted in place, it stays live: its start tells (CORE-653). An unknown one proves nothing.
    const [T1, T2] = ["11:49:22", "11:49:28"];
    expect([came("running", "running", T1, T2), came("awaiting_user", "running", T1, T2)]).toEqual([true, true]);
    expect([came("running", "running", T1, T1), came("running", "awaiting_user", T1, T1), came("awaiting_user", "running", T1, T1)]).toEqual([false, false, false]);
    expect([came("running", "running", null, T2), came("running", "running", T1, null), came("running", "running", undefined, T2), came("running", "running", T1)]).toEqual([false, false, false, false]);
    expect(came("running", "interrupted", T1, T2)).toBe(false);
  });

  it("why a terminal is refused", () => {
    const why = (status: number, body?: unknown) => refusalOfAccess(new ApiError("x", { status, body }));
    expect([why(403, { error: "operation_refused", sentence: "Not yours." }), why(404), why(500), refusalOfAccess(new Error("404"))]).toEqual(["Not yours.", "This terminal is not available to you.", null, null]);
  });
});

describe("what a terminal shows and is called", () => {
  it("the status beside its name", () => {
    const say = (mode: PaneMode, connected: boolean, status?: string, preserved?: boolean, as?: string) => {
      const { dotClass, statusLabel } = paneIndicator(mode, connected, status, preserved === undefined ? null : { content: "", preserved }, as);
      return `${statusLabel} (${dotClass})`;
    };
    expect([
      say("probing", true, "running"),
      say("frozen", true, "running", true),
      say("frozen", false, "completed", true, "set aside"),
      say("frozen", false, "completed", false),
      say("frozen", false, "completed"),
      say("live", false, "running"),
      ...["running", "awaiting_user", "stale", "completed", undefined].map((s) => say("live", true, s)),
    ]).toEqual([
      "reading pane… (bg-text-3)",
      "snapshot · session reaped (bg-text-3)",
      "snapshot · set aside (bg-text-3)",
      "no pane kept (bg-text-3)",
      "no pane kept (bg-text-3)",
      "disconnected (bg-text-3)",
      ...Array(3).fill("attached · live (animate-pulse bg-st-running)"),
      ...Array(2).fill("connected (bg-st-done)"),
    ]);
  });

  it("the statuses whose session is gone, so whose kept pane is asked for (#617)", () => {
    const statuses = ["pending", "running", "awaiting_user", "interrupted", "completed", "failed", "stopped", "stale", "skipped"];
    expect(statuses.filter((s) => REAPED_STATUSES.has(s))).toEqual(["completed", "failed", "stopped", "stale"]);
  });

  it("a kept pane loses the empty rows under its text (CORE-232)", () => {
    table(
      {
        "rows are joined for xterm": ["a\nb\r\nc", "a\r\nb\r\nc"],
        "empty rows inside stay": ["a\n\nb\n\n \n", "a\r\n\r\nb"],
        "colour resets are nothing to read": ["a\n\u001b[0m\u001b[m\u001b[39m \u001b[49m\n", "a"],
        "a painted row is": ["a\n\u001b[44m \u001b[0m\n", "a\r\n\u001b[44m \u001b[0m"],
        "nothing at all": ["\n \n", ""],
      },
      frozenPaneText,
    );
  });

  it("its title is the Run's name first, its chip the tmux session", () => {
    expect([runLabel(" Fix ", "r1"), runLabel("r1", "r1"), runLabel(" ", "r1"), runLabel(null), runLabel("Fix")]).toEqual(["Fix", null, null, null, "Fix"]);
    expect([terminalTitle(" Fix ", "Shell"), terminalTitle(" ", "Shell"), terminalTitle(null, "Shell")]).toEqual(["Fix › Shell", "Shell", "Shell"]);
    expect(([null, "copied", "failed"] as const).map((f) => [sessionChipLabel("s1", f), sessionCopyNotice(f)])).toEqual([
      ["tmux session: s1 (click to copy, for tmux attach -t)", null],
      ["Session name copied", "Session name copied"],
      ["Copy failed, tmux session: s1", "Copy failed"],
    ]);
  });

  it("its palette is one dark screen, readable in every colour (#759)", () => {
    const theme = terminalTheme();
    expect([theme.background, theme.black]).toEqual(["#0b0b0d", "#0b0b0d"]);
    expect(theme.selectionBackground).toMatch(/^rgba\(59, 130, 246,/);
    expect(TERMINAL_INK.filter((slot) => !theme[slot])).toEqual([]);
    expect((["foreground", "white"] as const).filter((slot) => contrastRatio(theme[slot], theme.background) < AA_TEXT)).toEqual([]);
  });

  it("enlarged terminals are counted, never below none", () => {
    const { opened, closed } = useTerminalOverlayStore.getState();
    const { result: open } = renderHook(() => useTerminalOverlayOpen());
    const seen = [opened, opened, closed, closed, closed, opened, closed].map((f) => (act(f), open.current));
    expect(seen).toEqual([true, true, true, false, false, true, false]);
  });
});

describe("the keyboard goes to the terminal a click opened (CORE-494)", () => {
  it("once, within 10 s, unless the person went elsewhere", () => {
    vi.useFakeTimers();
    document.body.innerHTML = '<button id="b"></button><input id="i"><div class="xterm"><textarea id="t"></textarea></div>';
    const el = (id: string) => document.getElementById(id)!;
    const button = el("b");
    const takes = (arm: () => void, meanwhile: () => void = () => {}) => {
      resetTerminalFocusIntent();
      (document.activeElement as HTMLElement).blur();
      button.focus();
      arm();
      meanwhile();
      return consumeTerminalFocus();
    };
    const click = (detail: number, currentTarget: EventTarget | null = button) => () => armTerminalFocusOnMouse({ detail, currentTarget });
    const late = (ms: number) => () => void vi.advanceTimersByTime(ms);
    expect({
      "no click": takes(() => {}),
      "a mouse click": takes(click(1)),
      "Enter on the button": takes(click(0)),
      "a click, the page took the focus": takes(click(1), () => button.blur()),
      "a click on nothing": takes(click(1, null)),
      "a click, then a field": takes(click(1), () => el("i").focus()),
      "a click, then another terminal": takes(click(1), () => el("t").focus()),
      "armed by code, then a field": takes(armTerminalFocus, () => el("i").focus()),
      "10 s later": takes(click(1), late(10_000)),
      "later still": takes(click(1), late(10_001)),
      "its button is gone": takes(click(1), () => (button.remove(), el("i").focus())),
      "the second terminal": consumeTerminalFocus(),
    }).toEqual({
      "no click": false,
      "a mouse click": true,
      "Enter on the button": false,
      "a click, the page took the focus": true,
      "a click on nothing": true,
      "a click, then a field": false,
      "a click, then another terminal": true,
      "armed by code, then a field": false,
      "10 s later": true,
      "later still": false,
      "its button is gone": true,
      "the second terminal": false,
    });
    document.body.innerHTML = "";
  });
});

describe("the id of this browser (#869)", () => {
  afterEach(() => (localStorage.clear(), resetPosteForTests()));

  it("is drawn once and shared by its tabs; a browser that keeps nothing has one for the page", () => {
    const drawn = posteId();
    expect(drawn).toMatch(/^[0-9A-Za-z]{16}$/);
    expect([posteId(), localStorage.getItem("pdo.poste")]).toEqual([drawn, drawn]);
    localStorage.setItem("pdo.poste", "another-tab_1");
    expect(posteId()).toBe("another-tab_1");
    for (const wrong of ["no spaces", "x".repeat(65), ""]) {
      localStorage.setItem("pdo.poste", wrong);
      expect([posteId(), localStorage.getItem("pdo.poste")]).toEqual([drawn, drawn]);
    }
    resetPosteForTests();
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("disabled");
    });
    const page = posteId();
    expect([page === drawn, posteId() === page, /^[0-9A-Za-z]{16}$/.test(page)]).toEqual([false, true, true]);
  });
});

describe("a hosted session in words", () => {
  it("its state, its kind, its folder", () => {
    const s = (state: string, end_reason: string | null = null) => ({ state, end_reason }) as HostedSession;
    expect([s("starting"), s("running"), s("awaiting_user"), s("ended", "exited"), s("ended", "terminated"), s("ended")].map((x) => [stateLabel(x), stateTone(x), isLive(x)])).toEqual([
      ["Starting", "running", true],
      ["Running", "running", true],
      ["Waiting for you", "awaiting", true],
      ["Exited", "skipped", false],
      ["Terminated", "skipped", false],
      ["Terminated", "skipped", false],
    ]);
    expect([kindLabel("agent"), kindLabel("shell")]).toEqual(["Agent", "Shell"]);
    expect([folderLabel({ folder: { kind: "home" }, cwd: "/h" }), folderLabel({ folder: { kind: "project_repo" }, cwd: "/r" })]).toEqual(["~", "/r"]);
  });

  it("how long since", () => {
    const now = Date.parse("2026-01-10T00:00:00Z");
    const [M, H, D] = [60, 3600, 86_400];
    const since = (seconds: number) => durationSince(new Date(now - seconds * 1000).toISOString(), now);
    expect([-5, 0, 59, M, 59 * M + 59, H, 2 * H + 14 * M, 24 * H - 1, D, 3 * D + 4 * H].map(since)).toEqual(["0 s", "0 s", "59 s", "1 min", "59 min", "1 h", "2 h 14 min", "23 h 59 min", "1 d", "3 d 4 h"]);
    expect(durationSince("soon")).toBe("");
    const journal = ["opened", "running", "configured"].map((kind, i) => ({ kind, at: `t${i}` }));
    expect([stateSince({ updated_at: "u" }, journal), stateSince({ updated_at: "u" }, [journal[0]]), stateSince({ updated_at: "u" }, [journal[2]])]).toEqual(["t1", "t0", "u"]);
    for (const kind of ["awaiting_user", "resumed", "terminated", "exited", "relaunched"]) expect(stateSince({ updated_at: "u" }, [...journal, { kind, at: "last" }])).toBe("last");
  });

  it("how a live artifact previews, and which is the newest", () => {
    const by: Record<string, string[]> = {};
    for (const path of "a.md A.MARKDOWN i.png i.jpg i.jpeg i.gif i.webp i.svg t.txt t.log t.json t.yaml t.yml t.csv t.toml t.xml t.diff t.patch t.sh t.py t.ts t.js t.rs d.x/Makefile .env z.zip a.md/b.pdf end.".split(" ")) (by[livePreview(path)] ??= []).push(path);
    expect(by).toEqual({
      markdown: ["a.md", "A.MARKDOWN"],
      image: ["i.png", "i.jpg", "i.jpeg", "i.gif", "i.webp", "i.svg"],
      text: ["t.txt", "t.log", "t.json", "t.yaml", "t.yml", "t.csv", "t.toml", "t.xml", "t.diff", "t.patch", "t.sh", "t.py", "t.ts", "t.js", "t.rs", "d.x/Makefile", ".env", "end."],
      none: ["z.zip", "a.md/b.pdf"],
    });
    const at = (...days: string[]) => newestModification(days.map((modified_at) => ({ path: "a", size: 1, modified_at })));
    expect([at(), at("never"), at("2026-01-02T00:00:00Z", "2026-01-03T00:00:00Z", "never", "2026-01-01T00:00:00Z")]).toEqual([null, null, "2026-01-03T00:00:00Z"]);
  });

  it("its configuration, as the agent control reads and writes it", () => {
    const floor = { harness: "claude", model: "opus", effort: null };
    const deep = { id: "deep", name: "Deep", harness: "pi", model: "m", effort: "high" } as AgentProfile;
    const custom = (harness: string, model: string | null, effort: string | null): AgentChoice => ({ mode: "custom", harness, model, effort });
    expect([choiceOf({}, floor), choiceOf({ prompt: "hi" }, floor), choiceOf({ harness: "pi" }, floor), choiceOf({ model: "m" }, floor), choiceOf({ effort: "low" }, floor)]).toEqual([
      { mode: "inherit" },
      { mode: "inherit" },
      custom("pi", null, null),
      custom("claude", "m", null),
      custom("claude", null, "low"),
    ]);
    const config = (choice: AgentChoice, prompt?: string | null) => configOf(choice, prompt, [deep], floor);
    expect([config({ mode: "inherit" }, "hi"), config({ mode: "inherit" }, ""), config({ mode: "profile", profile_id: "deep" }), config(custom("pi", null, null), "hi")]).toEqual([
      { prompt: "hi" },
      {},
      { harness: "pi", model: "m", effort: "high" },
      { harness: "pi", prompt: "hi" },
    ]);
  });
});

describe("the support agent's window", () => {
  const harness = (name: string, installed: boolean): HarnessOption => ({ name, installed, models: [], modelContexts: {}, efforts: [], hasEffort: true, version: null });
  const catalog: HarnessCatalog = { builtin: [harness("claude", true), harness("copilot", false)], descriptors: [harness("pi", true), harness("old", false)] };
  const profile = (id: string, name: string, h: string, model?: string, effort?: string) => ({ id, name, harness: h, model, effort }) as AgentProfile;
  const profiles = [profile("deep", "Deep", "claude", "opus", "high"), profile("default", "Default", "claude"), profile("gpt", "GPT", "copilot")];
  const of = (id: string): AgentChoice => ({ mode: "profile", profile_id: id });
  const pi = { mode: "custom", harness: "pi" } as AgentChoice;
  const copilot = { mode: "custom", harness: "copilot" } as AgentChoice;

  it("offers what is installed, and opens on the first that runs: last, mine, Default, any", () => {
    const kept = support.installedCatalog(catalog);
    expect([kept.builtin, kept.descriptors].map((hs) => hs.map((h) => h.name))).toEqual([["claude"], ["pi"]]);
    expect([of("deep"), of("gpt"), of("none"), pi, copilot, { mode: "inherit" } as AgentChoice, null].map((c) => support.isRunnable(c, profiles, catalog))).toEqual([true, false, false, true, false, false, false]);

    const opens = (last: AgentChoice | null, mine: string | null, among = profiles, on = catalog) => [support.initialChoice(last, among, on, mine), support.enterNote(last, among, on, mine, false)];
    const [LAST, MINE, SHOWN] = ["with the last choice", "with your default agent", "with the agent shown"].map((s) => `Enter: open ${s}`);
    expect([opens(of("deep"), null), opens(pi, "deep"), opens(of("gpt"), "deep"), opens(null, "gpt"), opens(null, null)]).toEqual([
      [of("deep"), LAST],
      [pi, LAST],
      [of("deep"), MINE],
      [of("default"), SHOWN],
      [of("default"), SHOWN],
    ]);
    expect(opens(null, null, [profiles[2], profiles[0]])[0]).toEqual(of("deep"));
    const on = (name: string) => ({ mode: "custom", harness: name, model: null, effort: null });
    expect([opens(null, null, [profiles[2]])[0], opens(null, null, [], { builtin: [], descriptors: catalog.descriptors })[0], opens(null, null, [], { builtin: [harness("claude", false)], descriptors: [] })[0]]).toEqual([on("claude"), on("pi"), null]);
    expect(support.enterNote(of("deep"), profiles, catalog, "deep", true)).toBe(SHOWN);
  });

  it("names a choice, and what it runs", () => {
    const read = (c: AgentChoice | null) => [support.choiceLabel(c, profiles), support.choiceCombination(c, profiles)];
    const runs = (h: string, model: string | null = null, effort: string | null = null) => ({ harness: h, model, effort });
    expect([of("deep"), of("none"), pi, { mode: "custom", harness: "pi", model: "m", effort: "low" } as AgentChoice, null].map(read)).toEqual([
      ["Deep", runs("claude", "opus", "high")],
      ["this agent", runs("claude")],
      ["pi", runs("pi")],
      ["pi", runs("pi", "m", "low")],
      ["this agent", runs("claude")],
    ]);
    expect([support.agentTag({ harness: "claude", model: null }), support.agentTag({ harness: "claude", model: "opus" })]).toEqual(["claude · default model", "claude · opus"]);
    expect(support.pipelineDoctorQuestion("ship-it")).toBe("/pipeline-doctor source pipeline : ship-it question : ");
  });

  it("its delays, and whether an answer is new", () => {
    expect([1800, 60, 90, 1, 0].map(support.idleDelay)).toEqual(["30 min", "1 min", "90 s", "1 s", "0 s"]);
    expect([60_000, 59_001, 59_000, 9_000, -5_000, 90_000].map(support.countdown)).toEqual(["0:60", "0:60", "0:59", "0:09", "0:00", "1:30"]);
    const wrote = (last_output_at: string | null, seen: string | null, alive = true) => support.hasNewAnswer({ alive, last_output_at }, seen);
    expect([wrote("t2", "t1"), wrote("t2", "t2"), wrote("t2", ""), wrote("t2", null), wrote("t2", "", false), wrote(null, ""), support.hasNewAnswer(null, "")]).toEqual([true, false, true, false, false, false, false]);
    const agent = { opened_at: "t0" } as never;
    expect([support.answerSeenKey({ session: "s", alive: true, agent }), support.answerSeenKey({ session: "s", alive: false, agent }), support.answerSeenKey({ session: "s", alive: true, agent: null })]).toEqual(["s@t0", null, null]);
  });
});
