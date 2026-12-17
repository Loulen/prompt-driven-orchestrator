// The auth files of the harnesses a scene plays LIVE, staged into the demo HOME
// for the recording and wiped afterwards (ADR-0074 §4). One entry per harness:
// `copy` lists files taken verbatim from the user's home, `derive` writes files
// built from the user's (e.g. the account block of `~/.claude.json`, never the
// whole file, which carries the user's projects and MCP servers). Every file
// either step writes is recorded BEFORE it is written, so the exit guard knows
// what to wipe even after an interruption in the middle. The demo daemon of
// the agentic tests (scripts/demo-daemon) stages every harness of this table.

import fs from "node:fs";
import path from "node:path";

/** Claude Code's `statusLine`: it gets the session as JSON on stdin and prints
 *  `model.display_name · model.id`. */
export const MODEL_STATUS_LINE = {
  type: "command",
  command:
    "node -e \"let s='';process.stdin.on('data',d=>s+=d).on('end',()=>{const m=JSON.parse(s).model||{};process.stdout.write((m.display_name||'')+' · '+(m.id||''))})\"",
};

export const HARNESS_AUTH = {
  claude: {
    copy: [".claude/.credentials.json"],
    derive({ hostHome, demoHome, trustedDirs, record }) {
      let host = {};
      try {
        host = JSON.parse(fs.readFileSync(path.join(hostHome, ".claude.json"), "utf8"));
      } catch {
        // No host config: the credentials file alone may be enough.
      }
      const config = {
        hasCompletedOnboarding: true,
        ...(host.oauthAccount ? { oauthAccount: host.oauthAccount } : {}),
        ...(host.userID ? { userID: host.userID } : {}),
        projects: Object.fromEntries(trustedDirs.map((dir) => [dir, { hasTrustDialogAccepted: true }])),
      };
      const target = path.join(demoHome, ".claude.json");
      record(target);
      writePrivate(target, `${JSON.stringify(config, null, 2)}\n`);
      // Not a secret: the settings PDO's own sandbox staging poses so an
      // unwatched `--dangerously-skip-permissions` session never blocks, and
      // Claude Code's status line naming the model the session really runs
      // (« Opus 5.5 · claude-opus-5-5 »), so the filmed terminal shows it.
      const settings = path.join(demoHome, ".claude", "settings.json");
      fs.mkdirSync(path.dirname(settings), { recursive: true });
      fs.writeFileSync(settings, `${JSON.stringify({ skipDangerousModePermissionPrompt: true, statusLine: MODEL_STATUS_LINE }, null, 2)}\n`);
    },
  },
  // copilot keeps its token in the system keyring, under the user named in
  // `~/.copilot/config.json`; that file also lists the folders it trusts
  // without asking. Only those two keys are carried over.
  copilot: {
    copy: [],
    derive({ hostHome, demoHome, trustedDirs, record }) {
      let host;
      try {
        // The file opens with `//` comment lines.
        const text = fs.readFileSync(path.join(hostHome, ".copilot", "config.json"), "utf8");
        host = JSON.parse(text.replace(/^\s*\/\/.*$/gm, ""));
      } catch {
        return;
      }
      const config = {
        ...(host.lastLoggedInUser ? { lastLoggedInUser: host.lastLoggedInUser } : {}),
        ...(host.loggedInUsers ? { loggedInUsers: host.loggedInUsers } : {}),
        trustedFolders: trustedDirs,
      };
      const target = path.join(demoHome, ".copilot", "config.json");
      record(target);
      writePrivate(target, `${JSON.stringify(config, null, 2)}\n`);
    },
  },
  // models.json declares pi's custom providers: on a host whose only provider
  // is one of them, pi runs nothing without it.
  pi: { copy: [".pi/agent/auth.json", ".pi/agent/models.json"] },
  opencode: { copy: [".local/share/opencode/auth.json"] },
};

function writePrivate(target, content) {
  fs.mkdirSync(path.dirname(target), { recursive: true, mode: 0o700 });
  fs.writeFileSync(target, content, { mode: 0o600 });
}

/**
 * Stage the auth of `harnesses` from `hostHome` into `demoHome`. `onStaged` is
 * called with each path BEFORE its content is written. `derive: false` copies
 * the token files only, and leaves the configs a running demo has written to.
 */
export function stageCredentials({ harnesses, hostHome, demoHome, trustedDirs, onStaged, derive = true }) {
  const staged = [];
  const record = (file) => {
    staged.push(file);
    onStaged?.(file);
  };
  for (const harness of harnesses) {
    const auth = HARNESS_AUTH[harness];
    if (!auth) throw new Error(`no auth recipe for live harness "${harness}" (add it to HARNESS_AUTH in lib/credentials.mjs)`);
    for (const rel of auth.copy) {
      const from = path.join(hostHome, rel);
      if (!fs.existsSync(from)) continue;
      const to = path.join(demoHome, rel);
      record(to);
      writePrivate(to, fs.readFileSync(from));
    }
    if (derive) auth.derive?.({ hostHome, demoHome, trustedDirs, record });
  }
  return staged;
}

/** Delete every staged auth file. Synchronous: it runs from the exit guard. */
export function wipeCredentials(files) {
  const left = [];
  for (const file of files) {
    try {
      fs.rmSync(file, { force: true });
    } catch {
      left.push(file);
    }
    if (fs.existsSync(file)) left.push(file);
  }
  return left;
}
