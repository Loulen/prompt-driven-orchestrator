import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { settle } from "../test/daemon";
import { seen } from "../test/seen";
import { API, SHOP, run } from "../test/runEntry";
import { aroundEachList, choose, header, inRow, key, list, names, on, open, part, press, rows, said, serve, settled, type } from "../test/runsList";

/** What narrows the Runs list: the filters behind its funnel, the search. */
aroundEachList();

const PROJECTS = [{ id: "P1", name: "Shop", members: [SHOP, API] }, { id: "P2", name: "Mobile", members: [SHOP] }];
const TRIGGERS = [{ id: "t1", name: "Nightly" }, { id: "t2", name: "Weekly" }];
const RUNS = [
  run("cart", { project_id: "P1", triggered_by: "t1" }),
  run("pay", { project_id: "P1", pipeline_name: "review", status: "completed" }),
  run("app", { project_id: "P2", triggered_by: "gone" }),
  run("docs", { effective_repo: "/home/me/docs", pipeline_name: "", provenance: { label: "SHOP-12", link: "#/ext/tickets/12", extension: "tickets" } }),
  run("docs2", { effective_repo: "/home/me/docs", provenance: { label: "SHOP-12", link: "#/ext/tickets/12", extension: "tickets" } }),
  run("old pay", { status: "archived", project_id: "P1", pipeline_name: "review" }),
  run("old cart", { status: "archived", project_id: "P1" }),
];
const SEED = { runs: RUNS, projects: PROJECTS, triggers: TRIGGERS, pipelines: ["ship", "triage"] };
const funnel = async () => (fireEvent.click(screen.getByTestId("run-filter-funnel")), settled());
/** Open the choices of `axis`, and read them. */
const choices = async (axis: string) => {
  const button = screen.getByRole("button", { name: axis });
  fireEvent.pointerDown(button);
  if (button.getAttribute("aria-expanded") !== "true") fireEvent.click(button);
  await settled();
  return seen(screen.getByRole("listbox", { name: axis }), { titles: true });
};
const pick = async (name: string | RegExp) => (fireEvent.click(screen.getByRole("option", { name })), settled());
const only = async (name: string | RegExp) => (fireEvent.click(within(screen.getByRole("option", { name })).getByText("Only")), settled());
/** The last question about the archived Runs. */
const archived = () =>
  list.asked(/archived=only/).at(-1)!.replace("GET /runs?archived=only&", "").replace(/&?offset=0&limit=(0|50)$/, "")
    // An instant, as a clock says it here.
    .replace(/\d{4}-\d\d-\d\dT[\d:.]+Z/g, (at) => new Date(at).toLocaleString("sv-SE").slice(0, 16));

it("offers behind the funnel a line per filter, whose choices come from the Runs and from what the instance knows", async () => {
  await open(SEED);
  expect([header(), part("run-filter-menu")]).toEqual(["[<search> Search runs] [<funnel> Filter] [<plus> New run]", ["(no run-filter-menu)"]]);
  await funnel();
  expect(part("run-filter-menu", true)).toEqual([
    "<folder-git2> Project‹Project›",
    "[All <chevron-down>]‹All›",
    "<workflow> Pipeline‹Pipeline›",
    "[All <chevron-down>]‹All›",
    "<user-round> Launched by‹Launched by›",
    "[Anyone <chevron-down>]‹Anyone›",
    "<calendar> Date‹Date›",
    "[on Active] [Started]",
    "[Any time <chevron-down>]‹Any time›",
    "No filter‹Kept on this browser, the Date excepted› [off <x>Clear all]",
  ]);
  expect(await choices("Project")).toEqual([
    "[{} Mobile [Only]‹Only Mobile›]‹Mobile›",
    "[{} Shop [Only]‹Only Shop›]‹Shop›",
    "[{} docs [Only]‹Only docs›]‹docs›",
  ]);
  expect(await choices("Pipeline")).toEqual([
    "[{} (unnamed) [Only]‹Only (unnamed)›]‹(unnamed)›",
    "[{} review [Only]‹Only review›]‹review›",
    "[{} ship [Only]‹Only ship›]‹ship›",
    "[{} triage [Only]‹Only triage›]‹triage›",
  ]);
  expect(await choices("Launched by")).toEqual([
    "[{} <user-round> By hand [Only]‹Only By hand›]‹By hand›",
    "[{} <zap> A trigger [Only]‹Only A trigger›]‹A trigger›",
    "Triggers",
    "[{} gone [Only]‹Only gone›]‹gone›",
    "[{} Nightly [Only]‹Only Nightly›]‹Nightly›",
    "[{} Weekly [Only]‹Only Weekly›]‹Weekly›",
    "[{} <external-link> An external source [Only]‹Only An external source›]‹An external source›",
    "External sources",
    "[{} SHOP-12 2 [Only]‹Only SHOP-12›]‹SHOP-12 (tickets)›",
  ]);
});

it("keeps the Runs of any choice of a filter and of every filter, the archived ones asked of the daemon", async () => {
  await open(SEED);
  const lit = () => screen.getByTestId("run-filter-funnel").dataset.on;
  const before = lit();
  await funnel();
  await choices("Project");
  await pick(/^Mobile/);
  expect([rows(), archived(), header()]).toEqual([
    ["<chevron-down> Mobile 1", "<loader-circle: Running> app [<zap> Trigger: gone] | ship 10m", "<chevron-right> Archived 2"],
    "project=project:P2",
    "[<search> Search runs] [<funnel> 1] [<x> Clear filters] [<plus> New run]",
  ]);
  expect(screen.getByTestId("run-filter-funnel").getAttribute("aria-label")).toEqual("Filters · 1 active");
  // The funnel is lit while something is filtered.
  expect([before, lit()]).toEqual([undefined, "true"]);
  await pick(/^docs/);
  expect([names(), archived(), part("run-filter-project"), header()]).toEqual([
    ["app", "docs", "docs2"],
    "project=project:P2,/home/me/docs",
    ["<folder-git2> Project", "[2 projects <chevron-down>]"],
    "[<search> Search runs] [<funnel> 1] [<x> Clear filters] [<plus> New run]",
  ]);
  expect(part("run-filter-count")).toEqual(["1 filter"]);
  await choices("Pipeline");
  await pick("(unnamed)");
  expect([names(), archived(), header(), part("run-filter-count")]).toEqual([
    ["docs"],
    "project=project:P2,/home/me/docs&pipeline=__none__",
    "[<search> Search runs] [<funnel> 2] [<x> Clear filters] [<plus> New run]",
    ["2 filters"],
  ]);
  expect(screen.getByTestId("run-filter-funnel").getAttribute("aria-label")).toEqual("Filters · 2 active");
  expect(screen.getByTestId("run-filter-funnel")).toHaveAttribute("data-on");
  await choices("Project");
  await only("Shop");
  await choices("Pipeline");
  await only("review");
  expect([rows(), archived()]).toEqual([
    ["<chevron-down> Shop 1", "<circle-check: Completed> pay | review 5m", "<chevron-right> Archived 1"],
    "project=project:P1&pipeline=review",
  ]);
  await pick("ship");
  await choices("Launched by");
  await pick("By hand");
  await pick("Nightly");
  expect(["pipeline", "trigger"].map((axis) => part(`run-filter-${axis}`))).toEqual([["<workflow> Pipeline", "[2 pipelines <chevron-down>]"], ["<user-round> Launched by", "[2 launchers <chevron-down>]"]]);
  await press("Clear all");
  expect([names(), archived(), header(), part("run-filter-count")]).toEqual([
    ["app", "cart", "pay", "docs", "docs2"],
    "",
    "[<search> Search runs] [<funnel> Filter] [<plus> New run]",
    ["No filter"],
  ]);
  await choices("Launched by");
  const launched: Record<string, unknown> = {};
  for (const by of ["By hand", "A trigger", "Nightly", "gone", "An external source", "SHOP-12"]) {
    await only(new RegExp(`^${by}`));
    launched[by] = [rows(), archived()];
  }
  expect(launched).toEqual({
    "By hand": [["<chevron-down> Shop 1", "<circle-check: Completed> pay | review 5m", "<chevron-right> Archived 2"], "launched_by=__manual__"],
    "A trigger": [
      [
        "<chevron-down> Mobile 1",
        "<loader-circle: Running> app [<zap> Trigger: gone] | ship 10m",
        "<chevron-down> Shop 1",
        "<loader-circle: Running> cart [<zap> Trigger: Nightly] | ship 10m",
        "<chevron-right> Archived 2",
      ],
      "launched_by=__trigger__",
    ],
    "Nightly": [
      ["<chevron-down> Shop 1", "<loader-circle: Running> cart [<zap> Trigger: Nightly] | ship 10m", "<chevron-right> Archived 2"],
      "launched_by=t1",
    ],
    "gone": [
      ["<chevron-down> Mobile 1", "<loader-circle: Running> app [<zap> Trigger: gone] | ship 10m", "<chevron-right> Archived 2"],
      "launched_by=gone",
    ],
    "An external source": [
      ["<loader-circle: Running> docs [SHOP-12] | 10m", "<loader-circle: Running> docs2 [SHOP-12] | ship 10m", "<chevron-right> Archived 2"],
      "launched_by=__source__",
    ],
    "SHOP-12": [
      ["<loader-circle: Running> docs [SHOP-12] | 10m", "<loader-circle: Running> docs2 [SHOP-12] | ship 10m", "<chevron-right> Archived 2"],
      "launched_by=__source__:tickets:SHOP-12",
    ],
  });
  await pick("By hand");
  expect([names(), archived()]).toEqual([["pay", "docs", "docs2"], "launched_by=__source__:tickets:SHOP-12,__manual__"]);
  await press("Clear filters");
  expect([names().length, header()]).toEqual([5, "[<search> Search runs] [<funnel> Filter] [<plus> New run]"]);
});

it("keeps by date the Runs active or started in the range, both of its days included", async () => {
  const span = (from: string, to: string) => ({ from, to });
  await open({
    runs: [
      run("today", { started_at: on(1, "00:00") }),
      run("overnight", { started_at: on(-1, "23:00"), activity: [span(on(-1, "23:00"), on(0, "01:00"))] }),
      run("twice", { started_at: on(-20), activity: [span(on(-20), on(-20, "11:00")), span(on(1, "09:00"), on(1, "09:05"))] }),
      run("week", { started_at: on(-6, "00:00") }),
      run("eight days", { started_at: on(-7, "23:59") }),
      run("month", { started_at: on(-29, "00:00") }),
      run("before", { started_at: on(-30, "23:59") }),
      run("undated", { started_at: null }),
    ],
  });
  await funnel();
  const found: Record<string, unknown> = {};
  const range = async (label: string) => {
    fireEvent.click(screen.getByRole("button", { name: "Date" }));
    await settled();
    await pick(label);
    return [names(), archived()];
  };
  for (const mode of ["Active", "Started"]) {
    fireEvent.click(screen.getByRole("radio", { name: mode }));
    await settled();
    for (const label of ["Today", "Yesterday", "Last 7 days", "Last 30 days"]) found[`${mode} ${label}`] = (await range(label))[0];
  }
  expect(found).toEqual({
    "Active Today": ["today", "twice"],
    "Active Yesterday": ["overnight"],
    "Active Last 7 days": ["today", "overnight", "twice", "week"],
    "Active Last 30 days": ["today", "overnight", "twice", "week", "eight days", "month"],
    "Started Today": ["today"],
    "Started Yesterday": [],
    "Started Last 7 days": ["today", "overnight", "week"],
    "Started Last 30 days": ["today", "overnight", "twice", "week", "eight days", "month"],
  });
  expect([archived(), screen.getAllByRole("radio").map((el) => el.getAttribute("title"))]).toEqual([
    "date_mode=started&date_from=2026-11-01 00:00&date_to=2026-12-02 00:00",
    [null, null],
  ]);
  // The custom range starts from the days of the preset, and takes its days in any order.
  await range("Yesterday");
  await range("Custom range");
  const [from, to] = [screen.getByLabelText("From"), screen.getByLabelText("To")];
  expect([part("run-filter-date"), names()]).toEqual([
    ["<calendar> Date", "[Active] [on Started]", "[Custom range <chevron-down>]", "{From: 2026-11-30} <arrow-right> {To: 2026-11-30}"],
    [],
  ]);
  await type(from, "2026-11-25");
  expect([names(), archived()]).toEqual([["overnight"], "date_mode=started&date_from=2026-11-25 00:00&date_to=2026-12-01 00:00"]);
  await type(from, "2026-12-01");
  await type(to, "2026-11-25");
  expect([names(), archived()]).toEqual([["today", "overnight"], "date_mode=started&date_from=2026-11-25 00:00&date_to=2026-12-02 00:00"]);
  await type(to, "");
  expect(part("run-filter-date")).toEqual([
    "<calendar> Date",
    "[Active] [on Started]",
    "[Custom range <chevron-down>]",
    "{From: 2026-12-01} <arrow-right> {To: 2026-11-25}",
  ]);
  await range("Any time");
  expect([names().length, header(), archived()]).toEqual([8, "[<search> Search runs] [<funnel> Filter] [<plus> New run]", ""]);
  await range("Custom range");
  expect(part("run-filter-date")).toEqual([
    "<calendar> Date",
    "[Active] [on Started]",
    "[Custom range <chevron-down>]",
    "{From: 2026-12-01} <arrow-right> {To: 2026-12-01}",
  ]);
});

it("keeps the filters on this browser, the date excepted, and forgets a choice that is gone", async () => {
  await open(SEED);
  await funnel();
  await choices("Pipeline");
  await pick("review");
  await choices("Project");
  await pick("Shop");
  await choices("Launched by");
  await pick("By hand");
  fireEvent.click(screen.getByRole("button", { name: "Date" }));
  await settled();
  await pick("Today");
  expect([header(), names()]).toEqual(["[<search> Search runs] [<funnel> 4] [<x> Clear filters] [<plus> New run]", ["pay"]]);
  await open(SEED);
  expect([header(), names(), archived()]).toEqual([
    "[<search> Search runs] [<funnel> 3] [<x> Clear filters] [<plus> New run]",
    ["pay"],
    "project=project:P1&pipeline=review&launched_by=__manual__",
  ]);
  // Its Projet, its Pipeline gone: the list is not emptied by what nobody can see. The source an archived Run alone may have is kept.
  await open({ runs: [run("cart")], triggers: TRIGGERS });
  expect([header(), names(), archived()]).toEqual([
    "[<search> Search runs] [<funnel> 1] [<x> Clear filters] [<plus> New run]",
    ["cart"],
    "launched_by=__manual__",
  ]);
  localStorage.setItem("pdo.runs.filter", JSON.stringify({ projects: ["/home/me/old"], pipelines: "ship", launchers: ["__source__:tickets:SHOP-1", 3], attributes: { a: 1, b: "x" }, projectAttributes: "ab" }));
  await open({ runs: [run("cart")] });
  expect([header(), rows(), archived()]).toEqual([
    "[<search> Search runs] [<funnel> 3] [<x> Clear filters] [<plus> New run]",
    ["<funnel> No match [Clear filters]"],
    "project=/home/me/old&launched_by=__source__:tickets:SHOP-1&attr.b=x",
  ]);
  for (const broken of ["{", "null", "3"]) {
    localStorage.setItem("pdo.runs.filter", broken);
    await open({ runs: [run("cart")] });
    expect([header(), names()]).toEqual(["[<search> Search runs] [<funnel> Filter] [<plus> New run]", ["cart"]]);
  }
});

it("says when nothing matches, and gives the list back", async () => {
  await open(SEED);
  await funnel();
  await choices("Pipeline");
  await pick("triage");
  expect([rows(), archived(), part("runs-empty")]).toEqual([["<funnel> No match [Clear filters]"], "pipeline=triage", ["(no runs-empty)"]]);
  fireEvent.click(within(screen.getByTestId("run-filter-empty")).getByRole("button"));
  await settled();
  expect(names()).toEqual(["app", "cart", "pay", "docs", "docs2"]);
});

it("keeps a parent as the way to a child that matches, open, its counts still those of all its children", async () => {
  localStorage.setItem("pdo.ui.childRunsExpanded", "false");
  const runs = [run("epic", { pipeline_name: "orchestrate" }), run("login", { parent_run_id: "epic" }), run("logout", { parent_run_id: "epic", status: "failed" }), run("review", { parent_run_id: "login", pipeline_name: "review" }), run("solo", { pipeline_name: "triage" }), run("old", { status: "archived", pipeline_name: "orchestrate" }), run("late", { parent_run_id: "old" })];
  await open({ runs, elements: { "child-pills": true, parent: true } });
  await funnel();
  await choices("Pipeline");
  await pick("review");
  expect(rows()).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> epic <loader-circle: 2 running child runs>2 <circle-x: 1 failed child run>1 | orchestrate 10m",
    "· [<chevron-down> Collapse child runs] <loader-circle: Running> login <loader-circle: 1 running child run>1 | ship 10m",
    "· · <loader-circle: Running> review | review 10m",
  ]);
  await inRow("login", "Collapse child runs");
  expect(names()).toEqual(["epic", "login"]);
  await press("Expand all child runs");
  await press("Collapse all child runs");
  expect([names(), header()]).toEqual([
    ["epic"],
    "[<search> Search runs] [<funnel> 1] [<x> Clear filters] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
  ]);
  await press("Clear filters");
  expect(names()).toEqual(["epic", "solo", "late"]);
  // A parent the filter hides is reached all the same: the filter goes.
  await choices("Pipeline");
  await only("ship");
  await press("Expand all child runs");
  expect(rows()).toEqual([
    "[<chevron-down> Collapse child runs] <loader-circle: Running> epic <loader-circle: 2 running child runs>2 <circle-x: 1 failed child run>1 | orchestrate 10m",
    "· <loader-circle: Running> login | ship 10m",
    "· <circle-x: Failed> logout | ship 5m",
    "<loader-circle: Running> late | ship <corner-left-up> old 10m",
  ]);
  await press("Collapse all child runs");
  expect(names()).toEqual(["epic", "late"]);
  await inRow("late", "Go to parent run old");
  expect([header(), names(), said]).toEqual([
    "[<search> Search runs] [<funnel> Filter] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
    ["epic", "solo", "late", "old"],
    ["open old"],
  ]);
});

it("hands the extensions their own line among the filters: on the Runs, and on their Projet", async () => {
  const button = (key: string, value: string) =>
    function Filter({ filter, setFilter, label }: { filter: Record<string, string>; setFilter: (next: Record<string, string>) => void; label: string }) {
      return <button type="button" onClick={() => setFilter({ ...filter, [key]: value })}>{`${label}: ${filter[key] ?? "any"}`}</button>;
    };
  const seed = {
    runs: [run("mine", { attributes: { "demo/by": "alice" }, project_id: "P1" }), run("his", { attributes: { "demo/by": "bob" }, project_id: "P1" }), run("app", { attributes: { "demo/by": "alice" }, project_id: "P2" }), run("none", { attributes: { "demo/by": "alice" }, project_id: "gone" })],
    projects: [{ ...PROJECTS[0], attributes: { "demo/team": "web" } }, PROJECTS[1]],
  };
  const ext = () => serve([["runs/filter", "list_filter", "by", "By"], ["projects/filter", "list_filter", "team", "Team"]], { By: button("demo/by", "alice"), Team: button("demo/team", "web") });
  await open({ ...seed, ext: ext() });
  await funnel();
  expect(part("run-filter-menu", true).slice(-4)).toEqual([
    "---",
    "[By: any]‹By · Demo›",
    "[Team: any]‹Team · Project · Demo›",
    "No filter‹Kept on this browser, the Date excepted› [off <x>Clear all]",
  ]);
  await press("By: any");
  expect([names(), archived(), header()]).toEqual([
    ["app", "mine", "none"],
    "attr.demo/by=alice",
    "[<search> Search runs] [<funnel> 1] [<x> Clear filters] [<plus> New run]",
  ]);
  await press("Team: any");
  expect([names(), archived(), header(), part("run-filter-menu").slice(-4)]).toEqual([
    ["mine"],
    "attr.demo/by=alice&project_attr.demo/team=web",
    "[<search> Search runs] [<funnel> 2] [<x> Clear filters] [<plus> New run]",
    ["---", "[By: alice]", "[Team: web]", "2 filters [<x>Clear all]"],
  ]);
  await open({ ...seed, ext: ext() });
  expect([names(), archived(), header()]).toEqual([
    ["mine"],
    "attr.demo/by=alice&project_attr.demo/team=web",
    "[<search> Search runs] [<funnel> 2] [<x> Clear filters] [<plus> New run]",
  ]);
  await press("Clear filters");
  expect([names(), archived()]).toEqual([["app", "mine", "his", "none"], ""]);
});

it("finds a Run by a few letters of its name, its Pipeline or its id, the archived ones too, and forgets the search", async () => {
  const runs = [run("r1", { name: "Retro week 17" }), run("r2", { name: "Disk sweep", pipeline_name: "auto-triage" }), run("20261201-ab", { name: undefined }), run("o1", { name: "Old retro", status: "archived" }), run("o2", { name: "Older", status: "archived" })];
  await open({ runs });
  await press("Search runs");
  const field = screen.getByTestId("run-search-input");
  expect([header(), part("run-search"), document.activeElement === field]).toEqual([
    "[on <search> Search runs] [<funnel> Filter] [<plus> New run]",
    ["<search> {Search runs: (Search runs)} [<x> Clear search]"],
    true,
  ]);
  const found: Record<string, unknown> = {};
  for (const query of ["retro", " retro ", "r w 17", "TRIAGE", "1201-ab", "zzzz", "  "]) {
    await type(field, query);
    await settle(400);
    found[query] = [rows(), [...document.querySelectorAll(".sh-rs-hit")].map((el) => el.textContent), part("run-search").at(-1), archived()];
  }
  expect(found).toEqual({
    "retro": [
      ["<loader-circle: Running> Retro week 17 | ship 10m", "<chevron-right> Archived 1"],
      ["Retro"],
      "<search> {Search runs: retro} 2 runs [<x> Clear search]",
      "q=retro",
    ],
    " retro ": [
      ["<loader-circle: Running> Retro week 17 | ship 10m", "<chevron-right> Archived 1"],
      ["Retro"],
      "<search> {Search runs: retro } 2 runs [<x> Clear search]",
      "q=retro",
    ],
    "r w 17": [
      ["<loader-circle: Running> Retro week 17 | ship 10m"],
      ["R", "w", "17"],
      "<search> {Search runs: r w 17} 1 run [<x> Clear search]",
      "q=r w 17",
    ],
    "TRIAGE": [
      ["<loader-circle: Running> Disk sweep | auto-triage 10m"],
      ["triage"],
      "<search> {Search runs: TRIAGE} 1 run [<x> Clear search]",
      "q=TRIAGE",
    ],
    "1201-ab": [["<loader-circle: Running> 20261201-ab | ship 10m"], [], "<search> {Search runs: 1201-ab} 1 run [<x> Clear search]", "q=1201-ab"],
    "zzzz": [["<funnel> No match [Clear filter and search]"], [], "<search> {Search runs: zzzz} 0 runs [<x> Clear search]", "q=zzzz"],
    "  ": [
      [
        "<loader-circle: Running> Retro week 17 | ship 10m",
        "<loader-circle: Running> Disk sweep | auto-triage 10m",
        "<loader-circle: Running> 20261201-ab | ship 10m",
        "<chevron-right> Archived 2",
      ],
      [],
      "<search> {Search runs: } [<x> Clear search]",
      "",
    ],
  });
  await type(field, "zzzz");
  await settle(400);
  await press("Clear filter and search");
  expect([names(), part("run-search"), localStorage.getItem("pdo.runs.filter")]).toEqual([
    ["Retro week 17", "Disk sweep", "20261201-ab"],
    ["(no run-search)"],
    "{\"projects\":[],\"pipelines\":[],\"launchers\":[],\"attributes\":{},\"projectAttributes\":{}}",
  ]);
  // The key « / », but where one writes.
  await key({ key: "/", ctrlKey: true }, document.body);
  expect(part("run-search")).toEqual(["(no run-search)"]);
  await key({ key: "/" }, document.body);
  await type(screen.getByTestId("run-search-input"), "disk");
  await settle(400);
  await key({ key: "/" }, screen.getByTestId("run-search-input"));
  expect([part("run-search"), names()]).toEqual([["<search> {Search runs: disk} 1 run [<x> Clear search]"], ["Disk sweep"]]);
  act(() => (document.activeElement as HTMLElement).blur());
  await key({ key: "/" }, document.body);
  expect(document.activeElement === screen.getByTestId("run-search-input")).toEqual(true);
  await key({ key: "Escape" }, screen.getByTestId("run-search-input"));
  expect([names(), header()]).toEqual([["Retro week 17", "Disk sweep", "20261201-ab"], "[<search> Search runs] [<funnel> Filter] [<plus> New run]"]);
  await press("Search runs");
  await type(screen.getByTestId("run-search-input"), "disk");
  await press("Clear search");
  expect([names(), part("run-search")]).toEqual([["Retro week 17", "Disk sweep", "20261201-ab"], ["(no run-search)"]]);
  await press("Search runs");
  await press("Search runs");
  expect(part("run-search")).toEqual(["(no run-search)"]);
});

it("opens Archived when the search finds archived Runs alone, and folds it again after, unless the reader took it over", async () => {
  const seed = { runs: [run("live", { name: "Login" }), run("o1", { name: "Old retro", status: "archived" }), run("o2", { name: "Old retro 2", status: "archived" })] };
  const search = async (query: string) => {
    if (part("run-search")[0] === "(no run-search)") await press("Search runs");
    await type(screen.getByTestId("run-search-input"), query);
    await settle(400);
  };
  await open(seed);
  await search("login");
  expect(rows()).toEqual(["<loader-circle: Running> Login | ship 10m"]);
  await search("retro");
  expect([rows(), part("run-search")]).toEqual([
    ["<chevron-down> Archived 2", "<circle-check: Completed> Old retro | ship 2m", "<circle-check: Completed> Old retro 2 | ship 2m"],
    ["<search> {Search runs: retro} 2 runs [<x> Clear search]"],
  ]);
  await search("");
  expect(rows()).toEqual(["<loader-circle: Running> Login | ship 10m", "<chevron-right> Archived 2"]);
  // What was found before opens nothing for the words being typed.
  const typing = [];
  for (const ms of [0, 400]) {
    await type(screen.getByTestId("run-search-input"), "nobody");
    await settle(ms);
    typing.push(rows());
  }
  expect(typing).toEqual([
    ["<chevron-right> Archived 2"],
    ["<funnel> No match [Clear filter and search]"],
  ]);
  // Folded and opened again by hand, it stays.
  await search("retro");
  await press("Collapse Archived");
  expect(rows()).toEqual(["<chevron-right> Archived 2"]);
  await press("Expand Archived");
  await search("");
  expect(rows()).toEqual([
    "<loader-circle: Running> Login | ship 10m",
    "<chevron-down> Archived 2",
    "<circle-check: Completed> Old retro | ship 2m",
    "<circle-check: Completed> Old retro 2 | ship 2m",
  ]);
  // So does it on the Run open in it.
  await open(seed);
  await search("retro");
  await choose("o1");
  await press("Clear search");
  expect(rows()).toEqual([
    "<loader-circle: Running> Login | ship 10m",
    "<chevron-down> Archived 2",
    "> <circle-check: Completed> Old retro | ship 2m",
    "<circle-check: Completed> Old retro 2 | ship 2m",
  ]);
  await open(seed);
  await press("Expand Archived");
  await search("retro");
  await press("Clear search");
  expect(rows()).toEqual([
    "<loader-circle: Running> Login | ship 10m",
    "<chevron-down> Archived 2",
    "<circle-check: Completed> Old retro | ship 2m",
    "<circle-check: Completed> Old retro 2 | ship 2m",
  ]);
});
