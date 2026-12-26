#!/usr/bin/env node
// A `claude` that costs nothing and does as its prompt says, for the browser tests.
//
// PDO meets it where it meets the real one: the binary found on the PATH, the argv, the
// prompt box on screen (`❯` between two rules), the transcript under `~/.claude/projects`,
// the hooks of `--settings`. Only the thinking is replaced: the agent plays the ````act
// block of its prompt, a bash script run in its working folder with these gestures added:
//
//   say <text>                     a message of the agent
//   run <command>                  a Bash tool call, its output on screen; keeps its exit code
//   output <port> [text]           writes the declared output (the text, else stdin)
//   folder <port>                  prints the folder of an image or files output
//   input <port>                   prints what the input holds, each file in turn
//   item                           prints the item of the list this lap of a fan-out is about
//   ask <question> [option…]       `pdo wait-user`, then waits: the answer is in $ANSWER
//   fullscreen                     a full-screen program that shows each key it gets, until « q »
//   gate <name>                    works until the test opens the gate (world/daemon.ts)
//   lap                            prints the iteration of the node
//
// A message typed later is a new turn: its own ````act block, else a manager's answers to
// the review comments it holds, else « Understood. ».

import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const HELP = `Usage: claude [options] [command] [prompt]

Options:
  --effort <level>                      Effort level for the current session
                                        (low, medium, high, xhigh, max)
  --model <model>                       Model for the current session. Provide
                                        an alias for the latest model (e.g.
                                        'fable', 'opus', or 'sonnet') or a
                                        model's full name (e.g.
                                        'claude-fable-5').
`;

const argv = process.argv.slice(2);
if (argv.includes("--version")) {
  console.log("2.1.400 (Claude Code)");
  process.exit(0);
}
if (argv.includes("--help")) {
  process.stdout.write(HELP);
  process.exit(0);
}

const flags = {};
const positional = [];
for (let i = 0; i < argv.length; i++) {
  if (["--model", "--effort", "--settings", "--session-id", "--resume"].includes(argv[i])) flags[argv[i]] = argv[++i];
  else if (argv[i] === "--continue" || argv[i] === "--dangerously-skip-permissions") flags[argv[i]] = true;
  else positional.push(argv[i]);
}
const MODEL = { opus: "claude-opus-5", sonnet: "claude-sonnet-5", fable: "claude-fable-5" }[flags["--model"]] ?? flags["--model"] ?? "claude-opus-5";

// ---- the transcript, as Claude Code writes it ----

const project = path.join(
  process.env.HOME,
  ".claude",
  "projects",
  process.cwd().replace(/[^A-Za-z0-9]/g, "-"),
);
fs.mkdirSync(project, { recursive: true });
/** `--continue`: the last conversation of the folder. */
function lastSession() {
  const files = fs.readdirSync(project).filter((name) => name.endsWith(".jsonl"));
  const at = (name) => fs.statSync(path.join(project, name)).mtimeMs;
  return files.sort((a, b) => at(b) - at(a))[0]?.replace(/\.jsonl$/, "");
}
const sessionId = flags["--session-id"] ?? flags["--resume"] ?? (flags["--continue"] && lastSession()) ?? randomUUID();
const transcript = path.join(project, `${sessionId || randomUUID()}.jsonl`);

function record(type, message, more = {}) {
  const line = { type, timestamp: new Date().toISOString(), uuid: randomUUID(), sessionId, cwd: process.cwd(), ...more, message };
  fs.appendFileSync(transcript, `${JSON.stringify(line)}\n`);
}
const heard = (text) => record("user", { role: "user", content: text });
/** One message of the agent. Every one costs the same: 10,000 tokens read, 2,000 written. */
const spoke = (block) =>
  record("assistant", {
    id: `msg_${randomUUID()}`,
    role: "assistant",
    model: MODEL,
    content: [block],
    usage: { input_tokens: 10_000, output_tokens: 2_000, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 },
  });
/** A tool is announced, and paid for, before it runs. Its answer comes after. */
function toolCall(name, input) {
  const id = `toolu_${randomUUID()}`;
  spoke({ type: "tool_use", id, name, input });
  return (output, failed = false) =>
    record("user", { role: "user", content: [{ type: "tool_result", tool_use_id: id, content: output, is_error: failed }] });
}
/** The first message of the conversation: a resumed agent still knows its task. */
function firstMessage() {
  if (!fs.existsSync(transcript)) return "";
  const lines = fs.readFileSync(transcript, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line));
  return lines.find((line) => line.type === "user" && typeof line.message.content === "string")?.message.content ?? "";
}

// ---- the screen: what was said, then the prompt box ----

const said = ["✻ Claude Code"];
let typed = "";
let boxLines = 0;
const columns = () => process.stdout.columns ?? 80;
const rule = () => "─".repeat(columns());
function eraseBox() {
  if (boxLines > 0) process.stdout.write(`\r\x1b[${boxLines}A\x1b[J`);
  boxLines = 0;
}
function drawBox() {
  const room = columns() - 2;
  const lines = typed.split("\n").flatMap((line) => line.match(new RegExp(`.{1,${room}}`, "gu")) ?? [""]);
  const body = lines.map((line, i) => `${i === 0 ? "❯ " : "  "}${line}`);
  process.stdout.write([rule(), ...body, rule(), "  ⏵⏵ bypass permissions on"].join("\r\n"));
  // The cursor sits on the last line drawn: the box is erased from its top rule.
  boxLines = body.length + 2;
}
function show(text) {
  said.push(text);
  eraseBox();
  process.stdout.write(`${text.replace(/\r?\n/g, "\r\n")}\r\n`);
  drawBox();
}
/** All of it again: at the start, and when the terminal changes size. */
function redraw() {
  if (program) return void process.stdout.write(`\x1b[H\x1b[2JKeys: ${program.keys}.`);
  process.stdout.write(`\x1b[?2004h\x1b[H\x1b[2J\x1b[3J${said.join("\n").replace(/\r?\n/g, "\r\n")}\r\n`);
  drawBox();
}

// ---- what a person, or PDO, types ----

const waiting = [];
let listener = null;
/** The next message submitted in the box. */
const nextMessage = () =>
  waiting.length > 0 ? Promise.resolve(waiting.shift()) : new Promise((resolve) => (listener = resolve));
function submit() {
  const message = typed.trim();
  typed = "";
  if (!message) return;
  show(`> ${message}`);
  if (listener) {
    const heardBy = listener;
    listener = null;
    heardBy(message);
  } else waiting.push(message);
}
/** The full-screen program that holds the terminal: the keys it got, and what follows it. */
let program = null;
function fullscreen() {
  return new Promise((done) => {
    program = { keys: "", done };
    process.stdout.write("\x1b[?1049h\x1b[?1h");
    redraw();
  });
}
let pasting = false;
function onKeys(chunk) {
  if (program) {
    program.keys += chunk.replace(/[^ -~]/g, (key) => `^${String.fromCharCode((key.charCodeAt(0) + 64) % 128)}`);
    if (chunk.includes("q")) {
      program.done();
      program = null;
      process.stdout.write("\x1b[?1l\x1b[?1049l");
    }
    return redraw();
  }
  let keys = chunk;
  while (keys) {
    if (keys.startsWith("\x1b[200~")) [pasting, keys] = [true, keys.slice(6)];
    else if (keys.startsWith("\x1b[201~")) [pasting, keys] = [false, keys.slice(6)];
    else if (keys[0] === "\x1b") keys = keys.replace(/^\x1b(\[[0-9;?]*[A-Za-z~]|O.|.)?/, "");
    else {
      const key = String.fromCodePoint(keys.codePointAt(0));
      keys = keys.slice(key.length);
      if (key === "\r" && !pasting) submit();
      else if (key === "\r" || key === "\n") typed += "\n";
      else if (key === "\x15") typed = typed.replace(/[^\n]*$/, "");
      else if (key === "\x7f") typed = typed.slice(0, -1);
      else if (key === "\x03" && typed) typed = "";
      else if (key === "\x03") process.exit(0);
      else if (key >= " ") typed += key;
    }
  }
  eraseBox();
  drawBox();
}

// ---- a turn ----

const PRELUDE = `
_tell() { local IFS=$'\\x1f'; printf '%s\\0' "$*" >&3; IFS= read -r -d '' _told <&4; }
say() { _tell say "$*"; }
run() { local out code; _tell runs "$*"; out=$(eval "$*" 2>&1); code=$?; _tell ran "$*" "$code" "$out"; return $code; }
folder() { _tell path "$1"; mkdir -p "$_told"; printf '%s' "$_told"; }
output() { _tell path "$1"; mkdir -p "$(dirname "$_told")"; if [ $# -gt 1 ]; then printf '%s\\n' "$2"; else cat; fi > "$_told"; _tell wrote "$_told"; }
input() { _tell path "$1"; printf '%s\\n' "$_told" | while IFS= read -r _file; do cat "$_file"; done; }
item() { _tell item; printf '%s' "$_told"; }
ask() { local a=(--message "$1") o; for o in "\${@:2}"; do a+=(--option "$o"); done; say "$1"; run "$(printf '%q ' pdo wait-user "\${a[@]}")"; _tell listen; ANSWER=$_told; }
fullscreen() { _tell fullscreen; }
gate() { until [ -e "$HOME/gates/$1" ]; do sleep 0.05; done; }
lap() { printf '%s' "$PDO_NODE_ITER"; }
`;

/** Where the prompt says \`port\` is read or written. */
function portPath(prompt, port) {
  const files = prompt.match(new RegExp(`^- \`${port}\` \\(accumulated\\).*\\n((?: {2}- .*\\n)+)`, "m"));
  if (files) return files[1].trim().replace(/^ *- /gm, "");
  const line = prompt.split("\n").find((l) => l.startsWith(`- \`${port}\``) && /`\/[^`]+`/.test(l));
  return line?.match(/`(\/[^`]+)`/)?.[1] ?? `/no/port/named/${port}`;
}

function hook(event) {
  const file = flags["--settings"];
  const hooks = file && fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")).hooks?.[event] : null;
  const commands = (hooks ?? []).flatMap((entry) => entry.hooks.map((h) => h.command));
  return commands.reduce(
    (before, command) => before.then(() => new Promise((done) => spawn("bash", ["-c", command], { stdio: "ignore" }).on("close", done))),
    Promise.resolve(),
  );
}

function say(text) {
  spoke({ type: "text", text });
  show(`● ${text}`);
}
let answerTool;
function ran(command, code, output) {
  answerTool(output, code !== "0");
  show(`● Bash(${command})\n  ⎿  ${(output || "(No output)").split("\n").join("\n     ")}`);
}

/** Runs an act in bash. Its gestures come on fd 3, one at a time, each answered on fd 4. */
function play(act, prompt) {
  return new Promise((done) => {
    const bash = spawn("bash", ["-c", `${PRELUDE}\n${act}`], { stdio: ["ignore", "pipe", "pipe", "pipe", "pipe"] });
    for (const stream of [bash.stdout, bash.stderr]) stream.setEncoding("utf8").on("data", (text) => show(text.trimEnd()));
    const answer = (text = "") => bash.stdio[4].write(`${text}\0`);
    let pending = "";
    bash.stdio[3].setEncoding("utf8").on("data", async (chunk) => {
      pending += chunk;
      if (!pending.endsWith("\0")) return;
      const [gesture, ...args] = pending.slice(0, -1).split("\x1f");
      pending = "";
      if (gesture === "say") say(args[0]);
      if (gesture === "runs") answerTool = toolCall("Bash", { command: args[0] });
      if (gesture === "ran") ran(...args);
      if (gesture === "wrote") toolCall("Write", { file_path: args[0] })("File created successfully");
      if (gesture === "path") return answer(portPath(prompt, args[0]));
      if (gesture === "fullscreen") await fullscreen();
      if (gesture === "item") return answer(prompt.match(/^- `current_item`: (.*)$/m)?.[1]);
      if (gesture === "listen") {
        await hook("Stop");
        const message = await nextMessage();
        heard(message);
        return answer(message);
      }
      answer();
    });
    bash.on("close", done);
  });
}

const REVIEW = /Reply to each comment with `pdo review reply <id>/;
/**
 * What a manager does with a batch of review comments: it answers each one with what it read,
 * and deletes the line of a comment that says « Remove ».
 */
const reviewAct = (message) =>
  [...message.matchAll(/^\[(rc-\d+)\] ([^\n:]+):R?L?(\d+) .*\n([\s\S]*?) {2}Comment:\n((?: {2}.*\n)+)/gm)]
    .map(([, id, file, line, excerpt, comment]) => {
      const text = comment.trim();
      const code = excerpt.match(/^ *> *\d+ \| (.*)$/m)?.[1];
      const removes = text.startsWith("Remove");
      const reply = `On ${file} line ${line}, ${code}: ${removes ? "removed" : "noted"}, you said ${text}`.replaceAll("'", "\u2019");
      return `${removes ? `run "sed -i.bak ${line}d ${file} && rm ${file}.bak"\n` : ""}until run "pdo review reply ${id} --text '${reply}'"; do sleep 0.2; done`;
    })
    .join("\n");

async function turn(message, task) {
  heard(message);
  const act = message.match(/````act\n([\s\S]*?)````/)?.[1] ?? (REVIEW.test(message) ? reviewAct(message) : "");
  if (act) await play(act, task);
  else say("Understood.");
  await hook("Stop");
}

redraw();
if (process.stdin.isTTY) process.stdin.setRawMode(true);
process.stdin.setEncoding("utf8").on("data", onKeys);
process.stdout.on("resize", redraw);

let message = positional.join(" ");
// A resumed agent still knows its task, whatever it is told on its return.
const task = ((flags["--resume"] || flags["--continue"]) && firstMessage()) || message;
for (;;) {
  if (message) await turn(message, task);
  message = await nextMessage();
}
