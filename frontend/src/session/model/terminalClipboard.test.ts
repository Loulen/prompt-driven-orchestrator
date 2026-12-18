import { describe, it, expect } from "vitest";
import {
  cleanCopiedText,
  clipboardKeyAction,
  forcedSelectionEvent,
  isMacPlatform,
  pastedFiles,
  selectedText,
  swallowsMotionReport,
} from "./terminalClipboard";

describe("swallowsMotionReport (#788)", () => {
  const move = (init: MouseEventInit = {}) => new MouseEvent("mousemove", { buttons: 0, ...init });
  const tracking = { hasSelection: true, mouseTrackingActive: true };

  it("swallows a buttonless move over the pane while a selection exists", () => {
    expect(swallowsMotionReport(move(), tracking)).toBe(true);
  });

  it("lets a drag through (button held) so a new selection can still be made", () => {
    expect(swallowsMotionReport(move({ buttons: 1 }), tracking)).toBe(false);
  });

  it("does nothing without a selection: hover reports keep reaching tmux", () => {
    expect(swallowsMotionReport(move(), { ...tracking, hasSelection: false })).toBe(false);
  });

  it("does nothing when the pty does not track the mouse", () => {
    expect(swallowsMotionReport(move(), { ...tracking, mouseTrackingActive: false })).toBe(false);
  });

  it("only concerns mousemove: clicks and wheel are untouched", () => {
    expect(swallowsMotionReport(new MouseEvent("mousedown", { buttons: 0 }), tracking)).toBe(false);
    expect(swallowsMotionReport(new MouseEvent("mouseup", { buttons: 0 }), tracking)).toBe(false);
    expect(swallowsMotionReport(new WheelEvent("wheel", { buttons: 0 }), tracking)).toBe(false);
  });
});

describe("forcedSelectionEvent (#772)", () => {
  const down = (init: MouseEventInit = {}) =>
    new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, ...init });

  it("returns null when the pty does not track the mouse", () => {
    expect(forcedSelectionEvent(down(), { mouseTrackingActive: false, isMac: false })).toBeNull();
  });

  it("adds Shift on non-mac so xterm forces a browser selection", () => {
    const clone = forcedSelectionEvent(down({ clientX: 7, detail: 2 }), {
      mouseTrackingActive: true,
      isMac: false,
    });
    expect(clone).not.toBeNull();
    expect(clone!.shiftKey).toBe(true);
    expect(clone!.altKey).toBe(false);
    expect(clone!.clientX).toBe(7);
    // Double/triple click detection lives in `detail`.
    expect(clone!.detail).toBe(2);
  });

  it("adds Option on mac (with macOptionClickForcesSelection) instead of Shift", () => {
    const clone = forcedSelectionEvent(down(), { mouseTrackingActive: true, isMac: true });
    expect(clone!.altKey).toBe(true);
    expect(clone!.shiftKey).toBe(false);
  });

  it("does not rewrite an event that already carries the modifier", () => {
    expect(
      forcedSelectionEvent(down({ shiftKey: true }), { mouseTrackingActive: true, isMac: false }),
    ).toBeNull();
    expect(
      forcedSelectionEvent(down({ altKey: true }), { mouseTrackingActive: true, isMac: true }),
    ).toBeNull();
  });

  it("never rewrites its own clone (no infinite re-dispatch)", () => {
    const clone = forcedSelectionEvent(down(), { mouseTrackingActive: true, isMac: false })!;
    expect(forcedSelectionEvent(clone, { mouseTrackingActive: true, isMac: false })).toBeNull();
  });

  it("lets middle click through to the pty", () => {
    expect(
      forcedSelectionEvent(down({ button: 1 }), { mouseTrackingActive: true, isMac: false }),
    ).toBeNull();
  });

  it("forces selection for right click too (context-menu paste)", () => {
    const clone = forcedSelectionEvent(down({ button: 2 }), {
      mouseTrackingActive: true,
      isMac: false,
    });
    expect(clone!.button).toBe(2);
    expect(clone!.shiftKey).toBe(true);
  });
});

describe("clipboardKeyAction (#772)", () => {
  const key = (init: KeyboardEventInit) => new KeyboardEvent("keydown", init);

  it("Ctrl+C copies only when there is a selection", () => {
    expect(clipboardKeyAction(key({ key: "c", ctrlKey: true }), { hasSelection: true, isMac: false })).toBe("copy");
    expect(clipboardKeyAction(key({ key: "c", ctrlKey: true }), { hasSelection: false, isMac: false })).toBe("pass");
  });

  it("Ctrl+V always pastes", () => {
    expect(clipboardKeyAction(key({ key: "v", ctrlKey: true }), { hasSelection: false, isMac: false })).toBe("paste");
  });

  it("leaves Ctrl+Shift+C/V to xterm's own handling", () => {
    expect(clipboardKeyAction(key({ key: "C", ctrlKey: true, shiftKey: true }), { hasSelection: true, isMac: false })).toBe("pass");
    expect(clipboardKeyAction(key({ key: "V", ctrlKey: true, shiftKey: true }), { hasSelection: false, isMac: false })).toBe("pass");
  });

  it("uses Cmd on mac and ignores Ctrl there", () => {
    expect(clipboardKeyAction(key({ key: "c", metaKey: true }), { hasSelection: true, isMac: true })).toBe("copy");
    expect(clipboardKeyAction(key({ key: "c", ctrlKey: true }), { hasSelection: true, isMac: true })).toBe("pass");
  });

  it("ignores keyup and other keys", () => {
    expect(clipboardKeyAction(new KeyboardEvent("keyup", { key: "c", ctrlKey: true }), { hasSelection: true, isMac: false })).toBe("pass");
    expect(clipboardKeyAction(key({ key: "x", ctrlKey: true }), { hasSelection: true, isMac: false })).toBe("pass");
  });
});

describe("isMacPlatform", () => {
  it("detects mac from platform or userAgent", () => {
    expect(isMacPlatform({ platform: "MacIntel", userAgent: "" })).toBe(true);
    expect(isMacPlatform({ platform: "", userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15)" })).toBe(true);
    expect(isMacPlatform({ platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux)" })).toBe(false);
  });
});

describe("cleanCopiedText (#1046)", () => {
  it("drops Claude Code's two-column margin from a copied command", () => {
    expect(cleanCopiedText("  sudo systemctl restart docker")).toBe("sudo systemctl restart docker");
  });

  it("removes only the margin all lines share, keeping relative indentation", () => {
    expect(cleanCopiedText("  services:\n    web:\n      image: nginx")).toBe("services:\n  web:\n    image: nginx");
  });

  it("ignores blank lines when measuring the margin, and keeps them empty", () => {
    expect(cleanCopiedText("  a\n\n    b\n   ")).toBe("a\n\n  b\n");
  });

  it("strips trailing whitespace and normalises CRLF", () => {
    expect(cleanCopiedText("  echo hi   \r\n  ls\t")).toBe("echo hi\nls");
  });

  it("leaves unindented text untouched", () => {
    expect(cleanCopiedText("ubuntu@vps:~$ ls\n  child")).toBe("ubuntu@vps:~$ ls\n  child");
  });

  it("handles an empty selection", () => {
    expect(cleanCopiedText("")).toBe("");
    expect(cleanCopiedText("", { startColumn: 2 })).toBe("");
  });

  it("keeps a real indented block selected from column 0 as is", () => {
    expect(cleanCopiedText("foo:\n  bar")).toBe("foo:\n  bar");
    expect(cleanCopiedText("foo:\n  bar", { startColumn: 0 })).toBe("foo:\n  bar");
  });

  describe("selection starting after column 0 (startColumn)", () => {
    // The user's case: the drag starts on the command's first character, so
    // the first line arrives without its margin and the next ones with it.
    const cut = "sudo systemctl restart docker \\\n  && docker ps\n  && echo ok";

    it("measures the margin on the following lines and strips it", () => {
      expect(cleanCopiedText(cut, { startColumn: 2 })).toBe(
        "sudo systemctl restart docker \\\n&& docker ps\n&& echo ok",
      );
    });

    it("without the flag, the same text keeps its margin (the shared minimum is 0)", () => {
      expect(cleanCopiedText(cut)).toBe(cut);
    });

    it("strips the margin from the user's real copy, keeping a wrapped item's offset", () => {
      const copied = [
        "Le déploiement du staging a encore échoué",
        "",
        "  La relance a échoué au même endroit…",
        "  - Ce n'est pas la pose.",
        "  1. Une pile complète dans un projet à part…",
        "     charge. Il construit aussi l'image compute",
        "",
        "  Je lance le test ?",
      ].join("\n");
      expect(cleanCopiedText(copied, { startColumn: 2 })).toBe(
        [
          "Le déploiement du staging a encore échoué",
          "",
          "La relance a échoué au même endroit…",
          "- Ce n'est pas la pose.",
          "1. Une pile complète dans un projet à part…",
          "   charge. Il construit aussi l'image compute",
          "",
          "Je lance le test ?",
        ].join("\n"),
      );
    });

    // FP finding: the first line sits at its start column, so it counts in
    // the shared margin; a block selected from its first character keeps its
    // relative indentation.
    it("keeps a block's relative indentation when the drag starts on its first character", () => {
      const yaml = "nodes:\n    - id: start\n      type: start\n    - id: build\n      type: agent";
      expect(cleanCopiedText(yaml, { startColumn: 2 })).toBe(
        "nodes:\n  - id: start\n    type: start\n  - id: build\n    type: agent",
      );
      const python = "def f(x):\n    if x:\n        return 1\n    return 0";
      expect(cleanCopiedText(python, { startColumn: 2 })).toBe("def f(x):\n  if x:\n      return 1\n  return 0");
    });

    it("the first line's selected spaces count from its start column", () => {
      expect(cleanCopiedText(" ls -la\n    a\n    b", { startColumn: 1 })).toBe("ls -la\n  a\n  b");
      expect(cleanCopiedText(" ls -la\n  a\n  b", { startColumn: 1 })).toBe("ls -la\na\nb");
    });

    it("a drag starting deeper than the following lines leaves them their margin only", () => {
      expect(cleanCopiedText("docker\n  && echo ok", { startColumn: 30 })).toBe("docker\n&& echo ok");
    });

    it("a single line loses its leading and trailing spaces", () => {
      expect(cleanCopiedText("  ls -la  ", { startColumn: 1 })).toBe("ls -la");
    });

    it("ignores blank lines when measuring, and keeps them empty", () => {
      expect(cleanCopiedText("cd /srv\n\n  make\n\n    all\n  ", { startColumn: 2 })).toBe(
        "cd /srv\n\nmake\n\n  all\n",
      );
      expect(cleanCopiedText("cd /srv\n\n", { startColumn: 2 })).toBe("cd /srv\n\n");
    });
  });

  describe("Claude Code answer selected from column 0", () => {
    it("treats the bullet and its space as the first line's margin", () => {
      expect(cleanCopiedText("● Run:\n  npm test \\\n    --watch")).toBe("Run:\nnpm test \\\n  --watch");
    });

    it("recognises the macOS bullet too, on a single line", () => {
      expect(cleanCopiedText("⏺ git status")).toBe("git status");
    });

    it("keeps a bullet the selection starts after column 0 on (it is then text)", () => {
      expect(cleanCopiedText("● x\n  y", { startColumn: 2 })).toBe("● x\ny");
    });

    it("leaves a bullet not followed by a space alone", () => {
      expect(cleanCopiedText("●foo\n  bar")).toBe("●foo\n  bar");
    });
  });
});

describe("selectedText (#1046)", () => {
  const term = (text: string, startX: number | undefined) => ({
    getSelection: () => text,
    getSelectionPosition: () =>
      startX === undefined ? undefined : { start: { x: startX, y: 4 }, end: { x: 11, y: 5 } },
  });

  it("places the first line at xterm's 0-based selection start", () => {
    expect(selectedText(term("ls -la\n  | grep pdo", 2))).toBe("ls -la\n| grep pdo");
    expect(selectedText(term("nodes:\n    - id: start", 2))).toBe("nodes:\n  - id: start");
  });

  it("measures the margin on every line when the selection starts at column 0", () => {
    expect(selectedText(term("ls -la\n  | grep pdo", 0))).toBe("ls -la\n  | grep pdo");
    expect(selectedText(term("  ls -la\n    | grep pdo", 0))).toBe("ls -la\n  | grep pdo");
  });

  it("treats a missing position as column 0", () => {
    expect(selectedText(term("ls -la\n  | grep pdo", undefined))).toBe("ls -la\n  | grep pdo");
  });
});

describe("pastedFiles (CORE-280)", () => {
  const clipboard = (files: File[], text = "") =>
    ({ files, getData: (t: string) => (t === "text/plain" ? text : "") }) as unknown as DataTransfer;
  // `text` shows what the clipboard also holds; the decision reads `files` only.
  const png = new File([new Uint8Array([137, 80, 78, 71])], "image.png", { type: "image/png" });

  it("returns the clipboard's image", () => {
    expect(pastedFiles(clipboard([png]))).toEqual([png]);
  });

  it("returns nothing for a text paste", () => {
    expect(pastedFiles(clipboard([], "ls -la"))).toEqual([]);
  });

  it("returns nothing without a clipboard, and skips an empty untyped entry", () => {
    expect(pastedFiles(null)).toEqual([]);
    expect(pastedFiles(clipboard([new File([], "")]))).toEqual([]);
  });

  it("an image with text: the image wins", () => {
    expect(pastedFiles(clipboard([png], "image.png"))).toEqual([png]);
  });
});
