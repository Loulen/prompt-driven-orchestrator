import { useEffect } from "react";
import { screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetCloseGuards, type CloseGuard } from "../shared/extensions/closeGuard";
import type { PageProps } from "../shared/extensions/contract";
import { openPage, resetPages, usePages } from "../shared/extensions/deepLink";
import { hostReactMajor } from "../shared/extensions/shared";
import { setBundleLoader } from "../shared/extensions/store";
import type { SettingsDaemon } from "../test/settingsDaemon";
import { close, flip, footer, go, marks, openSettings, page, row, section, startSettings, stopSettings } from "../test/settingsScreen";
import { at, click, look, press, settle, shown, type } from "../test/steps";
import { forbid, held } from "../test/workspaceDaemon";
import { SKILLS_CHANGED } from "../skill/store/useSkillBank";
import type { Project } from "../workspace/model/project";

/** Finding one's way in Settings: the rail, the sections, the search, the links that land on a place, the panels that open over it. */

let daemon: SettingsDaemon;
/** Each scroll asked of the browser: where to, and how. */
let scrolls: string[];
beforeEach(() => {
  daemon = startSettings();
  resetPages();
  window.history.replaceState(null, "", "/");
  scrolls = [];
  Element.prototype.scrollIntoView = function (this: HTMLElement, how?: boolean | ScrollIntoViewOptions) {
    const { behavior = "", block } = how as ScrollIntoViewOptions;
    scrolls.push(`${this.id.replace("settings-section-", "")} ${behavior}${block === "start" ? "" : ` ${block}`}`.trim());
  };
  Element.prototype.scrollTo = function (this: HTMLElement, to?: ScrollToOptions | number) {
    scrolls.push(`${this.dataset.testid} to ${(to as ScrollToOptions).top}`);
  };
});
afterEach(async () => {
  await stopSettings();
  resetPages();
  resetCloseGuards();
  delete (Element.prototype as Partial<Element>).scrollIntoView;
  delete (Element.prototype as Partial<Element>).scrollTo;
});

const scrolled = () => scrolls.splice(0);
const category = () => look("settings-header-category")?.[0].replace(/‹.*/, "");
const sections = () => look("settings-subcolumn")?.[0].replace(/‹[^›]*›/g, "");
/** The section lit for a moment, to show where a link landed. */
const lit = () => document.querySelector<HTMLElement>('.set-sec[data-landed="true"]')?.dataset.sectionId ?? null;
const focused = () => (document.activeElement as HTMLElement).dataset.testid;

describe("the rail and the sections", () => {
  it("lists the categories in order, each with its sections, from the mouse or the arrow keys", async () => {
    await openSettings();
    // The whole window under the top bar, whatever the zoom; each page scrolls on its own.
    expect([at("settings-surface").className, at("settings-page-general").className]).toEqual([
      "relative flex h-[calc(100dvh/var(--app-zoom,1)_-_var(--h-topbar)_-_var(--h-appbanner,0px))] w-[calc(100vw/var(--app-zoom,1))] flex-col bg-surface-2",
      "set-page",
    ]);
    const rail = within(screen.getByRole("tablist", { name: "Settings categories" }));
    expect([...at("settings-page-general").querySelectorAll(".set-sec__head > .set-sec__title")].map((title) => title.textContent)).toEqual(["Public URL", "Runtime limits", "Runs", "Environment variables", "Version & update", "Tutorials", "Stats absorptions"]);
    expect([rail.getAllByRole("tab").map((tab) => tab.querySelector(".set-nav__label")?.textContent), category()]).toEqual([
      ["General", "Appearance", "Notifications", "Agents", "Sandbox & worktrees", "Projects", "Telemetry", "System", "Diagnostics", "Extensions"],
      "General",
    ]);
    const visited: unknown[] = [];
    at("settings-category-general").focus();
    for (let step = 0; step < 11; step++) {
      visited.push([category(), sections(), focused()?.replace("settings-category-", "")]);
      expect(await press("ArrowDown")).toBe(false);
    }
    expect(visited).toEqual([
      ["General", "[on Public URL] [Runtime limits] [Runs] [Environment variables] [Version & update] [Tutorials] [Stats absorptions]", "general"],
      ["Appearance", "[on Theme] [Appearance] [Interface]", "appearance"],
      ["Notifications", "[on Waiting alerts]", "notifications"],
      ["Agents", "[on My default] [Harness & models] [Agent profiles] [Pipeline Manager] [Skills]", "agents"],
      ["Sandbox & worktrees", "[on Runs root] [Default sandbox] [Staging profiles] [Worktree provisioning]", "sandbox"],
      ["Projects", "[on Projects] [Clones folder]", "projects"],
      ["Telemetry", "[on OTLP export] [Prometheus /metrics] [Identity] [What is sent]", "telemetry"],
      ["System", "[on Disk]", "system"],
      ["Diagnostics", "[on Bug report] [Price table] [Harness descriptors]", "diagnostics"],
      ["Extensions", "[Installed] [Sources]", "extensions"],
      ["General", "[on Public URL] [Runtime limits] [Runs] [Environment variables] [Version & update] [Tutorials] [Stats absorptions]", "general"],
    ]);
    // One tab stop for the whole rail; other keys stay the browser's.
    expect(new Set(rail.getAllByRole("tab").map((tab) => tab.tabIndex))).toEqual(new Set([0, -1]));
    await press("ArrowUp");
    await press("ArrowUp");
    expect([category(), await press("ArrowLeft"), rail.getAllByRole("tab").filter((tab) => tab.tabIndex === 0).map((tab) => tab.textContent)]).toEqual(["Extensions", true, ["Extensions"]]);
    await go("notifications");
    expect([category(), at("settings-page-notifications").hidden, at("settings-page-general").hidden]).toEqual(["Notifications", false, true]);
  });

  it("scrolls to a section picked in the column, and comes back to it", async () => {
    const settings = await openSettings();
    await click("settings-section-tutorials");
    expect([scrolled(), lit(), sections()]).toEqual([["tutorials smooth"], null, "[Public URL] [Runtime limits] [Runs] [Environment variables] [Version & update] [on Tutorials] [Stats absorptions]"]);
    await settle(700);
    await go("agents");
    await click("settings-section-skills");
    await go("general");
    expect([scrolled(), lit(), sections()]).toEqual([["skills smooth"], null, "[Public URL] [Runtime limits] [Runs] [Environment variables] [Version & update] [on Tutorials] [Stats absorptions]"]);
    // The category comes back with Settings, not after a reload.
    await go("agents");
    await settings.set({ open: false });
    scrolled();
    await settings.set({ open: true });
    expect([category(), sections(), scrolled()]).toEqual(["Agents", "[My default] [Harness & models] [Agent profiles] [Pipeline Manager] [on Skills]", ["skills auto", "skills smooth"]]);
    // A link to one category leaves the place kept in the others.
    await settings.set({ navigateRequest: { nonce: 1, position: { category: "agents", section: "skills" } } });
    await settings.set({ open: false });
    await settings.set({ open: true });
    scrolled();
    await go("general");
    expect([sections(), scrolled()]).toEqual(["[Public URL] [Runtime limits] [Runs] [Environment variables] [Version & update] [on Tutorials] [Stats absorptions]", ["tutorials auto", "tutorials smooth"]]);
    settings.unmount();
    await openSettings();
    expect([category(), scrolled()]).toEqual(["General", []]);
  });
});

describe("a link that lands on a place", () => {
  it("waits for the values, scrolls there at once and lights the section for a moment", async () => {
    let answer = () => {};
    daemon.on("GET /settings", () => new Promise((resolve) => (answer = () => resolve(daemon.settings()))));
    const settings = await openSettings({ initialPosition: { category: "sandbox", section: "staging-profiles" } });
    expect([category(), scrolled(), lit()]).toEqual(["Sandbox & worktrees", [], null]);
    answer();
    await settle();
    expect([scrolled(), lit(), sections()]).toEqual([
      ["staging-profiles auto", "staging-profiles smooth"],
      "staging-profiles",
      "[Runs root] [Default sandbox] [on Staging profiles] [Worktree provisioning]",
    ]);
    await settle(2199);
    expect(lit()).toBe("staging-profiles");
    await settle(1);
    expect(lit()).toBeNull();
    // Another link while open moves there, the edit in progress kept; the same one again lands again.
    await go("general");
    await type("setting-session-cap", "7");
    scrolled();
    const to = (nonce: number, position: object) => settings.set({ navigateRequest: { nonce, position } as never });
    await to(1, { category: "agents", section: "skills" });
    expect([category(), scrolled(), lit(), marks()]).toEqual(["Agents", ["skills auto", "skills smooth"], "skills", ["category general"]]);
    await settle(3000);
    await to(1, { category: "general" });
    expect([category(), lit()]).toEqual(["Agents", null]);
    await to(2, { category: "agents", section: "skills" });
    expect([scrolled(), lit()]).toEqual([["skills auto", "skills smooth"], "skills"]);
    await to(3, { category: "agents" });
    expect([category(), scrolled()]).toEqual(["Agents", ["settings-page-agents to 0"]]);
    await type("settings-search", "reaper");
    await to(4, { category: "general", section: "version-update" });
    expect([category(), (at("settings-search") as HTMLInputElement).value, scrolled(), row("session-cap")]).toEqual(["General", "", ["version-update auto", "version-update smooth"], "<bot> 0/7 {: 7}"]);
  });

  it("lands even when the settings are refused, and on Projects with the project asked", async () => {
    const no = held(forbid("Only an admin reads these settings."));
    daemon.on("GET /settings", () => no.answer());
    const settings = await openSettings({ initialPosition: { category: "general", section: "version-update" } });
    // The section is there before the answer, the ones above it are not: a scroll now would end too high.
    expect([shown("settings-section-body-version-update"), scrolled(), lit()]).toEqual([true, [], null]);
    no.release();
    await settle();
    expect([scrolled(), lit()]).toEqual([["version-update auto", "version-update smooth"], "version-update"]);
    settings.unmount();
    // Shop, and not the first of the list.
    const projects: Project[] = [{ id: "p1", name: "Shop", members: ["/code/shop"] }, { id: "p2", name: "Other", members: [] }];
    const told = vi.fn();
    await openSettings({ projects: { projects, runs: [], onChanged: told }, initialPosition: { category: "projects", project: { projectId: "p1" } } });
    expect(page("projects")!.slice(0, 12)).toEqual([
      "Projects",
      "<zap: Saved at once>‹Saved at once›",
      "[<briefcase> Other 0‹0 repos›]‹Other› [on <briefcase> Shop 1‹1 repo›]‹Shop› [<plus> New project]",
      "Shop‹Shop› [<pencil> Rename project] 0 runs [<sliders-horizontal>Edit]‹Agent, skills, worktree provisioning and extension settings of this project› [<trash2> Delete Shop]",
      "Repository Role Source branch Remote",
      "<folder-git2> /code /shop [<circle-dashed> Not included <chevron-down>]‹Not included› [remote default <chevron-down>]‹Source branch of /code/shop›‹Runs of the Project start from the default branch of the remote (origin/HEAD), fetched› no remote‹no remote› [<x> Remove /code/shop from the project]‹/code/shop›",
      "[<plus>Add repository<chevron-down>]",
      "<lock> Only an admin reads these settings.",
    ]);
    // What may be done with a project, and the repositories used last, are read while its category shows.
    const read = () => [...new Set(daemon.sent(/authorize .*project|recent/).map((l) => l.replace(/ ?[{?].*/, "")))];
    const shows = [read()];
    await go("general");
    read();
    await go("projects");
    shows.push(read());
    expect(shows).toEqual([["POST /authorize", "GET /repos/recent"], ["POST /authorize", "GET /repos/recent"]]);
    // The app under Settings hears of a project changed here.
    daemon.on("DELETE /projects/p1/members", projects[0]);
    expect(told).not.toHaveBeenCalled();
    await click(screen.getByRole("button", { name: "Remove /code/shop from the project" }));
    expect(told).toHaveBeenCalledOnce();
  });

  it("opens Stats on the prices from Diagnostics, and General on a category that no longer exists", async () => {
    const settings = await openSettings({ initialPosition: { category: "gone" } as never });
    expect([category(), at("settings-page-general").hidden]).toEqual(["General", false]);
    await go("diagnostics");
    await click("settings-open-stats-pricing");
    expect(settings.asked()).toEqual(['open Stats {"tab":"cost","pricingOpen":true}']);
  });
});

describe("the search", () => {
  /** What the search leaves on screen: the count, then each section with its rows. */
  const found = () => [
    look("settings-search-count")?.[0] ?? null,
    ...[...document.querySelectorAll<HTMLElement>(".set-sec:not([hidden])")].map((sec) => {
      const head = sec.querySelector(".set-sec__cat")?.textContent ?? "";
      // The stylesheet hides what is neither a row nor one of these in a filtered section.
      const hidden = (r: Element) => (r.closest('.set-sec__body[data-filtered="true"] > :not(.set-row, .set-ablock__point, .set-extra--rows)') ? " (hidden)" : "");
      const rows = [...sec.querySelectorAll(".set-row__name, [data-search-hit]")].map((r) => (r.matches("tr") ? r.querySelector("td") : r)!.textContent + hidden(r));
      return `${head} ${sec.querySelector("h3")!.textContent}: ${rows.join(", ")}`.trim();
    }),
    ...(at("settings-surface").textContent!.includes("No settings") ? ["No settings"] : []),
  ];

  it("finds a setting by its name, its help, its variable or its section, in every category", async () => {
    await openSettings();
    const results: unknown[] = [];
    for (const words of ["  REAPER ", "PDO_GUARD_TIMEOUT_MS", "runtime limits", "cost", "tour", "docker", "gdpr", "nothing like it", "ttl", "full tour", "tutorials", "canvas", "PDO_TELEMETRY_PROMETHEUS", "absorptions"]) {
      await type("settings-search", words);
      results.push([words, found()]);
    }
    expect(results).toEqual([
      ["  REAPER ", ["1", "General › Runtime limits: Reaper TTL"]],
      ["PDO_GUARD_TIMEOUT_MS", ["1", "General › Runtime limits: Guard timeout"]],
      ["runtime limits", ["5", "General › Runtime limits: Concurrent sessions, Reaper TTL, Guard timeout, Support agent idle timeout, Attachments per run"]],
      ["cost", ["3", "Appearance: Runs list · Cost, Run canvas · Cost, Run info tab · Est. cost"]],
      ["tour", ["4", "General › Tutorials: Full tour, Overview, First run, First pipeline"]],
      ["docker", ["1", "Sandbox & worktrees › Default sandbox: Default sandbox"]],
      ["gdpr", ["0", "No settings"]],
      ["nothing like it", ["0", "No settings"]],
      ["ttl", ["1", "General › Runtime limits: Reaper TTL"]],
      ["full tour", ["1", "General › Tutorials: Full tour"]],
      ["tutorials", ["4", "General › Tutorials: Full tour, Overview, First run, First pipeline"]],
      [
        "canvas",
        [
          "9",
          "Appearance: Compact nodes, Run canvas · Model, Run canvas · Iteration, Run canvas · Elapsed time, Run canvas · Cost, Run canvas · Isolation flag, Run canvas · Loop badge, Run canvas · Agent profile marker",
          "Appearance › Interface: Wiring grid",
        ],
      ],
      ["PDO_TELEMETRY_PROMETHEUS", ["1", "Telemetry › Prometheus /metrics: Expose /metrics"]],
      // A section without a row is found by its name.
      ["absorptions", ["0", "General › Stats absorptions:"]],
    ]);
    // A panel shows with its section when the name was found.
    await type("settings-search", "projects");
    expect(at("settings-page-projects").querySelector<HTMLElement>(".set-extra")!.hidden).toBe(false);
    // No category is current under a search, and the column of sections steps aside.
    await type("settings-search", "nothing like it");
    const stops = () => screen.getAllByRole("tab").filter((tab) => tab.tabIndex === 0).map((tab) => tab.textContent);
    expect(document.querySelector<HTMLElement>(".set-nav--sec")!.hidden).toBe(true);
    expect([shown("settings-subcolumn"), category(), look(screen.getByRole("tablist"))![0].includes("[on "), stops(), page("general")]).toEqual([false, undefined, false, ["General"], []]);
    await click(screen.getByRole("button", { name: "Clear" }));
    expect([category(), look("settings-search-count"), (at("settings-search") as HTMLInputElement).value]).toEqual(["General", null, ""]);
  });

  it("shows only what was changed, and leaves on Escape before Settings does", async () => {
    const settings = await openSettings();
    await click("settings-modified-only");
    expect([found(), look(document.querySelector(".set-search")!)]).toEqual([["0", "No settings"], ["<search> {Search settings: (Search settings)} 0", "[on <circle-dot> Modified only]"]]);
    await click(screen.getByRole("button", { name: "Clear" }));
    expect([category(), look("settings-modified-only")]).toEqual(["General", ["[<circle-dot> Modified only]"]]);
    await type("setting-session-cap", "7");
    await go("telemetry");
    await flip("telemetry-otlp");
    await click("settings-modified-only");
    expect(found()).toEqual(["2", "General › Runtime limits: Concurrent sessions", "Telemetry › OTLP export: Export over OTLP"]);
    await type("settings-search", "cap");
    expect(found()).toEqual(["1", "General › Runtime limits: Concurrent sessions"]);
    // A row changed under the search is counted at once.
    await type("settings-search", "");
    await type("setting-session-cap", "20");
    expect(found()).toEqual(["1", "Telemetry › OTLP export: Export over OTLP"]);
    await press("Escape");
    expect([category(), (at("settings-search") as HTMLInputElement).value, settings.asked()]).toEqual(["Telemetry", "", []]);
    await type("settings-search", "reaper");
    await go("agents");
    expect([category(), look("settings-search-count")]).toEqual(["Agents", null]);
    // A link followed meanwhile shows its page whole.
    await click("settings-modified-only");
    await settings.set({ navigateRequest: { nonce: 1, position: { category: "telemetry" } } });
    expect([category(), look("settings-modified-only"), document.querySelector<HTMLElement>(".set-nav--sec")!.hidden]).toEqual(["Telemetry", ["[<circle-dot> Modified only]"], false]);
  });

  it("keeps what is typed in a panel it hides", async () => {
    const settings = await openSettings();
    await go("sandbox");
    await type("staging-env-new-key", "TOKEN");
    await type("settings-search", "reaper");
    await press("Escape");
    // The first Escape only clears the search.
    expect([(at("staging-env-new-key") as HTMLInputElement).value, (at("settings-search") as HTMLInputElement).value, settings.asked()]).toEqual(["TOKEN", "", []]);
    // Settings can close under a search.
    await type("settings-search", "reaper");
    await settings.set({ open: false });
    expect(shown("settings-surface")).toBe(false);
  });
});

describe("the skill bank over Settings (CORE-372)", () => {
  it("opens from Agents, and closes alone on Escape, on its ✕ or for another category", async () => {
    const settings = await openSettings();
    await go("agents");
    const open = async () => {
      at("setting-open-skill-bank").focus();
      await click("setting-open-skill-bank");
    };
    await open();
    expect([look("settings-drawer"), at("settings-drawer").dataset.drawer, at("settings-drawer").className]).toEqual([
      [
        "Skill bank",
        "[<x> Close panel]",
        "<search> {Filter skills: (Filter skills…)}",
        "[<folder> +]‹New folder› [<plus>Add<chevron-down>] {: ()}",
        "0 skills · 0 folders ~/.pdo/skills/<id>/‹/home/me/.pdo/skills›",
        "<file-text>",
        "No skills yet",
        "Import a repo of skills, or paste the text of a SKILL.md. Skills are delivered to every worktree a Run creates, never committed.",
        "[<download>Import from a source] [<clipboard-paste>Paste SKILL.md]",
      ],
      "skills",
      "absolute bottom-0 right-0 top-(--h-topbar) z-20 flex flex-col border-l border-line bg-surface-2 shadow-2xl w-[min(880px,calc(90vw/var(--app-zoom,1)))]",
    ]);
    await press("Escape");
    expect([shown("settings-drawer"), settings.asked(), focused()]).toEqual([false, [], "setting-open-skill-bank"]);
    await open();
    // A folder made in the panel is counted there, and in Settings behind it; the rest of the app reads the bank again.
    const heard = vi.fn();
    window.addEventListener(SKILLS_CHANGED, heard);
    daemon.on("POST /settings/skill-folders", () => {
      const folder = { id: "f1", name: "New folder", parent_id: null, created_at: "", updated_at: "" };
      daemon.state.skills = { ...daemon.state.skills, folders: [folder] };
      return folder;
    });
    await click("skill-new-folder");
    window.removeEventListener(SKILLS_CHANGED, heard);
    expect(heard).toHaveBeenCalledOnce();
    expect([look("settings-drawer")!.find((line) => line.includes("0 skills")), section("skills")![1]]).toEqual(["0 skills · 1 folder ~/.pdo/skills/<id>/‹/home/me/.pdo/skills›", "0 skills · 1 folder [<library>Skill bank]"]);
    await go("agents");
    expect(shown("settings-drawer")).toBe(true);
    await click(within(at("settings-drawer")).getByRole("button", { name: "Close panel" }));
    await settle(500);
    expect([shown("settings-drawer"), focused()]).toEqual([false, "setting-open-skill-bank"]);
    await open();
    await go("sandbox");
    expect(shown("settings-drawer")).toBe(false);
    await go("agents");
    expect(shown("settings-drawer")).toBe(false);
    // Over an edit in progress, Escape closes the panel, then asks about the edit.
    await flip("manager-enabled");
    await open();
    await settings.set({ navigateRequest: { nonce: 1, position: { category: "general" } } });
    expect([shown("settings-drawer"), marks()]).toEqual([false, ["category agents"]]);
    await go("agents");
    await open();
    await press("Escape");
    expect([shown("settings-drawer"), shown("settings-confirm-close")]).toEqual([false, false]);
    await press("Escape");
    expect(shown("settings-confirm-close")).toBe(true);
  });

  it("says who may read it, on both sides", async () => {
    const counts = [];
    for (const n of [1, 2]) {
      const some = <T,>(one: (i: number) => T) => Array.from({ length: n }, (_, i) => one(i));
      daemon.state.skills = { skills: some((i) => ({ id: `s${i}`, name: `skill-${i}` })), folders: some((i) => ({ id: `f${i}`, name: `folder-${i}` })), root_path: "" } as never;
      const { unmount } = await openSettings();
      await go("agents");
      counts.push(section("skills")![1]);
      unmount();
    }
    expect(counts).toEqual(["1 skill · 1 folder [<library>Skill bank]", "2 skills · 2 folders [<library>Skill bank]"]);
    daemon.on("GET /settings/skills", forbid("You may not see the skills."));
    await openSettings();
    await go("agents");
    await click("setting-open-skill-bank");
    expect([section("skills")!.slice(0, 2), look("settings-drawer")]).toEqual([["Skills", "[<library>Skill bank]"], ["Skill bank", "[<x> Close panel]", "<library> You may not see the skills."]]);
  });
});

describe("the tours (#823)", () => {
  it("closes Settings then starts the one picked, and forgets those done on demand", async () => {
    for (const [tour, day] of [["overview", "02"], ["first-run", "04"], ["first-pipeline", "03"]]) localStorage.setItem(`pdo.tour.done.${tour}`, `2026-01-${day}T10:00:00Z`);
    const settings = await openSettings();
    expect(section("tutorials")).toEqual([
      "Tutorials",
      "<monitor: This device, saved at once>‹This device, saved at once› [Reset]‹Forget the checkmarks and the welcome prompt of this browser›",
      "Full tour ~16 min <check: Full tour completed>‹Completed Jan 4› [<play>Start]",
      "Overview‹Canvas, panels, nodes, edges, Triggers. No agent needed. 18 steps.› ~4 min <check: Overview completed>‹Completed Jan 2› [Replay]",
      "First run‹Fill New Run step by step, launch on a throwaway repository. 15 steps.› ~4 min <check: First run completed>‹Completed Jan 4› [Replay]",
      "First pipeline‹An implementer and a tester in a loop, with a verdict. 35 steps.› ~8 min <check: First pipeline completed>‹Completed Jan 3› [Replay]",
    ]);
    await click("tutorials-start-overview");
    expect(settings.asked()).toEqual(["closed", 'start tour "overview"']);
    await click("tutorials-start-full");
    expect([settings.asked(), marks()]).toEqual([["closed", "start the full tour"], []]);
    await click("tutorials-reset");
    expect([section("tutorials"), localStorage.getItem("pdo.tour.done.overview")]).toEqual([
      [
        "Tutorials",
        "<monitor: This device, saved at once>‹This device, saved at once› [Reset]‹Forget the checkmarks and the welcome prompt of this browser›",
        "Full tour ~16 min [<play>Start]",
        "Overview‹Canvas, panels, nodes, edges, Triggers. No agent needed. 18 steps.› ~4 min [Start]",
        "First run‹Fill New Run step by step, launch on a throwaway repository. 15 steps.› ~4 min [Start]",
        "First pipeline‹An implementer and a tester in a loop, with a verdict. 35 steps.› ~8 min [Start]",
      ],
      null,
    ]);
  });
});

describe("what the extensions add", () => {
  let guard: CloseGuard | null;
  const lifted = { location: "settings", id: "panel", label: "Demo panel", type: "section", component: "Panel" };
  const own = (id: string, label: string, component: string) => ({ location: "settings/page", id, label, type: "page", component });
  async function serve(...contributions: object[]) {
    setBundleLoader(async () => ({
      Panel: () => <p>panel of the extension</p>,
      Prefs: ({ context, navigate, extension, shell }: PageProps) => (
        <>
          <p>{`${extension.id} ${context.location} path=${context.path}`}</p>
          <button data-testid="deeper" onClick={() => navigate("deep/inside")} />
          <button data-testid="crumbs" onClick={() => (shell.setBreadcrumb(["Prefs", "Inside"]), shell.setActions(<button>act</button>))} />
        </>
      ),
      Guarded: ({ shell }: PageProps) => {
        useEffect(() => shell.setCloseGuard(guard), [shell]);
        return <button data-testid="close-myself" onClick={() => shell.close()} />;
      },
      Broken: () => {
        throw new Error("boom");
      },
    }));
    daemon.on("GET /ext", [{ id: "demo", name: "Demo", version: "1.0.0", ui: { bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, locations: [], commands: [], contributions } }]);
  }
  const link = (id: string, path = "") => openPage({ key: `demo:${id}`, extension: "demo", location: "settings/page", path });
  /** The frame of Settings without its rail: the header, then the page. */
  const main = () => look("settings-surface")!.filter((line) => !line.includes("[<sliders-horizontal> General]") && !line.includes("[<puzzle> Extensions]"));

  it("gives each page its place in the rail and its address, without the search nor Save", async () => {
    await serve(lifted, own("prefs", "Demo settings", "Prefs"), own("broken", "Broken", "Broken"));
    await openSettings();
    await go("extensions");
    expect(screen.getByRole("navigation", { name: "Extensions sections" })).toBe(at("settings-subcolumn"));
    expect([sections(), section("demo:panel"), window.location.hash]).toEqual([
      "[Installed] [Sources] [Demo panel]",
      ["Demo panel", "<zap: Saved at once>‹Saved at once› D Demo‹Added by the extension Demo 1.0.0›", "panel of the extension"],
      "",
    ]);
    await click(screen.getByRole("button", { name: "Demo panel" }));
    await click(screen.getByRole("button", { name: "Installed" }));
    await click(screen.getByRole("button", { name: "Sources" }));
    expect(scrolled()).toEqual(["demo:panel smooth", "installed smooth", "sources smooth"]);
    // Something left to save in General: the page of the extension offers no Save, which would not be its own.
    await go("general");
    await type(within(at("setting-row-session-cap")).getByRole("spinbutton"), "25");
    const bars = [footer()];
    for (const category of ["demo:prefs", "general"]) {
      await go(category);
      bars.push(footer());
    }
    await click(screen.getByRole("button", { name: "Discard" }));
    const unsaved = ["1 unsaved [Discard] [SaveCtrl S]‹Save (Ctrl+S)›"];
    expect([bars, footer()]).toEqual([[unsaved, null, unsaved], null]);
    await go("demo:prefs");
    expect([main(), window.location.hash]).toEqual([["<icon>Settings", "Demo settings‹Demo settings›", "[<x> Close settings]", "demo settings/page path=", "[] []"], "#/ext/demo/settings/page"]);
    // Ctrl+S is the page's, not the form's.
    expect(await press("s", { ctrlKey: true })).toBe(true);
    await click("deeper");
    await click("crumbs");
    expect([main(), window.location.hash]).toEqual([
      [
        "<icon>Settings",
        "Demo settings‹Demo settings› Prefs <chevron-right> Inside",
        "[act]",
        "[<x> Close settings]",
        "demo settings/page path=deep/inside",
        "[] []",
      ],
      "#/ext/demo/settings/page/deep/inside",
    ]);
    // A page that throws keeps to its own place.
    vi.spyOn(console, "error").mockImplementation(() => {});
    vi.spyOn(console, "warn").mockImplementation(() => {});
    await go("demo:broken");
    expect([shown("extension-failed-demo"), shown("settings-category-general"), main().join().includes("[act]")]).toEqual([true, true, false]);
    await go("general");
    expect([row("session-cap"), window.location.hash, usePages.getState().open]).toEqual(["<bot> 0/20 {: 20}", "", null]);
  });

  it("draws its sections under its own icon, else the one of its page, else its initial", async () => {
    // jsdom loads no picture: each one loads at once.
    vi.stubGlobal("Image", class {
      onload = () => {};
      set src(_: string) {
        queueMicrotask(() => this.onload());
      }
    });
    await serve(lifted);
    const ui = (over: object, ...contributions: object[]) => ({ bundle_url: "/ext/demo/ui.js", react_major: hostReactMajor(), ui_module_major: null, locations: [], commands: [], contributions: [lifted, ...contributions], ...over });
    daemon.on("GET /ext", [
      { id: "plain", name: "Plain", version: "1.0.0", ui: ui({}) },
      { id: "paged", name: "Paged", version: "1.0.0", ui: ui({}, { ...own("prefs", "Paged settings", "Prefs"), icon: "/page.svg" }) },
      { id: "drawn", name: "Drawn", version: "1.0.0", ui: ui({ icon: "/own.svg" }, { ...own("prefs", "Drawn settings", "Prefs"), icon: "/page.svg" }) },
    ]);
    await openSettings();
    await go("extensions");
    const icon = (id: string) => {
      const mark = document.querySelector<HTMLElement>(`[data-section-id="${id}:panel"] [data-testid^="extension-icon"]`)!;
      return mark.textContent || mark.style.mask.match(/url\("?(.*?)"?\)/)?.[1];
    };
    expect(["plain", "paged", "drawn"].map(icon)).toEqual(["P", "/page.svg", "/own.svg"]);
  });

  it("follows a deep link, and leaves it on close", async () => {
    await serve(own("prefs", "Demo settings", "Prefs"));
    link("prefs", "a/b");
    const settings = await openSettings();
    expect(main()).toEqual(["<icon>Settings", "Demo settings‹Demo settings›", "[<x> Close settings]", "demo settings/page path=a/b", "[] []"]);
    await close();
    await settings.set({ open: false });
    expect([settings.asked(), usePages.getState().open, window.location.hash]).toEqual([["closed"], null, ""]);
    // Opened again on the same page, Settings gives it its address back.
    await settings.set({ open: true });
    expect([usePages.getState().open?.path, window.location.hash]).toEqual(["", "#/ext/demo/settings/page"]);
    await go("agents");
    await click("setting-open-skill-bank");
    link("prefs");
    await settle();
    expect([shown("settings-drawer"), shown("deeper")]).toEqual([false, true]);
  });

  it("lands on a section of an extension, even one that arrives late", async () => {
    let arrive = () => {};
    await serve(lifted);
    const entries = await fetch("/ext").then((r) => r.json());
    daemon.on("GET /ext", () => new Promise((resolve) => (arrive = () => resolve(entries))));
    const settings = await openSettings({ initialPosition: { category: "extensions", section: "demo:panel" } });
    expect([category(), lit()]).toEqual(["Extensions", null]);
    arrive();
    await settle();
    expect([scrolled(), lit()]).toEqual([["demo:panel auto"], "demo:panel"]);
    await settle(2200);
    expect(lit()).toBeNull();
    await settings.set({ navigateRequest: { nonce: 1, position: { category: "extensions" } } });
    expect([scrolled(), lit()]).toEqual([["installed"], null]);
  });

  it("asks a page before leaving it (IIP-11)", async () => {
    await serve(own("prefs", "Demo settings", "Prefs"), own("guarded", "Guarded", "Guarded"));
    let answer: boolean | Promise<boolean> = false;
    guard = vi.fn(() => answer);
    link("guarded");
    const settings = await openSettings();
    const here = () => [settings.asked(), shown("close-myself"), vi.mocked(guard!).mock.calls.length];
    await close();
    await press("Escape");
    await settings.set({ closeRequest: 1 });
    await go("demo:prefs");
    expect(here()).toEqual([["stays open", "stays open", "stays open"], true, 4]);
    // The entry on screen is not a leave; a yes lets the switch through.
    await go("demo:guarded");
    answer = Promise.resolve(true);
    await go("demo:prefs");
    expect([here(), shown("deeper")]).toEqual([[[], false, 5], true]);
    // A guard that throws does not lock the user in, and the page closes itself without being asked.
    await go("demo:guarded");
    await click("close-myself");
    expect(here()).toEqual([["closed"], true, 5]);
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    vi.mocked(guard!).mockImplementation(() => {
      throw new Error("boom");
    });
    await press("Escape");
    expect([here(), error.mock.calls.length > 0, footer()]).toEqual([[["closed"], true, 6], true, null]);
    // A change not saved is asked about when the page closes itself too.
    await go("general");
    await type("setting-session-cap", "7");
    await go("demo:guarded");
    await click("close-myself");
    expect([settings.asked(), shown("settings-confirm-close")]).toEqual([[], true]);
  });
});
