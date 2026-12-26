import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { IterationInfo } from "../shared/generated/IterationInfo";
import type { NodeStatus } from "../shared/generated/NodeStatus";
import { type Asked, later, settle, Status } from "../test/daemon";
import { MODAL_FRAME_STORAGE_PREFIX } from "../shared/ui/kit/modalFrameMemory";
import { aroundEachPanel, at, click, copied, hint, iteration, key, look, open, panel, part, press, sent, settled, terms } from "../test/nodePanel";
import { hands } from "../test/terminals";

/** The terminal of the node panel: lifted over the app, its bar, and the files given to the agent through it. */
aroundEachPanel();

const S = "pdo-r1-impl-iter-1";
const pty = () => panel.socket(`/sessions/${S}/pty`);
const agrandir = { key: "Enter", ctrlKey: true, shiftKey: true };
const interactive = (over: Partial<IterationInfo> = {}) => ({ iterations: [iteration(1, { status: "running", completed_at: null, interactive: true, completion_released: false, ...over })] });
const large = () => screen.queryByTestId("terminal-fullsize");
const app = () => screen.getByTestId("app").dataset.panels;
const pdf = (name: string, size = 3) => {
  const file = new File(["pdf"], name, { type: "application/pdf" });
  Object.defineProperty(file, "size", { value: size });
  return file;
};
const drop = (el: Element, files: File[]) => {
  const dataTransfer = { files, types: ["Files"], items: files.map(() => ({ kind: "file" })) };
  fireEvent.dragEnter(el, { dataTransfer });
  fireEvent.dragOver(el, { dataTransfer });
  const over = look(document.body);
  fireEvent.drop(el, { dataTransfer });
  return over;
};

it("Expand lifts the same terminal over the app, with who it is and its Approve, and gives it the keyboard (#44)", async () => {
  const { node } = await open({ def: { name: "Implement" }, node: interactive() });
  expect(part("term-bar", true)).toEqual(["(no term-bar)"]);
  expect(app()).toBe("free");
  expect(await hint(screen.getByTestId("term-expand"))).toEqual(["Expand terminal (Ctrl+Shift+Enter)"]);
  await press("Expand terminal");
  expect(await hint(screen.getByTestId("term-expand"))).toEqual(["Collapse terminal (Ctrl+Shift+Enter)"]);
  expect(look(document.body, true)).toEqual([
    "<loader-circle: Running> Running",
    "Implement‹Implement · impl›",
    "<repeat> Iteration 1‹Iteration› [9h 0m total] [<copy> Copy node id]",
    "[<rotate-ccw> Retry] [<square> Stop]",
    "[on <square-terminal> Terminal] [<messages-square> Conversation]",
    "<loader-circle: Running> Add a cart › Implement <repeat> Iteration 1‹Iteration› [<terminal> tmux session: pdo-r1-impl-iter-1 (click to copy, for tmux attach -t)] attached · live [<check>Approve] [<chevron-down> Approve options] [<file-up> Import files into this node] [off <copy> Copy selection] [<minimize2> Collapse terminal] [<external-link> Detach to OS terminal]",
    "---",
    "[on <arrow-left-right> I/O]‹Inputs, outputs, prompt› [<message-square> Transcript]‹Transcript›",
    "[<check>Approve] [<chevron-down> Approve options]",
    "[<chevron-down> Properties]",
    "Status‹Status› <loader-circle: Running>Running‹Running›",
    "Session‹Session› pdo-r1-impl-iter-1‹pdo-r1-impl-iter-1›",
    "Started‹Started› 9 h ago",
    "[<chevron-right> Prompt]",
  ]);
  expect([document.activeElement === terms.last.textarea, app()]).toEqual([true, "locked"]);
  // A window over the page, all of it but a margin.
  expect([large()!.getAttribute("role"), large()!.className, screen.getByTestId("terminal-overlay-backdrop").className]).toEqual(["dialog", expect.stringMatching(/^fixed inset-4 z-/), "fixed inset-0 z-40"]);
  const frame = () => [large()!.getAttribute("aria-label"), large()!.dataset.status, large()!.style.borderColor, large()!.style.boxShadow, ...part("term-identity")];
  const frames: Record<string, unknown> = {};
  for (const status of ["running", "awaiting_user", "failed", "stale", "completed"] as const) {
    await node({ status });
    frames[status] = [...frame(), ...part("approve")];
  }
  expect(frames).toEqual({
    "running": [
      "Terminal of Implement",
      "running",
      "color-mix(in oklab, var(--color-st-running) 50%, var(--line))",
      "0 30px 80px var(--shadow)",
      "<loader-circle: Running> Add a cart › Implement <repeat> Iteration 1",
      "[<check>Approve] [<chevron-down> Approve options]",
    ],
    "awaiting_user": [
      "Terminal of Implement",
      "awaiting_user",
      "color-mix(in oklab, var(--color-st-await) 50%, var(--line))",
      "0 0 0 3px color-mix(in srgb, var(--color-st-await) 18%, transparent), 0 30px 80px var(--shadow)",
      "<circle-question-mark: Awaiting you> Add a cart › Implement <repeat> Iteration 1",
      "[<check>Approve] [<chevron-down> Approve options]",
    ],
    "failed": [
      "Terminal of Implement",
      "failed",
      "color-mix(in oklab, var(--color-st-failed) 50%, var(--line))",
      "0 30px 80px var(--shadow)",
      "<circle-x: Failed> Add a cart › Implement <repeat> Iteration 1",
      "[<check>Approve] [<chevron-down> Approve options]",
    ],
    "stale": [
      "Terminal of Implement",
      "stale",
      "color-mix(in oklab, var(--color-st-skipped) 50%, var(--line))",
      "0 30px 80px var(--shadow)",
      "<clock: Stale> Add a cart › Implement <repeat> Iteration 1",
      "(no approve)",
    ],
    "completed": [
      "Terminal of Implement",
      "completed",
      "color-mix(in oklab, var(--color-st-done) 50%, var(--line))",
      "0 30px 80px var(--shadow)",
      "<circle-check: Completed> Add a cart › Implement <repeat> Iteration 1",
      "(no approve)",
    ],
  });
  await press("Collapse terminal");
  expect([large(), app()]).toEqual([null, "free"]);
  // One terminal, one connection, whatever the way in and out.
  expect([panel.sockets.filter((s) => s.path.includes("/pty")).length, terms.all.length]).toEqual([1, 1]);
});

it("the terminal names what one looks at: the Run when it has a name, the node by its id without one (Identité du terminal)", async () => {
  const { run, node } = await open({ run: { name: "r1" }, def: { name: undefined } });
  const names: unknown[] = [];
  const now = async () => {
    await press("Expand terminal");
    names.push([part("term-identity").join(), large()!.getAttribute("aria-label")]);
    await press("Collapse terminal");
  };
  await now();
  await run({ name: "  " });
  await now();
  await run({ name: " Add a cart " });
  await now();
  await node({ iter: 3, iterations: [iteration(1), iteration(3, { status: "running", completed_at: null })] });
  await now();
  expect(names).toEqual([
    ["<loader-circle: Running> impl <repeat> Iteration 1", "Terminal of impl"],
    ["<loader-circle: Running> impl <repeat> Iteration 1", "Terminal of impl"],
    ["<loader-circle: Running> Add a cart › impl <repeat> Iteration 1", "Terminal of impl"],
    ["<loader-circle: Running> Add a cart › impl <repeat> Iteration 3", "Terminal of impl"],
  ]);
});

it("the enlarged terminal's ways out: its button, Escape and a click beside it; the agent keeps its own keys", async () => {
  await open();
  const term = () => terms.last;
  const reached: string[] = [];
  const listen = (e: KeyboardEvent) => reached.push(e.key);
  document.addEventListener("keydown", listen);
  const enlarge = () => press("Expand terminal");
  // Escape in the terminal interrupts the agent; outside, it closes, and no other key goes to the app.
  await enlarge();
  hands.press(term(), "Escape");
  await settled();
  expect([large() !== null, pty().received.slice(-1)]).toEqual([true, ['"\\u001b"']]);
  reached.length = 0;
  act(() => screen.getByTestId("term-expand").focus());
  for (const k of ["n", "Delete"]) await key({ key: k });
  expect([reached, large() !== null]).toEqual([[], true]);
  expect([await key({ key: "Escape" }), large(), reached]).toEqual([false, null, []]);
  await key({ key: "n" });
  expect(reached).toEqual(["n"]);

  // The press and the release both beside it: a selection released there closes nothing.
  const beside = () => screen.getByTestId("terminal-overlay-backdrop");
  await enlarge();
  fireEvent.pointerDown(term().element!);
  fireEvent.pointerUp(beside());
  expect(large()).not.toBeNull();
  fireEvent.pointerDown(beside());
  fireEvent.pointerDown(term().element!);
  fireEvent.pointerUp(beside());
  expect(large()).not.toBeNull();
  fireEvent.pointerUp(beside());
  expect(large()).not.toBeNull();
  fireEvent.pointerDown(beside());
  fireEvent.pointerUp(beside());
  expect(large()).toBeNull();
  document.removeEventListener("keydown", listen);
});

it("Ctrl+Shift+Enter enlarges and brings back, from the page and from the agent's input alike (CORE-425)", async () => {
  const { props, node, reopen } = await open();
  const steps: boolean[] = [];
  const go = async (on: Element | Window = document.body) => (await key(agrandir, on), await settled(), steps.push(large() !== null));
  await go();
  await go();
  await go(terms.last.textarea!);
  const before = pty().received.length;
  await go(terms.last.textarea!);
  expect([steps, pty().received.length - before]).toEqual([[true, false, true, false], 0]);
  // A minimized terminal too; nothing without a session, under another tab of the pane, nor without a node.
  await node({ status: "pending" });
  await go();
  await reopen({ status: "completed" });
  await go();
  await reopen({ status: "running" });
  screen.getByTestId("app").hidden = true;
  await go();
  screen.getByTestId("app").hidden = false;
  await props({ selectedNodeId: null });
  expect(await key(agrandir, document.body)).toBe(true);
  await go();
  expect(steps.slice(4)).toEqual([false, true, false, false]);
});

it("a session that ends keeps its enlarged terminal; choosing the node again opens it in the panel", async () => {
  const { node, reopen } = await open();
  await press("Expand terminal");
  await node({ status: "completed", completed_at: at("09:59") });
  expect([large() !== null, ...part("term-restore")]).toEqual([true, "(no term-restore)"]);
  await reopen({ status: "running" });
  expect([large(), app()]).toEqual([null, "free"]);
});

it("Restart clean, which leaves the node running, takes its terminal to the new session (CORE-653)", async () => {
  const lap2 = (started_at: string) => ({ iter: 2, started_at, iterations: [iteration(1), iteration(2, { status: "running", started_at: null, completed_at: null })] });
  const { node } = await open({ node: lap2(at("09:50")) });
  const sockets = () => panel.sockets.map((socket) => socket.path.replace(/\?.*/, "")).filter((path) => /pty/.test(path));
  const before = sockets();
  act(() => panel.socket("/sessions/pdo-r1-impl-iter-2/pty").end(1000));
  await settle(2000);
  const fallen = sockets();
  await node(lap2(at("09:55")));
  // Still shown on the same lap, under the same name: only its start changed.
  const again = "/sessions/pdo-r1-impl-iter-2/pty";
  expect([before, fallen, sockets()]).toEqual([[again], [again], [again, again]]);
});

it("Approve in the enlarged bar goes the panel's way, and says its refusal under the bar", async () => {
  const out = { port: "out", repeated: false, port_type: "markdown" as const, files: [], missing: true };
  const { node } = await open({ node: interactive(), io: { outputs: [out] } });
  await press("Expand terminal");
  const bar = () => within(large()!);
  const said = () => part("term-gesture-popover", true);
  const more = async () => (fireEvent.click(bar().getByRole("button", { name: "Approve options" })), await settled(), look(screen.getByRole("menu")));
  const less = async () => (fireEvent.click(bar().getByRole("button", { name: "Approve options" })), settled());
  const auto = async () => (await more(), fireEvent.click(within(screen.getByRole("menu")).getByText(/Auto-approve/)), settled());
  expect([look(bar().getByTestId("term-approve")), await hint(bar().getByTestId("term-approve-btn")), await more()]).toEqual([
    ["[off <check>Approve] [<chevron-down> Approve options]"],
    ["Missing outputs: out"],
    ["[<lock-open> Auto-approve when ready]"],
  ]);
  await less();

  panel.on("GET /runs/*/nodes/*/io", { inputs: [], outputs: [], live: [] });
  await settle(2000);
  panel.on("POST /runs/*/commands", new Status(409, { error: "missing_outputs", message: "out is missing", recoverable: true, missing: ["out"] }));
  fireEvent.click(bar().getByTestId("term-approve-btn"));
  await settled();
  expect(said()).toEqual([
    "<circle-question-mark> Refused, still your turn — out is missing‹Refused, still your turn · out is missing · fix the above, then approve again›",
    "Missing outputs: out",
  ]);
  fireEvent.pointerDown(screen.getByTestId("term-gesture-popover").firstElementChild!);
  expect(said()).not.toEqual(["(no term-gesture-popover)"]);
  fireEvent.pointerDown(terms.last.element!);
  expect(said()).toEqual(["(no term-gesture-popover)"]);

  panel.on("POST /runs/*/nodes/*/release", new Status(409, { error: "session_gone", message: "the session is gone", recoverable: false }));
  await auto();
  expect(said()).toEqual([
    "<circle-x> Auto-approve refused — the session is gone‹Auto-approve refused · the session is gone · Retry the node, then choose Auto-approve when ready again.›",
  ]);
  const { answer, release } = later({ ok: true });
  panel.on("POST /runs/*/nodes/*/release", answer);
  await auto();
  expect(said()).toEqual(["<circle-arrow-right> Arming auto-approve…‹Arming auto-approve…›"]);
  release();
  await settled();
  await node(interactive({ completion_released: true }));
  expect(said()).toEqual([
    "<loader-circle> Auto-approve armed — the agent completes when ready‹Auto-approve armed · the agent completes when ready · Tell the agent in the terminal that you are done; Approve still forces it.›",
  ]);
  await press("Collapse terminal");
  await press("Expand terminal");
  expect([said(), await more()]).toEqual([["(no term-gesture-popover)"], ["[off on <check> <lock-open> Auto-approve when ready]"]]);
  await less();
  expect(sent()).toEqual([
    "POST /runs/r1/commands {\"kind\":\"mark_node_done\",\"node_id\":\"impl\",\"iter\":1}",
    "POST /runs/r1/nodes/impl/release {\"iter\":1}",
    "POST /runs/r1/nodes/impl/release {\"iter\":1}",
  ]);
});

it("files dropped on the terminal are imported, then named to the agent without pressing Enter", async () => {
  await open({ node: { iter: 2, iterations: [iteration(1), iteration(2, { status: "running", completed_at: null })] } });
  const pane = () => terms.last.element!;
  expect(drop(pane(), [pdf("spec.pdf", 1536), pdf("notes", 0)]).filter((line) => !look().includes(line))).toEqual([
    "Drop to import 2 files into this node",
    "You review them before anything is written",
  ]);
  const modal = () => part("import-files-modal", true);
  await settled();
  expect(modal()).toEqual([
    "<file-up>",
    "Import files into impl‹Import files into impl›",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "Never committed, removed with the Run.",
    "[Choose files…] or drop them here 2 KB / 50.0 MB {: ()}",
    "PDF spec.pdf 2 KB [<x> Remove spec.pdf]",
    "FILE notes 0 B [<x> Remove notes]",
    "[Cancel] [Import 2 files]",
  ]);
  // More files, one replaced, one taken away; the same name twice is the last one picked.
  const input = screen.getByTestId<HTMLInputElement>("import-input");
  const pickers = vi.spyOn(input, "click").mockImplementation(() => {});
  await press("Choose files…");
  expect(pickers).toHaveBeenCalledTimes(1);
  fireEvent.change(input, { target: { files: [pdf("spec.pdf", 2 * 1024 * 1024), pdf("a.tar.gz", 90 * 1024 * 1024)] } });
  await settled();
  expect(modal()).toEqual([
    "<file-up>",
    "Import files into impl‹Import files into impl›",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "Never committed, removed with the Run.",
    "[Choose files…] or drop them here 92.0 MB / 50.0 MB {: ()}",
    "PDF spec.pdf 2.0 MB [<x> Remove spec.pdf]",
    "FILE notes 0 B [<x> Remove notes]",
    "GZ a.tar.gz 90.0 MB [<x> Remove a.tar.gz]",
    "92.0 MB is over the limit of 50.0 MB per import. Raise max_attachments_mb in Settings or import less.",
    "[Cancel] [off Import 3 files]",
  ]);
  // Over the window, it says how many it would add.
  const over = (files: File[]) => {
    const dataTransfer = { files, types: ["Files"], items: files.map(() => ({ kind: "file" })) };
    fireEvent.dragEnter(screen.getByTestId("import-files-modal"), { dataTransfer });
    const said = look(document.body).filter((line) => line.startsWith("Drop to add"));
    fireEvent.dragLeave(screen.getByTestId("import-files-modal"), { dataTransfer });
    return said;
  };
  expect([over([pdf("a")]), over([pdf("a"), pdf("b")])]).toEqual([["Drop to add 1 file"], ["Drop to add 2 files"]]);
  expect(drop(screen.getByTestId("import-files-modal"), [pdf("big.bin", 20 * 1024 * 1024)]).slice(-3)).toEqual([
    "Session pdo-r1-impl-iter-2",
    "Started 8 h ago",
    "[<chevron-right> Prompt]",
  ]);
  await settled();
  expect(modal()).toEqual([
    "<file-up>",
    "Import files into impl‹Import files into impl›",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "Never committed, removed with the Run.",
    "[Choose files…] or drop them here 112.0 MB / 50.0 MB {: ()}",
    "PDF spec.pdf 2.0 MB [<x> Remove spec.pdf]",
    "FILE notes 0 B [<x> Remove notes]",
    "GZ a.tar.gz 90.0 MB [<x> Remove a.tar.gz]",
    "BIN big.bin 20.0 MB [<x> Remove big.bin]",
    "112.0 MB is over the limit of 50.0 MB per import. Raise max_attachments_mb in Settings or import less.",
    "[Cancel] [off Import 4 files]",
  ]);
  await press("Remove a.tar.gz");
  await press("Remove notes");

  // Refused, then slow: nothing closes the window meanwhile.
  panel.on("POST /runs/*/nodes/*/attachments", new Status(413, { error: "attachments_too_large", message: "22 MB is over the limit" }));
  await press("Import 2 files");
  expect(part("import-error")).toEqual(["<circle-alert> 22 MB is over the limit"]);
  let given: unknown[] = [];
  const { answer, release } = later({ files: [{ name: "spec.pdf", path: ".pdo/attachments/spec-2.pdf" }, { name: "big.bin", path: ".pdo/attachments/big.bin" }] });
  panel.on("POST /runs/*/nodes/*/attachments", ({ body }: Asked) => ((given = [...(body as FormData).entries()].map(([field, file]) => [field, (file as File).name])), answer()));
  await press("Import 2 files");
  expect(modal().slice(-6)).toEqual([
    "[<maximize2> Expand] [off <x> Close import]",
    "Never committed, removed with the Run.",
    "[off Choose files…] or drop them here 22.0 MB / 50.0 MB {: ()}",
    "PDF spec.pdf 2.0 MB [off <x> Remove spec.pdf]",
    "BIN big.bin 20.0 MB [off <x> Remove big.bin]",
    "[off Cancel] [off Importing…]",
  ]);
  await key({ key: "Escape" });
  fireEvent.click(screen.getByTestId("import-files-backdrop"));
  release();
  await settled();
  expect(modal()).toEqual([
    "<file-up>",
    "Import files into impl‹Import files into impl›",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "2 files imported. Give the agent this text:",
    "I imported a file for you: `.pdo/ attachments/ spec-2.pdf` (path relative to the worktree root).",
    "I imported a file for you: `.pdo/ attachments/ big.bin` (path relative to the worktree root).",
    "[<copy> Copy text]‹Copy text›",
    "[Done] [<send>Copy & send to terminal]‹Writes the text into the agent's input without submitting it, and copies it›",
  ]);
  const phrases = screen.getAllByTestId("import-phrase");
  expect(phrases[0].innerHTML).toContain("<span>.pdo/<wbr></span><span>attachments/<wbr></span><span>spec-2.pdf</span>");
  await click("import-copy");
  expect([copied, screen.getByTestId("import-copy").title, screen.getByTestId("import-copy").dataset.feedback]).toEqual([[phrases.map((p) => p.textContent).join(" ")], "Copied", "copied"]);
  await settle(1500);
  expect(screen.getByTestId("import-copy").title).toBe("Copy text");

  // The write fails: the text is in the clipboard. Another browser pilots: take control. Then it goes.
  panel.on("POST /runs/*/nodes/*/terminal-text", new Status(500, { message: "tmux is gone" }));
  await press("Copy & send to terminal");
  expect([copied.length, ...part("import-send-failed")]).toEqual([
    2,
    "Could not write into the terminal (tmux is gone). The text is in your clipboard: paste it in the terminal.",
  ]);
  navigator.clipboard.writeText = async () => Promise.reject(new Error("denied"));
  await click("import-copy");
  expect([screen.getByTestId("import-copy").title, screen.getByTestId("import-copy").dataset.feedback]).toEqual(["Copy failed", "failed"]);
  await press("Copy & send to terminal");
  expect(part("import-send-failed")).toEqual(["Could not write into the terminal (tmux is gone)."]);
  const control: string[] = [];
  window.addEventListener("pdo:take-control", (e) => control.push((e as CustomEvent).detail.session));
  panel.on("POST /runs/*/nodes/*/terminal-text", new Status(409, { error: "not_pilot", pilot: { type: "user", id: "ada", name: "Ada" } }));
  await press("Copy & send to terminal");
  expect(look(document.body).slice(-4)).toEqual([
    "<circle-alert> Sending to terminal failed: tmux is gone [<x> Dismiss]",
    "<circle-alert> Sending to terminal failed: tmux is gone [<x> Dismiss]",
    "<circle-alert> Sending to terminal failed: not_pilot [<x> Dismiss]",
    "<triangle-alert> Not sent to impl: pilots this terminal. Take control to write into the agent's input. [Take control] [<x> Dismiss]",
  ]);
  await press("Take control");
  panel.on("POST /runs/*/nodes/*/terminal-text", new Status(409, { error: "not_pilot" }));
  await press("Copy & send to terminal");
  expect(look(document.body).slice(-4)).toEqual([
    "<circle-alert> Sending to terminal failed: tmux is gone [<x> Dismiss]",
    "<circle-alert> Sending to terminal failed: not_pilot [<x> Dismiss]",
    "<circle-alert> Sending to terminal failed: not_pilot [<x> Dismiss]",
    "<triangle-alert> Not sent to impl: Another browser pilots this terminal. Take control to write into the agent's input. [Take control] [<x> Dismiss]",
  ]);
  panel.on("POST /runs/*/nodes/*/terminal-text", { ok: true });
  await press("Copy & send to terminal");
  expect([...modal(), document.activeElement === terms.last.textarea]).toEqual(["(no import-files-modal)", true]);
  expect([given, sent(), control]).toEqual([
    [["files", "spec.pdf"], ["files", "big.bin"]],
    [
      "POST /runs/r1/nodes/impl/attachments?iter=2 {}",
      "POST /runs/r1/nodes/impl/attachments?iter=2 {}",
      "POST /runs/r1/nodes/impl/terminal-text {\"iter\":2,\"text\":\"I imported a file for you: `.pdo/attachments/spec-2.pdf` (path relative to the worktree root). I imported a file for you: `.pdo/attachments/big.bin` (path relative to the worktree root).\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/terminal-text {\"iter\":2,\"text\":\"I imported a file for you: `.pdo/attachments/spec-2.pdf` (path relative to the worktree root). I imported a file for you: `.pdo/attachments/big.bin` (path relative to the worktree root).\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/terminal-text {\"iter\":2,\"text\":\"I imported a file for you: `.pdo/attachments/spec-2.pdf` (path relative to the worktree root). I imported a file for you: `.pdo/attachments/big.bin` (path relative to the worktree root).\",\"poste\":\"poste-A\"}",
      "POST /actors/display {\"actors\":[{\"type\":\"user\",\"id\":\"ada\",\"name\":\"Ada\"}]}",
      "POST /runs/r1/nodes/impl/terminal-text {\"iter\":2,\"text\":\"I imported a file for you: `.pdo/attachments/spec-2.pdf` (path relative to the worktree root). I imported a file for you: `.pdo/attachments/big.bin` (path relative to the worktree root).\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/impl/terminal-text {\"iter\":2,\"text\":\"I imported a file for you: `.pdo/attachments/spec-2.pdf` (path relative to the worktree root). I imported a file for you: `.pdo/attachments/big.bin` (path relative to the worktree root).\",\"poste\":\"poste-A\"}",
    ],
    ["pdo-r1-impl-iter-2"],
  ]);
});

it("the Import button opens the file picker at once, and the window keeps the keyboard until it closes", async () => {
  await open();
  const clicked: string[] = [];
  vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(function (this: HTMLInputElement) {
    clicked.push(this.dataset.testid ?? "?");
  });
  await press("Expand terminal");
  await click("term-import");
  expect(clicked).toEqual(["import-input"]);
  expect(part("import-files-modal")).toEqual([
    "<file-up>",
    "Import files into impl",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "Never committed, removed with the Run.",
    "[Choose files…] or drop them here {: ()}",
    "[Cancel] [off Import]",
  ]);
  // Tab goes round in the window, even from the page under it.
  const box = screen.getByTestId("import-files-modal");
  const buttons = within(box).getAllByRole("button").filter((b) => !(b as HTMLButtonElement).disabled);
  act(() => buttons.at(-1)!.focus());
  await key({ key: "Tab" });
  const first = document.activeElement?.textContent || document.activeElement?.getAttribute("aria-label");
  act(() => terms.last.textarea!.focus());
  await key({ key: "Tab" });
  expect([first, box.contains(document.activeElement)]).toEqual(["Cancel", true]);
  // Escape closes the window, not the terminal under it; its shortcut enlarges the window, not the terminal.
  const size = () => box.className;
  const before = size();
  await key(agrandir, document.body);
  expect([size() === before, large() !== null]).toEqual([false, true]);
  expect(JSON.parse(localStorage.getItem(`${MODAL_FRAME_STORAGE_PREFIX}import-files`)!)).toMatchObject({ maximised: true });
  await key(agrandir, document.body);
  expect([size(), box.className]).toEqual([before, expect.stringContaining("d-framed--l")]);
  await key({ key: "Escape" }, document.body);
  expect([part("import-files-modal"), large() !== null]).toEqual([["(no import-files-modal)"], true]);
  const ways = { Cancel: () => press("Cancel"), Close: () => press("Close import"), beside: async () => (fireEvent.pointerDown(screen.getByTestId("import-files-backdrop")), fireEvent.pointerUp(screen.getByTestId("import-files-backdrop")), fireEvent.click(screen.getByTestId("import-files-backdrop")), settled()) };
  for (const [way, close] of Object.entries(ways)) {
    await click("term-import");
    expect([way, part("import-files-modal").length > 1]).toEqual([way, true]);
    await close();
    expect([way, part("import-files-modal"), large() !== null]).toEqual([way, ["(no import-files-modal)"], true]);
  }
  expect(document.activeElement).toBe(terms.last.textarea);
});

it("keeps the files picked while the page is busy, though the picker's list is emptied at once", async () => {
  await open();
  await click("term-import");
  const input = screen.getByTestId("import-input") as HTMLInputElement;
  // As a browser has it, the list is the input's own: emptying its value empties it.
  let list: File[] = [];
  Object.defineProperty(input, "files", { configurable: true, get: () => list });
  Object.defineProperty(input, "value", { configurable: true, get: () => "", set: () => list.splice(0) });
  // Both in one turn of the page, which draws neither before the end of it.
  act(() => {
    for (const name of ["first.pdf", "second.pdf"]) {
      list = [pdf(name)];
      fireEvent.change(input);
    }
  });
  expect(part("import-files-modal").slice(-4)).toEqual([
    "[Choose files…] or drop them here 6 B / 50.0 MB {: ()}",
    "PDF first.pdf 3 B [<x> Remove first.pdf]",
    "PDF second.pdf 3 B [<x> Remove second.pdf]",
    "[Cancel] [Import 2 files]",
  ]);
});

it("the limit of an import is the instance's; a browser that watches imports but does not send", async () => {
  await open();
  panel.on("GET /settings", { max_attachments_mb: { effective: 1, stored: 1, default: 100 } });
  drop(terms.last.element!, [pdf("a.pdf", 1024 * 1024 + 1)]);
  await settled();
  expect(part("import-files-modal")).toEqual([
    "<file-up>",
    "Import files into impl",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "Never committed, removed with the Run.",
    "[Choose files…] or drop them here 1.0 MB / 1.0 MB {: ()}",
    "PDF a.pdf 1.0 MB [<x> Remove a.pdf]",
    "1.0 MB is over the limit of 1.0 MB per import. Raise max_attachments_mb in Settings or import less.",
    "[Cancel] [off Import]",
  ]);
  await press("Cancel");
  pty().say({ type: "role", role: "spectator", pilot: { cols: 80, rows: 24 } });
  await settled();
  drop(terms.last.element!, [pdf("a.pdf")]);
  await settled();
  panel.on("POST /runs/*/nodes/*/attachments", { files: [{ name: "a.pdf", path: ".pdo/attachments/a.pdf" }] });
  await press("Import");
  expect(part("import-files-modal", true)).toEqual([
    "<file-up>",
    "Import files into impl‹Import files into impl›",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "1 file imported. Give the agent this text:",
    "I imported a file for you: `.pdo/ attachments/ a.pdf` (path relative to the worktree root).",
    "[<copy> Copy text]‹Copy text›",
    "Another browser has control of the terminal: take control with the ✋ icon to send the text, or copy it.",
    "[Done] [<send>Copy & send to terminal]‹Another browser has control of the terminal: take control with the ✋ icon to send the text, or copy it.›",
  ]);
  await press("Done");
  expect(part("import-files-modal")).toEqual(["(no import-files-modal)"]);
});

it("files go to a live session only: the button says why not, and an archived Run has none", async () => {
  const { node, run, reopen } = await open();
  const says: Record<string, unknown> = {};
  const button = () => screen.queryByTestId("term-import");
  for (const status of ["running", "awaiting_user", "stale", "failed", "completed", "interrupted"] as NodeStatus[]) {
    await node({ status });
    says[status] = [button()!.getAttribute("aria-label"), button()!.getAttribute("aria-disabled")];
  }
  expect(says).toEqual({
    "running": ["Import files into this node", null],
    "awaiting_user": ["Import files into this node", null],
    "stale": ["This node has no live session: files can only be imported into a node that is running.", "true"],
    "failed": ["This node has no live session: files can only be imported into a node that is running.", "true"],
    "completed": ["This node has no live session: files can only be imported into a node that is running.", "true"],
    "interrupted": ["This node has no live session: files can only be imported into a node that is running.", "true"],
  });
  fireEvent.click(button()!);
  expect(part("import-files-modal")).toEqual(["(no import-files-modal)"]);
  await reopen({ status: "running", iter: 2, iterations: [iteration(1, { status: "running" }), iteration(2, { status: "running", completed_at: null })] });
  // The iteration on screen changes while the window is open: it says so and imports no more.
  drop(terms.last.element!, [pdf("a.pdf")]);
  await settled();
  await node({ status: "completed", iterations: [iteration(1), iteration(2)] });
  expect(part("import-files-modal")).toEqual([
    "<file-up>",
    "Import files into impl",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close import]",
    "<circle-alert> This node has no live session: files can only be imported into a node that is running.",
    "Never committed, removed with the Run.",
    "[off Choose files…] or drop them here 3 B / 50.0 MB {: ()}",
    "PDF a.pdf 3 B [<x> Remove a.pdf]",
    "[Cancel] [off Import]",
  ]);
  await press("Cancel");
  await reopen({ status: "running", iter: 2, iterations: [iteration(1, { status: "running", completed_at: null }), iteration(2, { status: "running", completed_at: null })] });
  fireEvent.click(screen.getByRole("button", { name: /^Iteration/ }));
  await settled();
  fireEvent.click(screen.getByTestId("iter-option-1"));
  await settled();
  expect(button()!.getAttribute("aria-label")).toEqual("Only the current iteration (iter 2) has a live session: switch to it to import files.");
  await run({ status: "archived" });
  expect(button()).toBeNull();
  drop(terms.last.element!, [pdf("a.pdf")]);
  await settled();
  expect(part("import-files-modal")).toEqual(["(no import-files-modal)"]);
});
