import { useState } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dismissOverlaysAside } from "../lib/overlays";
import { clickBackdrop } from "../test/clickBackdrop";
import { expectModalFrame, expectRememberedAs, forgetModalFrames } from "../test/modalFrame";
import { seen } from "../test/seen";
import { refuse, workspaceDaemon, type Sent, type WorkspaceDaemon } from "../test/workspaceDaemon";
import FsExplorerModal from "./components/FsExplorerModal";
import RepoCombobox from "./components/RepoCombobox";

/** Choosing a repository: the field and its lists, then the explorer of the daemon's disk. */

type Field = Parameters<typeof RepoCombobox>[0];
type Explorer = Parameters<typeof FsExplorerModal>[0];

const entry = (path: string, over: object = {}) => ({
  name: path.split("/").at(-1)!, path, is_dir: true, is_git_repo: false, is_symlink: false, ...over,
});
const DISK: Record<string, ReturnType<typeof entry>[]> = {
  "/": [entry("/home")],
  "/home": [entry("/home/me")],
  "/home/me": [entry("/home/me/code"), entry("/home/me/link", { is_symlink: true })],
  "/home/me/code": [entry("/home/me/code/shop", { is_git_repo: true })],
  "/home/me/code/shop": [],
};
const FILES = ["a.md", "b.md", "c.md", "d.md"].map((name) => entry(`/home/me/${name}`, { is_dir: false }));

let daemon: WorkspaceDaemon;
beforeEach(() => {
  daemon = workspaceDaemon();
  daemon.on("GET /fs/browse", ({ query }: Sent) => {
    const path = query.path ?? "/home/me";
    if (!DISK[path]) return { path, parent: "/home/me", entries: [], truncated: false, error: "Permission denied" };
    const files = query.files && path === "/home/me" ? FILES : [];
    return { path, parent: path === "/" ? null : path.replace(/\/[^/]+$/, "") || "/", entries: [...DISK[path], ...files], truncated: path === "/", error: null };
  });
});
afterEach(() => vi.unstubAllGlobals());

const input = () => screen.getByTestId("target-repo-input") as HTMLInputElement;
const list = () => screen.queryByRole("listbox");
const shown = () => (list() ? seen(list()!) : null);

function field(over: Partial<Field> = {}) {
  const onChange = vi.fn();
  function Host() {
    const [value, setValue] = useState(over.value ?? "");
    return (
      <RepoCombobox
        recentRepos={["/home/me/code/shop", "/srv/ops"]}
        repoValid={null}
        repoValidating={false}
        repoError={null}
        home="/home/me"
        {...over}
        value={value}
        onChange={(next) => {
          onChange(next);
          setValue(next);
        }}
      />
    );
  }
  const { container, unmount } = render(<Host />);
  return { onChange, unmount, screen: (options?: { titles: boolean }) => seen(container, options) };
}
const focus = () => act(() => input().focus());
const blur = () => act(() => input().blur());
const type = (text: string) => {
  focus();
  fireEvent.change(input(), { target: { value: text } });
};

describe("the repository field", () => {
  it("lists the recent repositories, narrows them to what is typed, and shows the one picked", () => {
    const f = field();
    expect(f.screen()).toEqual(["<folder-git2>", "{Path or URL: (Path or URL)}", "[<chevron-down> Show the repositories]", "[<folder-search> Browse folders]"]);
    focus();
    expect(shown()).toEqual(["Recent", "[<history> ~/code /shop]", "[<history> /srv /ops]"]);
    type("SHOP");
    expect(shown()).toEqual(["Recent", "[<history> ~/code /shop]"]);
    fireEvent.mouseDown(screen.getByRole("option"));
    expect([f.onChange.mock.calls, shown(), document.activeElement]).toEqual([[["SHOP"], ["/home/me/code/shop"]], null, input()]);

    // The path shows short, the whole one on hover; a click edits it raw.
    blur();
    expect(f.screen({ titles: true })[1]).toBe("{Path or URL: /home/me/code/shop}‹/home/me/code/shop› ~/code /shop");
    expect(input()).toHaveClass("text-transparent"); // the short path stands over the field
    focus();
    expect(input()).not.toHaveClass("text-transparent");
    expect(f.screen()[1]).toBe("{Path or URL: /home/me/code/shop}");
    // A repository already chosen does not open the list by itself; the chevron and the arrow do, whole.
    expect(shown()).toBeNull();
    const whole = ["Recent", "[on <check> <history> ~/code /shop]", "[<history> /srv /ops]"];
    fireEvent.click(screen.getByTestId("repo-list-trigger"));
    expect(shown()).toEqual(whole);
    fireEvent.click(screen.getByTestId("repo-list-trigger"));
    expect(shown()).toBeNull();
    fireEvent.keyDown(input(), { key: "ArrowDown" });
    expect(shown()).toEqual(whole);
    expect(input()).toHaveAttribute("aria-expanded", "true");
    type("/srv/ops");
    expect(shown()).toBeNull();
    type("/nowhere");
    expect(shown()).toBeNull();
    type("ops");
    expect(shown()).toEqual(["Recent", "[<history> /srv /ops]"]);
    blur();
    expect(shown()).toBeNull();
    // A path without a folder above it has nothing to cut.
    for (const whole of ["repo", "/"]) {
      type(whole);
      blur();
      expect(f.screen()[1]).toBe(`{Path or URL: ${whole}} ${whole}`);
    }
    expect(input()).toHaveAttribute("spellcheck", "false"); // a path, not prose
  });

  it("shows the verdict on the repository, a hint or a refusal taking its place", () => {
    const states: [Partial<Field>, string[], boolean][] = [
      [{ repoValidating: true }, ["<loader-circle: Validating>"], false],
      [{ repoValid: true }, ["<circle-check>‹Valid git repository›"], false],
      [{ repoValid: false, repoError: "no such folder" }, ["no such folder"], true],
      [{ repoValid: true, repoError: "no commit yet" }, ["no commit yet"], true],
      [{ repoValid: true, refusal: <p>not yours</p> }, ["not yours"], true],
      [{ repoValid: false, repoError: "x", hint: <p>a URL to clone</p> }, ["a URL to clone"], false],
      [{ repoValid: true, noRepo: { chosen: true, onChoose: vi.fn() } }, [], false],
      [{ badge: <b>default</b>, help: "Ask an administrator.", leading: <i>L</i> }, ["default", "Ask an administrator."], false],
    ];
    for (const [props, extra, invalid] of states) {
      const f = field({ value: "/srv/ops", ...props });
      const bare = ["<folder-git2>", "<square-dashed>", "L", "{", "[<folder-search>"];
      const rest = f.screen({ titles: true }).flatMap((l) => l.replace(/ ?\[<chevron-down>.*\]/, "").split("\n")).filter((l) => l && !bare.some((b) => l.startsWith(b)));
      expect([Object.keys(props), rest, input().getAttribute("aria-invalid") === "true"]).toEqual([Object.keys(props), extra, invalid]);
      f.unmount();
    }
  });

  it("offers to work without a repository, unless what is typed matches nothing", () => {
    const onChoose = vi.fn();
    const f = field({ noRepo: { chosen: false, onChoose } });
    const none = "[<square-dashed> No repository work/ folder, no git]";
    focus();
    expect(shown()).toEqual(["Recent", "[<history> ~/code /shop]", "[<history> /srv /ops]", "---", none]);
    type("nothing like it");
    expect(shown()).toBeNull();
    type("ops");
    expect(shown()).toEqual(["Recent", "[<history> /srv /ops]", "---", none]);
    expect(fireEvent.mouseDown(screen.getByTestId("repo-no-repo-option"))).toBe(false); // the field keeps the focus
    expect([onChoose.mock.calls.length, shown()]).toEqual([1, null]);
    f.unmount();

    const chosen = field({ value: "/srv/ops", recentRepos: [], noRepo: { chosen: true, onChoose } });
    blur();
    expect(chosen.screen({ titles: true }).slice(0, 2)).toEqual(["<square-dashed>", "{: ()}‹No repository› No repository"]);
    focus();
    expect(shown()).toEqual(["[on <check> <square-dashed> No repository work/ folder, no git]"]);
  });

  const GROUPS = [
    { label: "Payments", projectId: "p1", repos: ["/home/me/pay/api", "/home/me/pay/web"] },
    { label: "Risk", projectId: "p2", repos: ["/home/me/pay/api", "/home/me/risk"] },
  ];

  it("offers the repositories by Project instead of the recent ones, and says which are hidden", () => {
    const f = field({ groups: GROUPS, groupsNote: "1 Project hidden", rowBadge: (path, group) => (path.endsWith("risk") ? <b>{group.label}!</b> : null), browseRefused: "You can't browse the disk." });
    fireEvent.click(screen.getByTestId("repo-groups-trigger"));
    expect(shown()).toEqual([
      "Payments", "[<history> ~/pay /api]", "[<history> ~/pay /web]",
      "Risk", "[<history> ~/pay /api]", "[<history> ~ /risk Risk!]",
      "1 Project hidden",
    ]);
    expect(screen.getAllByTestId("repo-group").map((g) => g.getAttribute("aria-label"))).toEqual(["Payments", "Risk"]);
    type("nothing like it");
    expect(shown()).toEqual(["1 Project hidden"]);
    expect(screen.getByTestId("repo-browse-trigger")).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(screen.getByTestId("repo-browse-trigger"));
    expect(screen.queryByRole("dialog")).toBeNull();
    type("RISK");
    fireEvent.mouseDown(screen.getByRole("option"));
    expect(f.onChange).toHaveBeenLastCalledWith("/home/me/risk");
  });

  it("only searches the Projects' repositories for who may not type a path", () => {
    const onPick = vi.fn();
    const f = field({ groups: GROUPS, searchOnly: true, onPick, value: "/home/me/risk" });
    blur();
    expect(f.screen().slice(0, 2)).toEqual(["<folder-git2>", "{Search your Projects' repositories: /home/me/risk} ~ /risk"]);
    focus();
    expect([f.screen()[0], shown(), input().selectionEnd]).toEqual(["<folder-git2>", null, "/home/me/risk".length]);
    type("API");
    expect(f.screen().slice(0, 2)).toEqual(["<search>", "{Search your Projects' repositories: API}"]);
    expect(shown()).toEqual(["Payments", "[<history> ~/pay /api]", "Risk", "[<history> ~/pay /api]"]);
    fireEvent.mouseDown(screen.getAllByRole("option")[1]);
    expect(onPick.mock.calls).toEqual([["/home/me/pay/api", expect.objectContaining({ projectId: "p2" })]]);

    type("nope");
    expect(shown()).toEqual(["No repository matches."]);
    fireEvent.keyDown(input(), { key: "Enter" });
    expect([input().getAttribute("aria-invalid"), screen.queryByTestId("repo-error")]).toEqual([null, null]);
    type("pay");
    fireEvent.keyDown(input(), { key: "Enter" });
    expect(onPick.mock.calls.slice(1)).toEqual([["/home/me/pay/api", expect.objectContaining({ projectId: "p1" })]]);
    // Leaving the field, or Escape, gives the repository back, the list open or already closed. Escape
    // does not close the dialog around the field.
    const outer = vi.fn();
    document.addEventListener("keydown", outer);
    const escape = () => fireEvent.keyDown(input(), { key: "Escape" });
    const chevron = () => fireEvent.click(screen.getByLabelText("Show the repositories"));
    for (const leave of [[blur, focus], [escape], [chevron, escape]]) {
      type("pay");
      expect(input().value).toBe("pay");
      leave.forEach((gesture) => gesture());
      expect([input().value, shown(), outer.mock.calls.length]).toEqual(["/home/me/risk", null, 0]);
    }
    fireEvent.keyDown(input(), { key: "Escape" });
    expect(outer).toHaveBeenCalledTimes(1);
    document.removeEventListener("keydown", outer);
    fireEvent.keyDown(input(), { key: "Enter" });
    expect([onPick.mock.calls.length, f.onChange.mock.calls]).toEqual([2, []]);
    f.unmount();

    const empty = field({ groups: GROUPS, searchOnly: true, value: "" });
    expect(empty.screen()[0]).toBe("<search>");
    focus();
    expect(shown()).toHaveLength(6);
  });
});

describe("the explorer", () => {
  forgetModalFrames();
  const dialog = () => screen.queryByRole("dialog");
  const screenOf = async (path: string) => {
    await waitFor(() => expect(screen.getByTestId(/^(?!target).*-path$/)).toHaveAttribute("title", path));
    return seen(dialog()!).filter((l) => !/Cancel|modal|Expand|Zoom/i.test(l));
  };
  const row = (name: string) => screen.getAllByTestId(/-entry$/).find((e) => e.dataset.entryName === name)!;
  const asked = () => daemon.sent(/fs\/browse/).map((l) => l.replace("GET /fs/browse", "").trim());

  it("walks the folders from the field, and hands the one it stands in", async () => {
    const f = field({ recentRepos: [], value: "shop" });
    fireEvent.click(screen.getByTestId("repo-browse-trigger"));
    expect(dialog()).toHaveAccessibleName("Choose a folder");
    expect(dialog()).toHaveAttribute("aria-modal", "true"); // what the keys of the side panels look for
    expect(seen(dialog()!).join()).toContain("Loading…");
    const home = await screenOf("/home/me");
    expect(home).toEqual(["[<arrow-up> Up one level] /home /me", "[<folder> code]", "[<folder> link <link2: symlink>]"].map((l) => expect.stringContaining(l)));
    fireEvent.click(row("code"));
    expect(await screenOf("/home/me/code")).toContainEqual(expect.stringContaining("[<folder-git2> shop]"));
    fireEvent.click(row("shop"));
    expect((await screenOf("/home/me/code/shop")).at(-1)).toBe("No subfolders here");
    for (const up of ["/home/me/code", "/home/me", "/home", "/"]) {
      fireEvent.click(screen.getByTestId("repo-browse-up"));
      await screenOf(up);
    }
    expect(seen(dialog()!).join()).toContain("Showing first 1000 folders");
    expect(screen.getByTestId("repo-browse-up")).toBeDisabled();
    expect(asked()).toEqual(["", ...["/home/me/code", "/home/me/code/shop", "/home/me/code", "/home/me", "/home", "/"].map((path) => JSON.stringify({ path }))]);
    fireEvent.click(row("home"));
    await screenOf("/home");
    expect(screen.getByTestId("repo-browse-select")).toHaveTextContent("Select this folder");
    fireEvent.click(screen.getByTestId("repo-browse-select"));
    expect([dialog(), f.onChange.mock.calls]).toEqual([null, [["/home"]]]);

    // It opens again where the field points, or where the form says.
    fireEvent.click(screen.getByTestId("repo-browse-trigger"));
    await screenOf("/home");
    f.unmount();
    field({ value: "/home", explorerStartPath: " /home/me/code " });
    fireEvent.click(screen.getByTestId("repo-browse-trigger"));
    await screenOf("/home/me/code");
  });

  function explorer(over: Partial<Explorer> = {}) {
    const calls = { onPick: vi.fn(), onPickMany: vi.fn(), onClose: vi.fn() };
    return { ...calls, ...render(<FsExplorerModal {...calls} {...over} />) };
  }

  it("says what it could not read, and keeps the way back", async () => {
    explorer({ startPath: "/root", showHidden: true });
    await screenOf("/root");
    expect(screen.getByTestId("fs-browse-error")).toHaveTextContent("Permission denied");
    expect(screen.queryByText("No subfolders here")).toBeNull();
    fireEvent.click(screen.getByTestId("fs-browse-up"));
    await screenOf("/home/me");
    expect(screen.queryByTestId("fs-browse-error")).toBeNull();
    expect(asked()).toEqual(['{"path":"/root","hidden":"true"}', '{"path":"/home/me","hidden":"true"}']);
    daemon.on("GET /fs/browse", refuse("You can't browse the disk.", 403));
    fireEvent.click(row("code"));
    await waitFor(() => expect(screen.getByTestId("fs-browse-error")).toHaveTextContent("You can't browse the disk."));
    expect(row("code")).toBeInTheDocument();
  });

  it("picks one file: a folder is walked, a file is chosen, then handed", async () => {
    const e = explorer({ mode: "file", testIdPrefix: "docker", modalTestId: "docker-picker" });
    await screenOf("/home/me");
    expect(asked()).toEqual(['{"files":"true"}']);
    expect(screen.getByTestId("docker-picker")).toBe(dialog());
    expect(dialog()).toHaveAccessibleName("Choose a file");
    const confirm = () => seen(screen.getByTestId("docker-select").parentElement!)[0];
    expect(confirm()).toBe("[Cancel] [off Select this file]");
    fireEvent.click(row("a.md"));
    fireEvent.click(row("b.md"));
    expect([confirm(), row("a.md").dataset.on, row("b.md").dataset.on]).toEqual(["[Cancel] [Select this file]", undefined, "true"]);
    expect(seen(row("b.md"))).toEqual(["[<file> b.md]"]);
    fireEvent.click(row("code"));
    await screenOf("/home/me/code");
    expect(confirm()).toBe("[Cancel] [off Select this file]");
    fireEvent.click(row("shop"));
    expect((await screenOf("/home/me/code/shop")).at(-1)).toBe("Nothing here");
    for (const up of ["/home/me/code", "/home/me", "/home", "/"]) {
      fireEvent.click(screen.getByTestId("docker-up"));
      await screenOf(up);
    }
    expect(seen(dialog()!).join()).toContain("Showing first 1000 entries");
    for (const down of ["home", "me", "code"]) {
      fireEvent.click(row(down));
      await waitFor(() => expect(screen.queryAllByTestId(/-entry$/).some((e) => e.dataset.entryName === down)).toBe(false));
    }
    fireEvent.click(screen.getByTestId("docker-up"));
    await screenOf("/home/me");
    fireEvent.click(row("c.md"));
    fireEvent.click(screen.getByTestId("docker-select"));
    expect([e.onPick.mock.calls, e.onPickMany.mock.calls, e.onClose.mock.calls.length]).toEqual([[["/home/me/c.md"]], [], 1]);
  });

  it("picks several files: a click toggles, a shift-click takes the range, folders aside", async () => {
    const e = explorer({ mode: "file", multiple: true, title: "Attach files" });
    await screenOf("/home/me");
    expect(dialog()).toHaveAccessibleName("Attach files");
    const picked = () => [
      screen.getByTestId("fs-browse-count").textContent,
      screen.getByTestId("fs-browse-select").textContent,
      screen.getAllByTestId("fs-browse-entry").filter((r) => r.getAttribute("aria-pressed") === "true").map((r) => r.dataset.entryName).join(),
    ];
    const steps: [string, boolean, unknown[]][] = [
      ["", false, ["0 selected", "Add 0 files", ""]],
      ["b.md", true, ["1 selected", "Add 1 file", "b.md"]],
      ["d.md", true, ["3 selected", "Add 3 files", "b.md,c.md,d.md"]],
      ["c.md", false, ["2 selected", "Add 2 files", "b.md,d.md"]],
      ["a.md", true, ["4 selected", "Add 4 files", "a.md,b.md,c.md,d.md"]],
      ["a.md", true, ["3 selected", "Add 3 files", "b.md,c.md,d.md"]],
    ];
    for (const [name, shiftKey, expected] of steps) {
      if (name) fireEvent.click(row(name), { shiftKey });
      expect([name, picked()]).toEqual([name, expected]);
    }
    expect([seen(row("a.md")), seen(row("b.md"))]).toEqual([["[{} <file> a.md]"], ["[on {on } <file> b.md]"]]);
    fireEvent.click(screen.getByTestId("fs-browse-select"));
    expect([e.onPick.mock.calls, e.onPickMany.mock.calls, e.onClose.mock.calls.length]).toEqual([[], [[["/home/me/b.md", "/home/me/d.md", "/home/me/c.md"]]], 1]);
  });

  it("holds the keyboard while it is open, and gives it back once closed", async () => {
    const user = userEvent.setup();
    function Host() {
      const [open, setOpen] = useState(false);
      return (
        <>
          <button onClick={() => setOpen(true)}>open</button>
          {open && <FsExplorerModal confirmLabel="Take it" onPick={vi.fn()} onClose={() => setOpen(false)} />}
        </>
      );
    }
    render(<Host />);
    const under = vi.fn();
    document.addEventListener("keydown", under);
    const ways: (() => unknown)[] = [
      () => expect(fireEvent.keyDown(document.activeElement!, { key: "Escape" })).toBe(false), // the browser does nothing of its own with it
      () => user.click(screen.getByRole("button", { name: "Cancel" })),
      () => user.click(screen.getByRole("button", { name: "Take it" })),
      () => clickBackdrop(screen.getByTestId("fs-browse-backdrop")),
      () => act(() => dismissOverlaysAside([document.body])),
    ];
    for (const close of ways) {
      await user.click(screen.getByText("open"));
      expect(dialog()).toHaveFocus();
      await screenOf("/home/me");
      const inside = [...dialog()!.querySelectorAll<HTMLElement>("button:not([disabled])")];
      await user.tab();
      expect(inside[0]).toHaveFocus();
      await user.tab({ shift: true });
      expect(inside.at(-1)).toHaveFocus();
      await user.tab({ shift: true });
      expect(inside.at(-2)).toHaveFocus();
      await user.tab();
      await user.tab();
      expect(inside[0]).toHaveFocus();
      act(() => screen.getByText("open").focus());
      await user.tab({ shift: true });
      expect(inside.at(-1)).toHaveFocus();
      act(() => screen.getByText("open").focus());
      await user.tab();
      expect(inside[0]).toHaveFocus();
      act(() => dismissOverlaysAside([inside[0]]));
      expect(dialog()).toBeInTheDocument();
      // A path selected with the mouse, let go outside of the window: the browser tells a click there.
      const backdrop = screen.getByTestId("fs-browse-backdrop");
      fireEvent.pointerDown(inside[0]);
      fireEvent.pointerUp(backdrop);
      fireEvent.click(backdrop);
      expect(dialog()).toBeInTheDocument();
      await close();
      expect(dialog()).toBeNull();
      expect(screen.getByText("open")).toHaveFocus();
    }
    expect(under.mock.calls.map(([k]) => (k as KeyboardEvent).key)).not.toContain("Escape");
    document.removeEventListener("keydown", under);

    explorer();
    expectModalFrame(dialog()!, "l");
    expectRememberedAs(dialog()!, "fs-explorer");
  });
});
