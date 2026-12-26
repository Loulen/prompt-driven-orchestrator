import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { later, settle, Status } from "../test/daemon";
import { drawScroller } from "../test/scroller";
import { API, SHOP, run } from "../test/runEntry";
import { at } from "../test/clock";
import { aroundEachList, check, choose, header, hint, inRow, key, list, names, open, part, press, row, rows, said, scrolled, settled, type } from "../test/runsList";

/** The Runs list as a tree, by Projet, with its section Archived. */
aroundEachList();

const archived = (id: string, over: object = {}) => run(id, { status: "archived", ...over });
/** The page works through a refresh of the lists (they wait 300 ms for one another). */
const refreshed = async () => (await settle(320), settled());
const event = async (kind: string, run_id: string) => (await list.emit({ type: "event", event: { run_id, kind, payload: {} } }), refreshed());

/** An epic, its two children, the child of one, and Runs beside them. */
const FAMILY = [
  run("epic", { name: "Epic" }),
  run("login", { name: "Login", parent_run_id: "epic" }),
  run("logout", { name: "Logout", parent_run_id: "epic", status: "failed", effective_repo: API }),
  run("review", { name: "Review", parent_run_id: "login", status: "completed" }),
  run("silent", { name: "Silent", parent_run_id: "login", stalled: true }),
  run("orphan", { name: "Orphan", parent_run_id: "forgotten", status: "halted" }),
  run("solo", { name: "Solo", status: "completed" }),
];

it("nests a Run under its parent, tells what is below it, and folds at the chevron, the counts or the arrows", async () => {
  await open({ runs: FAMILY, elements: { "child-pills": true, parent: true } });
  expect([rows(), header()]).toEqual([
    [
      "[<chevron-down> Collapse child runs] <loader-circle: Running> Epic <loader-circle: 1 running child run>1 <circle-x: 1 failed child run>1 <circle-arrow-right: 1 stale child run>1 <circle-check: 1 finished child run>1 | ship 10m",
      "· [<chevron-down> Collapse child runs] <loader-circle: Running> Login <circle-arrow-right: 1 stale child run>1 <circle-check: 1 finished child run>1 | ship 10m",
      "· · <circle-check: Completed> Review | ship 5m",
      "· · <hourglass: Stalled> Silent | ship 10m",
      "· <circle-x: Failed> Logout | ship 5m",
      "<circle-stop: Halted> Orphan | ship 5m",
      "<circle-check: Completed> Solo | ship 5m",
    ],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-down-up> Collapse all child runs] [<plus> New run]",
  ]);
  expect(FAMILY.map(({ run_id }) => [run_id, row(run_id).getAttribute("aria-level"), row(run_id).getAttribute("aria-expanded"), row(run_id).style.getPropertyValue("--depth")].join(" "))).toEqual([
    "epic 1 true 0",
    "login 2 true 1",
    "logout 2  1",
    "review 3  2",
    "silent 3  2",
    "orphan 1  0",
    "solo 1  0",
  ]);
  expect(["epic", "login"].map((id) => within(row(id)).getAllByRole("button", { name: "Collapse child runs" })[0].getAttribute("aria-expanded"))).toEqual(["true", "true"]);
  expect([...row("epic").querySelectorAll(".lp-pill svg")].map((el) => el.getAttribute("stroke"))).toEqual([
    "var(--color-st-running)",
    "var(--color-st-failed)",
    "var(--color-st-skipped)",
    "var(--color-st-done)",
  ]);
  await inRow("epic", "Collapse child runs");
  expect([rows(), header(), row("epic").getAttribute("aria-expanded")]).toEqual([
    [
      "[<chevron-right> Expand child runs] <loader-circle: Running> Epic <loader-circle: 1 running child run, click to expand>1 <circle-x: 1 failed child run, click to expand>1 <circle-arrow-right: 1 stale child run, click to expand>1 <circle-check: 1 finished child run, click to expand>1 | ship 10m",
      "<circle-stop: Halted> Orphan | ship 5m",
      "<circle-check: Completed> Solo | ship 5m",
    ],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
    "false",
  ]);
  expect([...row("epic").querySelectorAll(".lp-pill")].map((el) => el.getAttribute("title"))).toEqual([
    "1 running child run, click to expand",
    "1 failed child run, click to expand",
    "1 stale child run, click to expand",
    "1 finished child run, click to expand",
  ]);
  // The counts of a folded parent unfold it; unfolded, they are part of the row.
  await inRow("epic", /expand$/);
  expect([names(), said, [...row("epic").querySelectorAll(".lp-pill")].map((el) => el.getAttribute("title"))]).toEqual([
    ["Epic", "Login", "Review", "Silent", "Logout", "Orphan", "Solo"],
    [],
    ["1 running child run", "1 failed child run", "1 stale child run", "1 finished child run"],
  ]);
  fireEvent.click(row("epic").querySelector(".lp-pills")!);
  await settled();
  expect(said).toEqual(["open epic"]);
  // The arrows, on the row that has the focus.
  act(() => row("review").focus());
  await key({ key: "ArrowLeft" });
  expect(document.activeElement === row("login")).toEqual(true);
  await key({ key: "ArrowLeft" });
  expect(names()).toEqual(["Epic", "Login", "Logout", "Orphan", "Solo"]);
  await key({ key: "ArrowLeft" });
  expect(document.activeElement === row("epic")).toEqual(true);
  await key({ key: "ArrowRight" }, row("login"));
  await key({ key: "ArrowRight" }, row("login"));
  await key({ key: "ArrowLeft" }, row("orphan"));
  expect([names(), said]).toEqual([["Epic", "Login", "Review", "Silent", "Logout", "Orphan", "Solo"], ["open epic"]]);
});

it("folds and unfolds every parent at once, opening as this browser prefers", async () => {
  await open({ runs: FAMILY });
  await press("Collapse all child runs");
  expect([names(), header()]).toEqual([
    ["Epic", "Orphan", "Solo"],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
  ]);
  await press("Expand all child runs");
  await inRow("login", "Collapse child runs");
  expect([names(), header()]).toEqual([
    ["Epic", "Login", "Logout", "Orphan", "Solo"],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
  ]);
  await press("Expand all child runs");
  expect([names(), header()]).toEqual([
    ["Epic", "Login", "Review", "Silent", "Logout", "Orphan", "Solo"],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-down-up> Collapse all child runs] [<plus> New run]",
  ]);
  localStorage.setItem("pdo.ui.childRunsExpanded", "false");
  await open({ runs: FAMILY });
  expect([names(), header()]).toEqual([
    ["Epic", "Orphan", "Solo"],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-up-down> Expand all child runs] [<plus> New run]",
  ]);
  await inRow("epic", "Expand child runs");
  expect([names(), localStorage.getItem("pdo.ui.childRunsExpanded")]).toEqual([["Epic", "Login", "Logout", "Orphan", "Solo"], "false"]);
  localStorage.setItem("pdo.ui.childRunsExpanded", "{");
  await open({ runs: FAMILY });
  expect(names()).toEqual(["Epic", "Login", "Review", "Silent", "Logout", "Orphan", "Solo"]);
  await open({ runs: [run("solo")] });
  expect(header()).toEqual("[<search> Search runs] [<funnel> Filter] [<plus> New run]");
});

it("loses no Run to parents that turn in a circle", async () => {
  await open({ runs: [run("a", { parent_run_id: "b" }), run("b", { parent_run_id: "a" }), run("self", { parent_run_id: "self" }), run("solo")] });
  expect(rows()).toEqual([
    "<loader-circle: Running> self | ship 10m",
    "<loader-circle: Running> solo | ship 10m",
    "[<chevron-down> Collapse child runs] <loader-circle: Running> a | ship 10m",
    "· <loader-circle: Running> b | ship 10m",
  ]);
});

it("shows a Run chosen elsewhere: its parents unfold, its row comes in sight, once", async () => {
  localStorage.setItem("pdo.ui.childRunsExpanded", "false");
  await open({ runs: FAMILY });
  await choose("review");
  expect([rows(), scrolled]).toEqual([
    [
      "[<chevron-down> Collapse child runs] <loader-circle: Running> Epic | ship 10m",
      "· [<chevron-down> Collapse child runs] <loader-circle: Running> Login | ship 10m",
      "· · > <circle-check: Completed> Review | ship 5m",
      "· · <hourglass: Stalled> Silent | ship 10m",
      "· <circle-x: Failed> Logout | ship 5m",
      "<circle-stop: Halted> Orphan | ship 5m",
      "<circle-check: Completed> Solo | ship 5m",
    ],
    ["review"],
  ]);
  await inRow("epic", "Collapse child runs");
  await event("node_started", "review");
  expect([names(), scrolled]).toEqual([["Epic", "Orphan", "Solo"], ["review"]]);
  await choose(null);
  await choose("solo");
  await choose("review");
  expect([names(), scrolled]).toEqual([["Epic", "Login", "Review", "Silent", "Logout", "Orphan", "Solo"], ["review", "solo", "review"]]);
});

it("groups the Runs by Projet, a child with its parent, else by repository told apart from one another", async () => {
  const PROJECTS = [{ id: "P1", name: "Shop", members: [SHOP, API] }, { id: "P2", name: "Mobile", members: [SHOP] }];
  await open({ runs: FAMILY });
  expect(rows().length).toEqual(7);
  await open({
    runs: [
      ...FAMILY,
      run("alone", { effective_repo: "/home/me/blog" }),
      run("other", { effective_repo: "/home/you/blog" }),
      run("mobile", { project_id: "P2" }),
      run("web", { project_id: "P1", effective_repo: API }),
      run("web2", { project_id: "P1" }),
      run("was", { project_id: "P3" }),
      run("hidden", { project_id: "P4" }),
    ],
    projects: PROJECTS, deleted: [{ id: "P3", name: "Kiosk" }],
  });
  expect(rows()).toEqual([
    "<chevron-down> Kiosk (deleted) 1",
    "<loader-circle: Running> was | ship 10m",
    "<chevron-down> Mobile 1",
    "<loader-circle: Running> mobile | ship 10m",
    "<chevron-down> Shop 2",
    "<loader-circle: Running> web | ship 10m",
    "<loader-circle: Running> web2 | ship 10m",
    "<chevron-down> me/blog 1",
    "<loader-circle: Running> alone | ship 10m",
    "<chevron-down> shop 8",
    "[<chevron-down> Collapse child runs] <loader-circle: Running> Epic | ship 10m",
    "· [<chevron-down> Collapse child runs] <loader-circle: Running> Login | ship 10m",
    "· · <circle-check: Completed> Review | ship 5m",
    "· · <hourglass: Stalled> Silent | ship 10m",
    "· <circle-x: Failed> Logout | ship 5m",
    "<circle-stop: Halted> Orphan | ship 5m",
    "<circle-check: Completed> Solo | ship 5m",
    "<loader-circle: Running> hidden | ship 10m",
    "<chevron-down> you/blog 1",
    "<loader-circle: Running> other | ship 10m",
  ]);
  expect([...document.querySelectorAll(".lp-group")].map((el) => [el.getAttribute("aria-label"), el.getAttribute("title"), el.querySelector("[data-testid=run-group-pencil]")?.getAttribute("aria-label") ?? "no pencil"].join(" / "))).toEqual([
    "Collapse Kiosk (deleted) / /home/me/shop / no pencil",
    "Collapse Mobile / /home/me/shop / Edit project",
    "Collapse Shop / /home/me/api, /home/me/shop / Edit project",
    "Collapse me/blog / /home/me/blog / Name project",
    "Collapse shop / /home/me/shop / Name project",
    "Collapse you/blog / /home/you/blog / Name project",
  ]);
  for (const pencil of screen.getAllByTestId("run-group-pencil").slice(0, 3)) fireEvent.click(pencil);
  expect(said).toEqual([
    "settings {\"projectId\":\"P2\"}",
    "settings {\"projectId\":\"P1\"}",
    "settings {\"draft\":{\"name\":\"me/blog\",\"members\":[\"/home/me/blog\"]}}",
  ]);
  // A single Projet is still named.
  await open({ runs: [run("mobile", { project_id: "P2" })], projects: PROJECTS });
  expect(rows()).toEqual(["<chevron-down> Mobile 1", "<loader-circle: Running> mobile | ship 10m"]);
});

it("folds a group, which keeps its count and says who waits for you, on this browser and in its other tabs", async () => {
  const runs = [run("ask", { status: "awaiting_user" }), run("ask2", { status: "awaiting_user", parent_run_id: "ask" }), run("api", { effective_repo: API }), run("api2", { effective_repo: API })];
  await open({ runs });
  await press("Collapse shop");
  expect([rows(), await hint(screen.getByLabelText("2 awaiting you"))]).toEqual([
    ["<chevron-down> api 2", "<loader-circle: Running> api | ship 10m", "<loader-circle: Running> api2 | ship 10m", "<chevron-right> shop 2"],
    ["2 awaiting you"],
  ]);
  await key({ key: "Enter" }, screen.getByRole("button", { name: "Collapse api" }));
  expect([rows(), JSON.parse(localStorage.getItem("pdo.ui.collapsedRunGroups")!)]).toEqual([
    ["<chevron-right> api 2", "<chevron-right> shop 2"],
    ["/home/me/shop", "/home/me/api"],
  ]);
  await key({ key: " " }, screen.getByRole("button", { name: "Expand api" }));
  await key({ key: "x" }, screen.getByRole("button", { name: "Collapse api" }));
  expect(rows()).toEqual([
    "<chevron-down> api 2",
    "<loader-circle: Running> api | ship 10m",
    "<loader-circle: Running> api2 | ship 10m",
    "<chevron-right> shop 2",
  ]);
  await open({ runs });
  expect(rows()).toEqual([
    "<chevron-down> api 2",
    "<loader-circle: Running> api | ship 10m",
    "<loader-circle: Running> api2 | ship 10m",
    "<chevron-right> shop 2",
  ]);
  // Another tab folded the other group meanwhile.
  localStorage.setItem("pdo.ui.collapsedRunGroups", JSON.stringify([API, 3]));
  await press("Expand shop");
  expect([rows(), JSON.parse(localStorage.getItem("pdo.ui.collapsedRunGroups")!)]).toEqual([
    [
      "<chevron-right> api 2",
      "<chevron-down> shop 2",
      "[<chevron-down> Collapse child runs] <circle-question-mark: Awaiting you> ask | ship 10m",
      "· <circle-question-mark: Awaiting you> ask2 | ship 10m",
    ],
    ["/home/me/api"],
  ]);
  // A Run chosen elsewhere unfolds its group, which folds again as you like.
  await open({ runs });
  await choose("api2");
  expect([rows(), scrolled]).toEqual([
    [
      "<chevron-down> api 2",
      "<loader-circle: Running> api | ship 10m",
      "> <loader-circle: Running> api2 | ship 10m",
      "<chevron-down> shop 2",
      "[<chevron-down> Collapse child runs] <circle-question-mark: Awaiting you> ask | ship 10m",
      "· <circle-question-mark: Awaiting you> ask2 | ship 10m",
    ],
    ["api2"],
  ]);
  await press("Collapse api");
  await event("node_started", "api2");
  expect(rows()).toEqual([
    "<chevron-right> api 2",
    "<chevron-down> shop 2",
    "[<chevron-down> Collapse child runs] <circle-question-mark: Awaiting you> ask | ship 10m",
    "· <circle-question-mark: Awaiting you> ask2 | ship 10m",
  ]);
  // Its own group alone, when others are folded.
  await press("Collapse shop");
  await choose("ask2");
  expect(rows()).toEqual([
    "<chevron-right> api 2",
    "<chevron-down> shop 2",
    "[<chevron-down> Collapse child runs] <circle-question-mark: Awaiting you> ask | ship 10m",
    "· > <circle-question-mark: Awaiting you> ask2 | ship 10m",
  ]);
  localStorage.setItem("pdo.ui.collapsedRunGroups", "[");
  await open({ runs });
  expect(rows().length).toEqual(6);
  // Those at work are not among those who wait.
  localStorage.clear();
  await open({ runs: [run("ask", { status: "awaiting_user" }), run("busy"), run("api", { effective_repo: API })] });
  await press("Collapse shop");
  expect([rows().at(-1), screen.getByTestId("run-group-awaiting").getAttribute("aria-label")]).toEqual(["<chevron-right> shop 2", "1 awaiting you"]);
});

it("keeps the archived Runs apart: their number, then their tree at its opening", async () => {
  await open({
    runs: [run("live", { effective_repo: API }), archived("epic", { name: "Epic", archived_from: "failed" }), archived("login", { parent_run_id: "epic" }), archived("late", { parent_run_id: "live" }), archived("old", { archived_from: undefined })],
    elements: { parent: true, "child-pills": true },
  });
  const pages = () => list.asked(/archived=only/).map((line) => line.replace("GET /runs?archived=only&", ""));
  expect([rows(), pages()]).toEqual([
    ["<loader-circle: Running> live | ship 10m", "<chevron-right> Archived 4"],
    ["offset=0&limit=0", "offset=0&limit=0"],
  ]);
  await press("Expand Archived");
  expect([rows(), pages().slice(2), row("epic").getAttribute("aria-label")]).toEqual([
    [
      "<loader-circle: Running> live | ship 10m",
      "<chevron-down> Archived 4",
      "[<chevron-down> Collapse child runs] <circle-x: Failed> Epic <circle-check: 1 finished child run>1 | ship 2m",
      "· <circle-check: Completed> login | ship 2m",
      "<circle-check: Completed> late | ship <corner-left-up> live 2m",
      "<archive: Archived> old | ship 2m",
    ],
    ["offset=0&limit=50"],
    "Epic, Failed, archived",
  ]);
  await inRow("late", "Go to parent run live");
  expect([said, rows()[0]]).toEqual([["open live"], "> <loader-circle: Running> live | ship 10m"]);
  // From the keyboard too: Enter or the space bar on the link opens the parent, not the row it is in; any other key is the page's.
  const link = within(row("late")).getByRole("button", { name: "Go to parent run live" });
  for (const pressed of ["Enter", " ", "a"]) {
    await choose(null);
    said.length = 0;
    link.focus();
    const left = await key({ key: pressed }, link);
    await settled();
    expect([pressed, left, said]).toEqual([pressed, pressed === "a", pressed === "a" ? [] : ["open live"]]);
  }
  await choose(null);
  await inRow("epic", "Collapse child runs");
  expect(names()).toEqual(["live", "Epic", "late", "old"]);
  await press("Expand all child runs");
  expect([names(), header()]).toEqual([
    ["live", "Epic", "login", "late", "old"],
    "[<search> Search runs] [<funnel> Filter] [<chevrons-down-up> Collapse all child runs] [<plus> New run]",
  ]);
  await inRow("epic", "Collapse child runs");
  await press("Collapse Archived");
  expect([rows(), pages().slice(3)]).toEqual([["<loader-circle: Running> live | ship 10m", "<chevron-right> Archived 4"], ["offset=0&limit=0"]]);
  // One more is archived: the section reads again, and the page knows it at once.
  list.change("live", { status: "archived", archived_from: "running" }, "run_archived");
  await refreshed();
  expect(rows()).toEqual(["<chevron-right> Archived 5"]);
});

it("loads the archived Runs fifty at a time, as the reader comes to the bottom, or at once when they fold into little", async () => {
  drawScroller(".lp-scroll", "[data-run-row]");
  const many = Array.from({ length: 120 }, (_, i) => archived(`old${i}`));
  await open({ runs: [run("live"), ...many] });
  const pages = () => list.asked(/archived=only/).map((line) => line.replace(/.*offset/, "offset"));
  const pane = document.querySelector(".lp-scroll")!;
  const scroll = async (top: number) => {
    act(() => void (pane.scrollTop = top));
    fireEvent.scroll(pane);
    await settled();
  };
  await press("Expand Archived");
  expect([names().length, rows().at(-1), pages().slice(2)]).toEqual([51, "50 of 120 · scroll for more", ["offset=0&limit=50"]]);
  await scroll(4000);
  expect(names().length).toEqual(51);
  const page = later(undefined);
  list.on("GET /runs", async ({ query }: { query: Record<string, string> }) => {
    await page.answer();
    const { offset, limit } = query;
    return new Response(JSON.stringify(many.slice(+offset, +offset + +limit)), { headers: { "X-Total-Count": "120" } });
  });
  await scroll(4700);
  await scroll(4720);
  expect([names().length, rows().at(-1), pages().slice(3)]).toEqual([51, "<loader-circle>Loading archived runs…", ["offset=50&limit=50"]]);
  page.release();
  await settled();
  expect([names().length, names().at(-1), rows().at(-1)]).toEqual([101, "old99", "100 of 120 · scroll for more"]);
  await scroll(9800);
  expect([names().length, rows().at(-1), pages().slice(4)]).toEqual([121, "<circle-check: Completed> old119 | ship 2m", ["offset=100&limit=50"]]);
  // Read again after an archival, the list keeps its length.
  await event("run_archived", "old3");
  expect([names().length, pages().slice(5)]).toEqual([120, ["GET /runs?archived=only&limit=0", "offset=0&limit=120"]]);

  // Another question starts over, from the first page.
  await press("Search runs");
  await type(screen.getByTestId("run-search-input"), "old11");
  await settle(400);
  expect([rows().at(-1), pages().slice(7)]).toEqual(["50 of 120 · scroll for more", ["offset=0&limit=50"]]);
  expect(list.asked(/archived=only/).at(-1)).toContain("q=old11");

  localStorage.setItem("pdo.ui.childRunsExpanded", "false");
  await open({ runs: [archived("epic"), ...many.slice(0, 59).map((r) => ({ ...r, parent_run_id: "epic" }))] });
  await press("Expand Archived");
  expect([rows(), pages().slice(2)]).toEqual([
    ["<chevron-down> Archived 60", "[<chevron-right> Expand child runs] <circle-check: Completed> epic | ship 2m"],
    ["GET /runs?archived=only&limit=0", "offset=0&limit=0", "offset=0&limit=50", "offset=50&limit=50"],
  ]);
  // A list that is not on screen has no height: it asks for no more.
  vi.restoreAllMocks();
  await open({ runs: many });
  await press("Expand Archived");
  expect(names().length).toBe(50);
});

it("says that the archived Runs load, or could not be, and tries again at the next change", async () => {
  await open({ runs: [archived("old")] });
  const slow = later(undefined);
  const daemon = list.state.runs;
  const answer = () => new Response(JSON.stringify(daemon), { headers: { "X-Total-Count": "1" } });
  list.on("GET /runs", async () => (await slow.answer(), answer()));
  await press("Expand Archived");
  expect(rows()).toEqual(["<chevron-down> Archived 1", "<loader-circle>Loading archived runs…"]);
  slow.release();
  await settled();
  expect(rows()).toEqual(["<chevron-down> Archived 1", "<circle-check: Completed> old | ship 2m"]);
  list.on("GET /runs", new Status(500));
  await event("run_archived", "old");
  expect(rows()).toEqual(["<chevron-down> Archived 1", "<circle-check: Completed> old | ship 2m", "Archived runs could not be loaded"]);
  list.on("GET /runs", answer);
  await event("run_archived", "old");
  expect(rows()).toEqual(["<chevron-down> Archived 1", "<circle-check: Completed> old | ship 2m"]);
});

it("leaves the children of an archived parent among the live Runs, each with a way to it", async () => {
  const family = [archived("epic", { name: "Epic" }), run("login", { parent_run_id: "epic", effective_repo: API }), run("review", { parent_run_id: "login", status: "completed" }), run("logout", { parent_run_id: "epic" })];
  await open({ runs: family, elements: { parent: true } });
  expect([rows(), row("login").querySelector(".lp-parent")!.getAttribute("title")]).toEqual([
    [
      "<chevron-down> api 2",
      "[<chevron-down> Collapse child runs] <loader-circle: Running> login | ship <corner-left-up> Epic 10m",
      "· <circle-check: Completed> review | ship 5m",
      "<chevron-down> shop 1",
      "<loader-circle: Running> logout | ship <corner-left-up> Epic 10m",
      "<chevron-right> Archived 1",
    ],
    "Child of “Epic” (archived) — click to select it",
  ]);
  expect(within(row("login")).getByRole("button", { name: "Go to parent run Epic" })).toHaveAttribute("tabindex", "0");
  await inRow("login", "Go to parent run Epic");
  expect([said, rows(), scrolled]).toEqual([
    ["open epic"],
    [
      "<chevron-down> api 2",
      "[<chevron-down> Collapse child runs] <loader-circle: Running> login | ship <corner-left-up> Epic 10m",
      "· <circle-check: Completed> review | ship 5m",
      "<chevron-down> shop 1",
      "<loader-circle: Running> logout | ship <corner-left-up> Epic 10m",
      "<chevron-down> Archived 1",
      "> <circle-check: Completed> Epic | ship 2m",
    ],
    ["epic"],
  ]);
  // The section folds again though the Run open is in it.
  await press("Collapse Archived");
  expect(rows()).toEqual([
    "<chevron-down> api 2",
    "[<chevron-down> Collapse child runs] <loader-circle: Running> login | ship <corner-left-up> Epic 10m",
    "· <circle-check: Completed> review | ship 5m",
    "<chevron-down> shop 1",
    "<loader-circle: Running> logout | ship <corner-left-up> Epic 10m",
    "<chevron-right> Archived 1",
  ]);
  await choose(null);
  await key({ key: "Enter" }, within(row("logout")).getByRole("button", { name: /^Go to parent/ }));
  await settled();
  expect([said, names()]).toEqual([["open epic", "open epic"], ["login", "review", "logout", "Epic"]]);
  await choose(null);
  await press("Collapse Archived");
  await key({ key: " " }, within(row("logout")).getByRole("button", { name: /^Go to parent/ }));
  await key({ key: "x" }, within(row("logout")).getByRole("button", { name: /^Go to parent/ }));
  await settled();
  expect([said, names()]).toEqual([["open epic", "open epic", "open epic"], ["login", "review", "logout", "Epic"]]);
  // It is there at once, before the Run itself is read; and again when the panel comes back.
  await choose(null);
  await press("Collapse Archived");
  const slow = later(archived("epic"));
  list.on("GET /runs/*", slow.answer);
  await inRow("logout", "Go to parent run Epic");
  expect(names()).toEqual(["login", "review", "logout", "Epic"]);
  slow.release();
  await settled();
  await press("Collapse Archived");
  await press("Left panel");
  await press("Left panel");
  expect(names()).toEqual(["login", "review", "logout", "Epic"]);
});

it("opens the section on an archived Run of the address, and on the Run open once it is archived", async () => {
  await open({ runs: [run("live"), archived("old")], open: "old" });
  expect(rows()).toEqual(["<loader-circle: Running> live | ship 10m", "<chevron-down> Archived 1", "> <circle-check: Completed> old | ship 2m"]);
  await open({ runs: [run("live"), run("shown"), archived("old")], open: "shown" });
  expect(rows()).toEqual(["<loader-circle: Running> live | ship 10m", "> <loader-circle: Running> shown | ship 10m", "<chevron-right> Archived 1"]);
  list.change("shown", archived("shown", { started_at: null }), "run_archived");
  await refreshed();
  expect(rows()).toEqual([
    "<loader-circle: Running> live | ship 10m",
    "<chevron-down> Archived 2",
    "> <circle-check: Completed> shown | ship 2m",
    "<circle-check: Completed> old | ship 2m",
  ]);
});

it("counts the archives left incomplete on the header of the section, folded or not", async () => {
  const left = { cause: "a file is locked", left_on_disk: ["/runs/old"], bytes_left: 2_400_000, at: at("09:00") };
  await open({ runs: [archived("a", { archive_incomplete: left }), archived("b", { archive_incomplete: { ...left, bytes_left: undefined } }), archived("c")] });
  expect([rows(), await hint(screen.getByTestId("run-archived-incomplete"))]).toEqual([
    ["<chevron-right> Archived <triangle-alert>2 3"],
    ["2 archive incomplete: disk not reclaimed"],
  ]);
  await press("Expand Archived");
  expect([rows(), row("a").querySelector(".lp-incomplete-line")!.getAttribute("title"), await hint(row("a").querySelector(".lp-incomplete-mark")!), { ...row("a").dataset }, { ...row("c").dataset }]).toEqual([
    [
      "<chevron-down> Archived <triangle-alert>2 3",
      "<circle-check: Completed> a <triangle-alert> | Archive incomplete · 2.3 MB left on disk 2m",
      "<circle-check: Completed> b <triangle-alert> | Archive incomplete · folders left on disk 2m",
      "<circle-check: Completed> c | ship 2m",
    ],
    "a file is locked",
    ["a file is locked"],
    { runRow: "a", lines: "2", depth: "0", archived: "true", incomplete: "true" },
    { runRow: "c", lines: "2", depth: "0", archived: "true" },
  ]);
  expect(within(row("a")).getByLabelText("Archive incomplete")).toBe(row("a").querySelector(".lp-incomplete-mark"));
  // A narrow list cuts the words, never the size.
  expect([...row("a").querySelector(".lp-incomplete-line")!.children].map((el) => `${el.className}: ${el.textContent}`)).toEqual([
    "lp-incomplete-label: Archive incomplete · ",
    "lp-incomplete-left: 2.3 MB left on disk",
  ]);
});

it("selects a group, a range or everything in sight, and says how many from the other tabs", async () => {
  await open({ runs: [...FAMILY, run("api", { effective_repo: API }), archived("old")] });
  expect(part("bulk-action-bar")).toEqual(["(no bulk-action-bar)"]);
  await inRow("epic", "Collapse child runs");
  await check("epic");
  await check("solo", { shiftKey: true });
  expect([rows(), part("bulk-count"), row("epic").querySelector("[role=checkbox]")!.getAttribute("aria-label")]).toEqual([
    [
      "<chevron-down> api 1",
      "<loader-circle: Running> api | ship 10m",
      "<chevron-down> shop 7",
      "* [<chevron-right> Expand child runs] <loader-circle: Running> <check> Epic | ship 10m",
      "* <circle-stop: Halted> <check> Orphan | ship 5m",
      "* <circle-check: Completed> <check> Solo | ship 5m",
      "<chevron-right> Archived 1",
    ],
    ["3 selected <loader-circle>1"],
    "Deselect Epic",
  ]);
  expect(row("api").querySelector("[role=checkbox]")!.getAttribute("aria-label")).toBe("Select api");
  await check("orphan");
  await check("api", { shiftKey: true });
  expect([rows(), part("bulk-count")]).toEqual([
    [
      "<chevron-down> api 1",
      "* <loader-circle: Running> <check> api | ship 10m",
      "<chevron-down> shop 7",
      "* [<chevron-right> Expand child runs] <loader-circle: Running> <check> Epic | ship 10m",
      "* <circle-stop: Halted> <check> Orphan | ship 5m",
      "* <circle-check: Completed> <check> Solo | ship 5m",
      "<chevron-right> Archived 1",
    ],
    ["4 selected <loader-circle>2"],
  ]);
  await press("Clear selection");
  await check("solo", { shiftKey: true });
  await key({ key: " " }, within(row("epic")).getByRole("checkbox"));
  await key({ key: "x" }, within(row("orphan")).getByRole("checkbox"));
  expect([rows(), said]).toEqual([
    [
      "<chevron-down> api 1",
      "<loader-circle: Running> api | ship 10m",
      "<chevron-down> shop 7",
      "* [<chevron-right> Expand child runs] <loader-circle: Running> <check> Epic | ship 10m",
      "<circle-stop: Halted> Orphan | ship 5m",
      "* <circle-check: Completed> <check> Solo | ship 5m",
      "<chevron-right> Archived 1",
    ],
    [],
  ]);
  const all = (label: string) => screen.getByRole("checkbox", { name: `Select all in ${label}` });
  fireEvent.click(all("shop"));
  await settled();
  expect([rows(), all("shop").getAttribute("aria-checked"), all("api").getAttribute("aria-checked")]).toEqual([
    [
      "<chevron-down> api 1",
      "<loader-circle: Running> api | ship 10m",
      "<chevron-down> shop 7",
      "* [<chevron-right> Expand child runs] <loader-circle: Running> <check> Epic | ship 10m",
      "* <circle-stop: Halted> <check> Orphan | ship 5m",
      "* <circle-check: Completed> <check> Solo | ship 5m",
      "<chevron-right> Archived 1",
    ],
    "true",
    "false",
  ]);
  await key({ key: "Enter" }, all("shop"));
  await key({ key: " " }, all("api"));
  expect(rows()).toEqual([
    "<chevron-down> api 1",
    "* <loader-circle: Running> <check> api | ship 10m",
    "<chevron-down> shop 7",
    "[<chevron-right> Expand child runs] <loader-circle: Running> Epic | ship 10m",
    "<circle-stop: Halted> Orphan | ship 5m",
    "<circle-check: Completed> Solo | ship 5m",
    "<chevron-right> Archived 1",
  ]);
  await press("Expand Archived");
  fireEvent.click(all("Archived"));
  await settled();
  expect([rows(), all("Archived").getAttribute("aria-checked")]).toEqual([
    [
      "<chevron-down> api 1",
      "* <loader-circle: Running> <check> api | ship 10m",
      "<chevron-down> shop 7",
      "[<chevron-right> Expand child runs] <loader-circle: Running> Epic | ship 10m",
      "<circle-stop: Halted> Orphan | ship 5m",
      "<circle-check: Completed> Solo | ship 5m",
      "<chevron-down> Archived 1",
      "* <circle-check: Completed> <check> old | ship 2m",
    ],
    "true",
  ]);
  // The keys of the list.
  await key({ key: "Escape" }, row("solo"));
  expect(part("bulk-count")).toEqual(["(no bulk-count)"]);
  await key({ key: "a", ctrlKey: true }, row("solo"));
  expect(part("bulk-count")).toEqual(["5 selected <loader-circle>2"]);
  // Folded, the archives are not taken with the rest.
  await key({ key: "Escape" }, row("solo"));
  await press("Collapse Archived");
  await key({ key: "a", ctrlKey: true }, row("solo"));
  expect(part("bulk-count")).toEqual(["4 selected <loader-circle>2"]);
  expect(screen.queryByTestId("tab-badge-runs")).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: "Triggers" }));
  await settled();
  expect(screen.getByTestId("tab-badge-runs").getAttribute("aria-label")).toEqual("4 selected");
});
