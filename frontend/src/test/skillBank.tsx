import { fireEvent, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import type { Skill } from "../shared/generated/Skill";
import type { SkillFolder } from "../shared/generated/SkillFolder";
import type { SkillReferents } from "../skill/model/skill";
import { parseSkillMd } from "../skill/model/skillMd";
import BankHost from "./BankHost";
import { type Asked, fakeDaemon, settle, Status } from "./daemon";
import { seen } from "./seen";

export const NOW = new Date("2026-11-10T12:00:00Z");
const DAY = "2026-11-09T12:00:00Z";
export const aFolder = (id: string, name: string, parent_id: string | null = null, more: Partial<SkillFolder> = {}): SkillFolder => ({ id, name, parent_id, created_at: DAY, updated_at: DAY, ...more });
export const aSkill = (id: string, name: string, folder_id: string | null = null, more: Partial<Skill> = {}): Skill => ({
  id, name, folder_id, description: `Does ${name}.`, locked: false, created_at: DAY, updated_at: DAY, ...more,
});
export const skillMd = (name: string, description = `Does ${name}.`, body = `# ${name}\n`) => `---\nname: ${name}\ndescription: ${description}\n---\n${body}`;

/** What the daemon's machine holds in its home, for the explorer. */
const HOME = ["SKILL.md", "notes.md", "run.sh", "work/"].map((name) => ({ name: name.replace("/", ""), path: `/home/me/${name.replace("/", "")}`, is_git_repo: false, is_symlink: false, is_dir: name.endsWith("/") }));

type FileOnDisk = { size: number; text: string | null };
/** The bank of skills in the daemon's memory: it keeps what the page tells it, and refuses a name already taken. */
export function skillBank({ skills = [], folders = [], files = {}, referents = {} }: { skills?: Skill[]; folders?: SkillFolder[]; files?: Record<string, Record<string, string | number>>; referents?: Partial<SkillReferents> } = {}) {
  const texts = new Map(skills.map((s) => [s.id, skillMd(s.name, s.description)]));
  const disk = (id: string) => (kept[id] ??= {});
  const kept: Record<string, Record<string, FileOnDisk>> = Object.fromEntries(
    Object.entries(files).map(([id, of]) => [id, Object.fromEntries(Object.entries(of).map(([path, what]) => [path, typeof what === "string" ? { size: what.length, text: what } : { size: what, text: null }]))]),
  );
  const denied = new Map<string, string>();
  const seg = (path: string, n: number) => path.split("/")[n];
  const rel = (path: string) => path.split("/files/")[1];
  const taken = (name: string, but?: string) => skills.some((s) => s.id !== but && s.name.toLowerCase() === name.toLowerCase());
  const conflict = (name: string) => new Status(409, { error: `a skill named ${name} already exists`, code: "duplicate_name" });
  const listed = (id: string) => Object.entries(disk(id)).map(([path, { size }]) => ({ path, size }));
  let made = 0;
  let clock = 0;
  const touch = (s: Skill) => (s.updated_at = new Date(Date.parse(DAY) + 1000 * ++clock).toISOString());
  const routes = {
    "POST /authorize": ({ body }: Asked) => ({
      decisions: (body as { operations: { resource: string; verb: unknown; target?: string }[] }).operations.map(({ resource, verb, target }) => {
        const name = `${typeof verb === "string" ? verb : (verb as { action: string }).action} ${resource}`;
        const sentence = denied.get(`${name} ${target}`) ?? denied.get(name);
        return sentence === undefined ? { decision: "allow" } : { decision: "deny", reason: "rule 12", sentence };
      }),
    }),
    "GET /ext": [],
    "GET /settings/skills": () => ({ skills: skills.map((s) => ({ ...s })), folders: folders.map((f) => ({ ...f })), root_path: "/home/me/.pdo/skills" }),
    "GET /settings/skills/*": ({ path }: Asked) => {
      const skill = skills.find((s) => s.id === seg(path, 3))!;
      const content = texts.get(skill.id) ?? null;
      const parsed = content === null ? null : parseSkillMd(content);
      return { ...skill, content, frontmatter: parsed?.frontmatter ?? null, frontmatter_keys: null, body: parsed?.body ?? null, files: listed(skill.id), path: `/home/me/.pdo/skills/${skill.id}` };
    },
    "GET /settings/skills/*/referents": ({ path }: Asked) => ({ skill_id: seg(path, 3), instance: false, projects: [], pipelines: [], runs: [], ...referents }),
    "POST /settings/skills": ({ body }: Asked) => {
      const { content, folder_id } = body as { content: string; folder_id: string | null };
      const { name, description } = parseSkillMd(content);
      if (taken(name!)) return conflict(name!);
      const skill = aSkill(`made-${++made}`, name!, folder_id, { description: description! });
      texts.set(skill.id, content);
      skills.push(skill);
      return skill;
    },
    "PUT /settings/skills/*": ({ path, body }: Asked) => {
      const skill = skills.find((s) => s.id === seg(path, 3))!;
      const { name } = body as { name?: string };
      if (name && taken(name, skill.id)) return conflict(name);
      touch(Object.assign(skill, body));
      return skill;
    },
    "DELETE /settings/skills/*": ({ path }: Asked) => void skills.splice(skills.findIndex((s) => s.id === seg(path, 3)), 1),
    "POST /settings/skill-folders": ({ body }: Asked) => {
      const { name, parent_id } = body as { name: string; parent_id: string | null };
      const folder = aFolder(`folder-${++made}`, name, parent_id);
      folders.push(folder);
      return folder;
    },
    "PUT /settings/skill-folders/*": ({ path, body }: Asked) => Object.assign(folders.find((f) => f.id === seg(path, 3))!, body),
    "DELETE /settings/skill-folders/*": ({ path }: Asked) => {
      const [gone] = folders.splice(folders.findIndex((f) => f.id === seg(path, 3)), 1);
      for (const child of [...skills.filter((s) => s.folder_id === gone.id).map((s) => [s, "folder_id"]), ...folders.filter((f) => f.parent_id === gone.id).map((f) => [f, "parent_id"])] as [Record<string, unknown>, string][])
        child[0][child[1]] = gone.parent_id;
    },
    "POST /settings/skills/*/files": async ({ path, body }: Asked) => {
      const id = seg(path, 3);
      const uploaded: [string, FileOnDisk][] = [];
      if (body instanceof FormData) {
        const all = body.getAll("file") as File[];
        for (const [i, name] of (body.getAll("path") as string[]).entries()) uploaded.push([name, { size: all[i].size, text: await all[i].text() }]);
      } else {
        const { from_path, path: to } = body as { from_path: string; path: string };
        uploaded.push([to, { size: 2048, text: `copied from ${from_path}` }]);
      }
      for (const [name, file] of uploaded) disk(id)[name] = file;
      return { uploaded: uploaded.map(([name, { size }]) => ({ path: name, size })), files: listed(id) };
    },
    "GET /settings/skills/*/files/*": ({ path }: Asked) => {
      const id = seg(path, 3);
      const file = rel(path) === "SKILL.md" ? { size: texts.get(id)!.length, text: texts.get(id)! } : disk(id)[rel(path)];
      return file ? { path: rel(path), size: file.size, binary: file.text === null, text: file.text } : new Status(404, { error: "no such file" });
    },
    "PUT /settings/skills/*/files/*": async ({ path, body }: Asked) => {
      const id = seg(path, 3);
      const text = await (body as Blob).text();
      if (rel(path) === "SKILL.md") {
        texts.set(id, text);
        const { name, description } = parseSkillMd(text);
        touch(Object.assign(skills.find((s) => s.id === id)!, { name, description }));
      } else disk(id)[rel(path)] = { size: text.length, text };
      return { path: rel(path), size: text.length };
    },
    "DELETE /settings/skills/*/files/*": ({ path }: Asked) => (rel(path) in disk(seg(path, 3)) ? void delete disk(seg(path, 3))[rel(path)] : new Status(404, { error: "no such file" })),
    "GET /settings/skills/sources/recent": { sources: [] },
    "GET /fs/browse": ({ query }: Asked) => ({ path: query.path ?? "/home/me", parent: null, truncated: false, error: null, entries: HOME }),
  };
  const daemon = fakeDaemon(routes);
  for (const verb of ["GET", "PUT", "DELETE"] as const) daemon.on(`${verb} /settings/skills/*/files/*/*`, routes[`${verb} /settings/skills/*/files/*`]); // a file in a folder
  vi.setSystemTime(NOW);
  /** The extension refuses `"update skill s1"`, or `"create skill"` for all, with its sentence. */
  return Object.assign(daemon, { skills, folders, texts, routes, deny: (what: string, sentence: string) => void denied.set(what, sentence) });
}

/** The screen, as its reader works with it. */
export async function openBank() {
  const page = render(<BankHost />);
  await settle();
  const test = (id: string) => screen.getByTestId(id);
  const row = (name: string) => screen.getAllByRole("treeitem").find((el) => (el.querySelector("[data-row-name]") ?? el).textContent?.includes(name))!;
  return {
    ...page,
    row,
    /** The tree: a line per row, a level per two spaces, `>` the row opened, `x` a ticked one, `-` one ticked in part. */
    tree: () =>
      screen.queryAllByRole("treeitem").map((el) => {
        const line = el.firstElementChild as HTMLElement;
        const box = el.querySelector<HTMLInputElement>('input[type="checkbox"]');
        const deep = (parseInt(line.style.paddingLeft) - 8) / 18;
        if (box && el.querySelector("[data-marked]") === null && el.dataset.marked === undefined ? box.checked : box && !box.checked) throw new Error(`the tint of ${el.textContent} does not follow its box`);
        const texts = [...line.childNodes].filter((n) => !(n as Element).querySelector?.("button")).map((n) => n.textContent).filter(Boolean);
        const field = el.querySelector<HTMLInputElement>('[data-testid="rename-input"]');
        const open = el.getAttribute("aria-expanded");
        return `${"  ".repeat(deep)}${el.getAttribute("aria-selected") === "true" ? "> " : ""}${box?.checked ? "x " : box?.indeterminate ? "- " : ""}${open === null ? "" : open === "true" ? "v " : "+ "}${field ? `{${field.value}}` : texts.join(" ")}${field ? ` ${el.lastElementChild!.textContent}` : ""}`;
      }),
    /** The right side. */
    detail: () => seen(document.querySelector('[data-testid="skill-bank-panel"]')!.children[1]),
    press: async (target: Element | string, init?: object) => {
      fireEvent.click(typeof target === "string" ? test(target) : target, init);
      await settle();
    },
    /** Opens a row's menu and gives its lines, or presses one of them. */
    menu: async (name: string, item?: string) => {
      const kebab = row(name).querySelector('[data-testid^="kebab-"]')!;
      fireEvent.click(kebab);
      await settle();
      const menu = test("tree-menu");
      const lines = seen(menu);
      if (item === undefined) fireEvent.keyDown(menu, { key: "Escape" });
      else fireEvent.click(screen.getAllByRole("menuitem").find((el) => el.textContent?.includes(item))!);
      await settle();
      return lines;
    },
    key: async (key: string) => {
      fireEvent.keyDown(test("skill-tree"), { key });
      await settle();
    },
    type: async (target: Element | string, text: string) => {
      fireEvent.change(typeof target === "string" ? test(target) : target, { target: { value: text } });
      await settle();
    },
    test,
  };
}
export type BankPage = Awaited<ReturnType<typeof openBank>>;
