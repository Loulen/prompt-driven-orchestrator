import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { drawing, layChartsOut, leave, over, paint } from "../test/charts";
import { aroundEachChat, block, click, hint, live, look, openChat, press, says, sent, settled, terms, thread, write, zone } from "../test/chatPage";

/** The components an agent writes in the thread: the closed catalogue PDO draws, and what stays text. */
aroundEachChat();
afterEach(() => document.documentElement.removeAttribute("style"));

const ME = "reviewer/2";
/** One message of the agent, its text and its blocks. */
const say = (...parts: string[]) => openChat(undefined, { transcripts: { [ME]: thread(says(parts.join("\n\n"))) } });
/** The same parts in a live artifact, where a component keeps its own caption and its own bar. */
const inFile = (...parts: string[]) =>
  openChat(undefined, { transcripts: { [ME]: thread(says("Here.")) }, io: { [ME]: { live: [live(ME, "mixed")] } }, files: { "reviewer/iter-2/live/mixed.md": ["Some context.", ...parts].join("\n\n") } });
const frames = () => screen.getAllByTestId("chat-component");

it("a table sorts by a click on a header: up, down, then the agent's own order; what is empty stays last", async () => {
  await say(block('Table(["Step", "Cost", "Note"], [["Cart 10", 10, "b"], ["api", 9, ""], ["cart 9", 100], ["Édit", "20", "A", "one too many"]], "Checkout steps")'));
  const table = screen.getByTestId("injected-table");
  const rows = () => [...table.querySelectorAll("tr")].map((row) => [...row.children].map((c) => `${c.textContent}${c.hasAttribute("data-num") ? "#" : ""}${{ ascending: " up", descending: " down" }[c.getAttribute("aria-sort") ?? ""] ?? ""}`).join(" | "));
  const seen: unknown[] = [rows()];
  const sort = async (...names: string[]) => {
    for (const name of names) {
      fireEvent.click(within(table).getByRole("button", { name }));
      await settled();
      seen.push(rows());
    }
  };
  await sort("Step", "Step", "Step", "Cost", "Cost", "Note", "Note", "Step");
  expect(seen).toEqual([
    ["Step | Cost | Note", "Cart 10 | 10# | b", "api | 9# | ", "cart 9 | 100# | ", "Édit | 20 | A"],
    ["Step up | Cost | Note", "api | 9# | ", "cart 9 | 100# | ", "Cart 10 | 10# | b", "Édit | 20 | A"],
    ["Step down | Cost | Note", "Édit | 20 | A", "Cart 10 | 10# | b", "cart 9 | 100# | ", "api | 9# | "],
    ["Step | Cost | Note", "Cart 10 | 10# | b", "api | 9# | ", "cart 9 | 100# | ", "Édit | 20 | A"],
    ["Step | Cost up | Note", "api | 9# | ", "Cart 10 | 10# | b", "Édit | 20 | A", "cart 9 | 100# | "],
    ["Step | Cost down | Note", "cart 9 | 100# | ", "Édit | 20 | A", "Cart 10 | 10# | b", "api | 9# | "],
    ["Step | Cost | Note up", "Édit | 20 | A", "Cart 10 | 10# | b", "api | 9# | ", "cart 9 | 100# | "],
    ["Step | Cost | Note down", "Cart 10 | 10# | b", "Édit | 20 | A", "api | 9# | ", "cart 9 | 100# | "],
    ["Step up | Cost | Note", "api | 9# | ", "cart 9 | 100# | ", "Cart 10 | 10# | b", "Édit | 20 | A"],
  ]);
  expect(look(frames()[0], true)).toEqual([
    "<table2> Checkout steps [<maximize2>Expand]",
    "[Step<arrow-up>] [Cost] [Note]",
    "api 9",
    "cart 9 100",
    "Cart 10 10 b",
    "Édit 20 A",
  ]);
  expect(look(within(table).getByRole("columnheader", { name: "Step" }))).toEqual(["[Step<arrow-up>]"]);
});

const TOKENS = ["--color-accent", "--color-st-done", "--color-st-await", "--color-st-failed", "--color-st-blocked", "--color-st-skipped", "--color-st-running", "--color-ink-2"];
it("a chart draws bars, lines, slices or points; the hover reads a value, « Show the values » lays them all out (CORE-470, CORE-482)", async () => {
  layChartsOut();
  paint(TOKENS);
  await say(
    block('Chart("bar", ["Mon", "Tue"], [{name: "Runs", values: [3, 5]}, {name: "Failed", values: [1.239, 2]}], "Runs per day")'),
    block('Chart("line", ["Mon", "Tue"], [{name: "Done", values: [3, 5]}, {name: "Failed", values: [1, 2]}])'),
    block('Chart("pie", ["Done", "Failed"], [{name: "Share", values: [6000, 2000]}, {name: "Not read", values: [1, 1]}])'),
    block('Chart("scatter", ["1", "2.5"], [{name: "Cost", values: [4, 6]}, {name: "Time", values: [2, 8]}])'),
  );
  expect(screen.getAllByTestId("injected-chart").every((el) => el.hasAttribute("data-framed"))).toBe(true);
  await settled();
  const [bar, line, pie, scatter] = frames();
  expect([bar, line, pie, scatter].map((c) => look(c, true))).toEqual([
    ["<chart-line> Runs per day [<table2> Show the values] [<maximize2>Expand]", "<icon>", "Runs", "Failed"],
    ["<chart-line> Chart [<table2> Show the values] [<maximize2>Expand]", "<icon>", "Done", "Failed"],
    ["<chart-line> Chart [<table2> Show the values] [<maximize2>Expand]", "<icon>", "Done", "Failed"],
    ["<chart-line> Chart [<table2> Show the values] [<maximize2>Expand]", "<icon>", "Cost", "Time"],
  ]);
  expect(drawing(bar)).toEqual([
    "x: Mon Tue",
    "y: 0 2 4 6 8",
    "Runs #000001 at 65, 61 high",
    "Runs #000001 at 231, 101 high",
    "Failed #000002 at 133, 25 high",
    "Failed #000002 at 299, 41 high",
  ]);
  expect(drawing(line)).toEqual(["x: Mon Tue", "y: 0 2 4 6 8", "Done #000001 M48,109L380,69", "Failed #000002 M48,150L380,130", "4 dots"]);
  expect(drawing(pie)).toEqual([
    "x: ",
    "y: ",
    "Done #000001 M 276,100 A 76,76,0, 1,0, 200,176 L 200,143 A 43,43,0, 1,1, 243,100 Z",
    "Failed #000002 M 200,176 A 76,76,0, 0,0, 276,100 L 243,100 A 43,43,0, 0,1, 200,143 Z",
  ]);
  expect(drawing(scatter)).toEqual([
    "x: 0 0.65 1.3 1.95 2.6",
    "y: 0 2 4 6 8",
    "#000001 translate(176, 89)",
    "#000001 translate(367, 49)",
    "#000002 translate(176, 130)",
    "#000002 translate(367, 8)",
  ]);
  const legend = (chart: Element) => [...chart.querySelectorAll<HTMLElement>(".inj-chart__legend .inj-chart__swatch")].map((s) => s.style.backgroundColor);
  expect([bar, line, pie, scatter].map(legend)).toEqual([
    ["rgb(0, 0, 1)", "rgb(0, 0, 2)"],
    ["rgb(0, 0, 1)", "rgb(0, 0, 2)"],
    ["rgb(0, 0, 1)", "rgb(0, 0, 2)"],
    ["rgb(0, 0, 1)", "rgb(0, 0, 2)"],
  ]);
  // The hover: on a bar or a line, anywhere over a label; on a slice or a point, on itself.
  const tips: Record<string, unknown> = {};
  const tip = (chart: HTMLElement) => {
    const el = within(chart).queryByTestId("injected-chart-tip");
    return el && [...look(el), ...[...el.querySelectorAll<HTMLElement>(".inj-chart__swatch")].map((s) => s.style.backgroundColor)];
  };
  for (const [name, chart, on] of [["bar", bar, 100], ["line", line, 370], ["pie", pie, ".recharts-pie-sector"], ["scatter", scatter, ".recharts-scatter-symbol"]] as const) {
    await over(chart, on);
    const said = tip(chart);
    await leave(chart, on);
    tips[name] = [said, tip(chart)];
  }
  expect(tips).toEqual({
    "bar": [["Mon", "Runs 3", "Failed 1.24", "rgb(0, 0, 1)", "rgb(0, 0, 2)"], null],
    "line": [["Tue", "Done 5", "Failed 2", "rgb(0, 0, 1)", "rgb(0, 0, 2)"], null],
    "pie": [["Done 6,000", "rgb(0, 0, 1)"], null],
    "scatter": [["x 1", "y 4", "rgb(0, 0, 1)", "rgb(0, 0, 1)"], null],
  });
  // The values.
  const values = [];
  for (const chart of [bar, line, pie, scatter]) {
    fireEvent.click(within(chart).getByRole("button", { name: "Show the values" }));
    await settled();
    values.push(look(within(chart).getByTestId("injected-chart-values")));
  }
  expect(values).toEqual([
    ["Runs Failed", "Mon 3 1.24", "Tue 5 2"],
    ["Done Failed", "Mon 3 1", "Tue 5 2"],
    ["Value", "Done 6,000", "Failed 2,000"],
    ["x Cost Time", "1 4 2", "2.5 6 8"],
  ]);
  expect(look(bar)[0]).toEqual("<chart-line> Runs per day [on <table2> Hide the values] [<maximize2>Expand]");
  fireEvent.click(within(bar).getByRole("button", { name: "Hide the values" }));
  await settled();
  expect(within(bar).queryByTestId("injected-chart-values")).toEqual(null);
});

it("in a file with text around them, components keep their own caption, and their tools beside it", async () => {
  await inFile(
    block('Table(["Step"], [["Cart"]], "Checkout steps")'),
    block('Chart("line", ["Mon"], [{name: "Done", values: [3]}], "Per day")'),
    block('Form([{name: "env", label: "Environment", type: "text"}], "Deploy")'),
    block('Architecture([{id: "api", title: "Checkout API"}], [], [], "Checkout flow")'),
  );
  await settled();
  const frame = screen.getByTestId("chat-live-artifact");
  expect(look(frame, true)).toEqual([
    "<file-text> mixed live/mixed.md live 09:50 [<maximize2>Expand]",
    "Some context.",
    "Checkout steps",
    "[Step]",
    "Cart",
    "Per day [<table2> Show the values]",
    "Done",
    "Deploy",
    "Environment",
    "{Environment: ()}",
    "[<chevron-right>Comment] [off Submit]",
    "Checkout flow",
    "[<zoom-in> Zoom in] [<zoom-out> Zoom out] [off <rotate-ccw> Reset] [<maximize2> Full screen]",
    "<icon> [Checkout API] <icon>",
  ]);
  expect([...frame.querySelectorAll("figure, form")].map((c) => c.hasAttribute("data-framed"))).toEqual([false, false, false, false]);
});

it("a form asks for text, one or several choices and a yes: what is required holds it, the answer is one readable line (CORE-468)", async () => {
  const fields = [
    '{name: "ticket", label: "Ticket", type: "text", required: true}',
    '{name: "env", label: "Environment", type: "choice", options: ["staging", "prod"], required: true}',
    '{name: "size", label: "Size", type: "choice", options: ["small", "large"]}',
    '{name: "regions", label: "Regions", type: "choice", options: ["eu", "us", "ap"], multiple: true, required: true}',
    '{name: "ok", label: "Back up first", type: "check", required: true}',
    '{name: "dry", label: "Dry run", type: "check"}',
    // Neither a second field of the same name nor a choice without options is a field.
    '{name: "env", label: "Twice", type: "text"}',
    '{name: "none", label: "Nothing to choose", type: "choice", options: []}',
    '{name: "nor", label: "Nor here", type: "choice"}',
  ];
  await say(block(`Form([${fields.join(", ")}], "Deploy", "Ship it")`));
  const form = () => look(screen.getByTestId("injected-form"));
  expect(form()).toEqual([
    "Ticket *",
    "{Ticket *: ()}",
    "Environment *",
    "{Environment *: (Choose…) | staging | prod}",
    "Size",
    "{Size: (Choose…) | small | large}",
    "Regions *",
    "[eu] [us] [ap]",
    "Back up first *",
    "{} Yes (required)",
    "Dry run",
    "{} Yes",
    "[<chevron-right>Comment] [Ship it]",
  ]);
  await click("injected-form-submit");
  expect([form(), sent()]).toEqual([
    [
      "Ticket *",
      "{bad Ticket *: ()} Required",
      "Environment *",
      "{bad Environment *: (Choose…) | staging | prod} Required",
      "Size",
      "{Size: (Choose…) | small | large}",
      "Regions *",
      "[eu] [us] [ap]",
      "Required",
      "Back up first *",
      "{} Yes (required)",
      "Required",
      "Dry run",
      "{} Yes",
      "[<chevron-right>Comment] [Ship it]",
      "Fill the required fields to send.",
    ],
    [],
  ]);
  const field = (name: RegExp) => within(screen.getByTestId("injected-form")).getByLabelText(name);
  const choose = async (name: string) => (fireEvent.click(within(screen.getByTestId("injected-form")).getByRole("checkbox", { name })), settled());
  expect([...screen.getByTestId("injected-form").querySelectorAll("[aria-required]")].map((el) => el.tagName)).toEqual(["INPUT", "SELECT"]);
  expect(within(screen.getByTestId("injected-form")).getByRole("group", { name: /Regions/ }).textContent).toEqual("euusap");
  // Each one filled is no longer flagged; the line goes with the last.
  await act(async () => fireEvent.change(field(/Ticket/), { target: { value: "  T-1 \t and T-2 " } }));
  expect(form()).toEqual([
    "Ticket *",
    "{Ticket *: T-1 and T-2 }",
    "Environment *",
    "{bad Environment *: (Choose…) | staging | prod} Required",
    "Size",
    "{Size: (Choose…) | small | large}",
    "Regions *",
    "[eu] [us] [ap]",
    "Required",
    "Back up first *",
    "{} Yes (required)",
    "Required",
    "Dry run",
    "{} Yes",
    "[<chevron-right>Comment] [Ship it]",
    "Fill the required fields to send.",
  ]);
  await act(async () => fireEvent.change(field(/Environment/), { target: { value: "prod" } }));
  await choose("us");
  await choose("ap");
  await choose("eu");
  await choose("ap");
  await choose("Yes (required)");
  expect(form()).toEqual([
    "Ticket *",
    "{Ticket *: T-1 and T-2 }",
    "Environment *",
    "{Environment *: Choose… | staging | (prod)}",
    "Size",
    "{Size: (Choose…) | small | large}",
    "Regions *",
    "[on eu] [on us] [ap]",
    "Back up first *",
    "{on } Yes (required)",
    "Dry run",
    "{} Yes",
    "[<chevron-right>Comment] [Ship it]",
  ]);
  await click("injected-form-comment-toggle");
  await act(async () => fireEvent.change(screen.getByTestId("injected-form-comment"), { target: { value: "after 18:00,\nplease" } }));
  expect(form()).toEqual([
    "Ticket *",
    "{Ticket *: T-1 and T-2 }",
    "Environment *",
    "{Environment *: Choose… | staging | (prod)}",
    "Size",
    "{Size: (Choose…) | small | large}",
    "Regions *",
    "[on eu] [on us] [ap]",
    "Back up first *",
    "{on } Yes (required)",
    "Dry run",
    "{} Yes",
    "Comment",
    "{Comment: after 18:00,⏎please}",
    "[Ship it]",
  ]);
  await click("injected-form-submit");
  expect([form(), sent()]).toEqual([
    [
      "Ticket *",
      "{Ticket *: T-1 and T-2 }",
      "Environment *",
      "{Environment *: Choose… | staging | (prod)}",
      "Size",
      "{Size: (Choose…) | small | large}",
      "Regions *",
      "[on eu] [on us] [ap]",
      "Back up first *",
      "{on } Yes (required)",
      "Dry run",
      "{} Yes",
      "Comment",
      "{Comment: after 18:00,⏎please}",
      "<check> Sent as your reply",
    ],
    [
      "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Form reply: ticket: T-1 and T-2 · env: prod · regions: eu, us · ok: yes · dry: no · comment: after 18:00, please\",\"poste\":\"poste-A\"}",
    ],
  ]);
  expect(screen.getByTestId("injected-form").querySelector("fieldset")!.disabled).toEqual(true);
  fireEvent.submit(screen.getByTestId("injected-form"));
  await settled();
  expect(sent().length).toEqual(1);
});

it("one required field left blank is enough to hold a form; one line is enough for the detail of a part", async () => {
  await say(block('Form([{name: "why", label: "Why", type: "text", required: true}])'), block('Architecture([{id: "a", title: "A", bullets: ["alone"]}])'));
  await click("injected-form-submit");
  expect([sent(), screen.getByTestId("injected-form-invalid").textContent]).toEqual([[], "Fill the required fields to send."]);
  await click("arch-node-a");
  expect(look(screen.getByTestId("arch-detail"))).toEqual(["A", "alone", "[<message-square-quote>Ask about « A »]"]);
});

it("a form whose answer is in the thread shows what was sent, locked; the answer of another form locks it blank, any other message leaves it open", async () => {
  const form = block('Form([{name: "env", label: "Environment", type: "choice", options: ["staging", "prod"]}, {name: "ok", label: "Back up", type: "check"}], "Deploy")');
  const answered = [];
  for (const reply of ["Form reply: env: prod · ok: yes · comment: after 18:00", "Form reply: env: staging · ok: no", "Form reply: env: elsewhere · ok: no", "Just do it"]) {
    const page = await openChat(undefined, { transcripts: { [ME]: thread(says(form), says(reply, "prompt")) } });
    answered.push([reply, look(screen.getByTestId("injected-form"))]);
    // Enlarged, it reads the same, and the form in the thread is the one that answers.
    await press(/^Expand/);
    const inThread = answered.at(-1)![1] as string[];
    expect(look(screen.getByTestId("artifact-modal")).slice(3, -1)).toEqual(inThread.map((line) => line.replace("[Submit]", "[off Submit]")));
    await page.close();
  }
  expect(answered).toEqual([
    [
      "Form reply: env: prod · ok: yes · comment: after 18:00",
      [
        "Environment",
        "{Environment: Choose… | staging | (prod)}",
        "Back up",
        "{on } Yes",
        "Comment",
        "{Comment: after 18:00}",
        "<check> Sent as your reply",
      ],
    ],
    [
      "Form reply: env: staging · ok: no",
      ["Environment", "{Environment: Choose… | (staging) | prod}", "Back up", "{} Yes", "<check> Sent as your reply"],
    ],
    [
      "Form reply: env: elsewhere · ok: no",
      ["Environment", "{Environment: (Choose…) | staging | prod}", "Back up", "{} Yes", "<check> Sent as your reply"],
    ],
    ["Just do it", ["Environment", "{Environment: (Choose…) | staging | prod}", "Back up", "{} Yes", "[<chevron-right>Comment] [Submit]"]],
  ]);
});

const FLOW = `Architecture([
  {id: "api", title: "Billing API", description: "Public entry point", bullets: ["99.9 %", "two regions"], badges: ["team-a", "tier 1"], status: "exists", group: "core"},
  {id: "db", title: "Ledger DB", status: "new", group: "core"},
  {id: "bus", title: "Event bus", status: "event"},
  {id: "mail", title: "Mailer", status: "external"},
  {id: "old", title: "Old API", status: "adapt"},
  {id: "b", title: "<b>bold</b>"}
], [
  {from: "api", to: "db", label: "writes"},
  {from: "db", to: "bus", label: "emits", kind: "event"},
  {from: "bus", to: "mail", kind: "optional"},
  {from: "mail", to: "api", label: "bounces", kind: "return"},
  {from: "core", to: "old"}
], [{id: "core", title: "Core", count: 2, parent: "all"}, {id: "all", title: "Everything"}], "Billing")`.replace(/\n\s*/g, "");

it("a diagram shows its boxes, its arrows and what their kinds and states mean; a part opens its detail, which may be asked about (CORE-469)", async () => {
  await say(block(FLOW));
  const arch = screen.getByTestId("injected-architecture");
  expect(look(frames()[0], true)).toEqual([
    "<network> Billing",
    "[<zoom-in> Zoom in] [<zoom-out> Zoom out] [off <rotate-ccw> Reset] [<maximize2> Full screen]",
    "[<maximize2>Expand]",
    "[Everything] [Core2] <icon> [Billing API Public entry point 99.9 % two regions exists team-a tier 1] [Ledger DB to build] [Event bus event] [Mailer external] [Old API to adapt] [<b>bold</b>] <icon>",
    "<icon>Call",
    "<icon>Event",
    "<icon>Return",
    "<icon>Optional",
    "exists",
    "to build",
    "event",
    "external",
    "to adapt",
  ]);
  expect([...arch.querySelectorAll("[data-testid=arch-edge]")].map((e) => `${e.getAttribute("data-kind")} ${e.querySelector("path")!.getAttribute("class")} ${e.querySelector("path")!.getAttribute("marker-end")}`)).toEqual([
    "call inj-arch__edge inj-arch__edge--call url(#arch-arrow-call)",
    "event inj-arch__edge inj-arch__edge--event url(#arch-arrow-event)",
    "optional inj-arch__edge inj-arch__edge--optional url(#arch-arrow-optional)",
    "return inj-arch__edge inj-arch__edge--return url(#arch-arrow-return)",
    "call inj-arch__edge inj-arch__edge--call url(#arch-arrow-call)",
  ]);
  expect([...arch.querySelectorAll("marker")].map((m) => m.id)).toEqual([
    "arch-arrow-call",
    "arch-arrow-event",
    "arch-arrow-return",
    "arch-arrow-optional",
  ]);
  expect([...arch.querySelectorAll(".inj-arch__group")].map((g) => `${g.textContent} ${g.getAttribute("data-depth")}`)).toEqual([
    "Everything 0",
    "Core2 1",
  ]);
  expect([...arch.querySelectorAll("[data-testid=arch-legend] li")].map((li) => `${li.textContent} ${li.querySelector("line")?.getAttribute("class") ?? li.querySelector("span")?.getAttribute("data-status")}`)).toEqual([
    "Call inj-arch__edge inj-arch__edge--call",
    "Event inj-arch__edge inj-arch__edge--event",
    "Return inj-arch__edge inj-arch__edge--return",
    "Optional inj-arch__edge inj-arch__edge--optional",
    "exists exists",
    "to build new",
    "event event",
    "external external",
    "to adapt adapt",
  ]);
  // The words of the arrows are drawn after the boxes: a box never hides one.
  expect(screen.getAllByTestId("arch-edge-label").map((el) => el.textContent)).toEqual(["writes", "emits", "bounces"]);
  expect(screen.getByTestId("arch-node-b").compareDocumentPosition(screen.getAllByTestId("arch-edge-label")[0])).toEqual(4);
  expect(arch.querySelector("b")).toEqual(null);
  const chosen = () => [arch.querySelectorAll("[data-selected]").length, ...[...arch.querySelectorAll("[aria-pressed=true]")].map((el) => el.getAttribute("data-testid")), ...zone("arch-detail")];
  const seen = [];
  for (const part of ["arch-node-api", "arch-node-db", "arch-group-core", "arch-group-all", "arch-group-all", "arch-node-bus", "arch-node-bus"]) {
    await click(part);
    seen.push(chosen());
  }
  expect(seen).toEqual([
    [1, "arch-node-api", "Billing API", "Public entry point", "99.9 %", "two regions", "[<message-square-quote>Ask about « Billing API »]"],
    [1, "arch-node-db", "Ledger DB [<message-square-quote>Ask about « Ledger DB »]"],
    [1, "arch-group-core", "Core [<message-square-quote>Ask about « Core »]"],
    [1, "arch-group-all", "Everything [<message-square-quote>Ask about « Everything »]"],
    [0, "(no arch-detail)"],
    [1, "arch-node-bus", "Event bus [<message-square-quote>Ask about « Event bus »]"],
    [0, "(no arch-detail)"],
  ]);
  await click("arch-group-core");
  await click("arch-ask");
  await click("arch-node-db");
  await click("arch-ask");
  await write(`${screen.getByTestId<HTMLTextAreaElement>("reply-input").value}is it new?`);
  await click("reply-send");
  expect(sent()).toEqual([
    "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"About Core:\\nAbout Ledger DB: is it new?\",\"poste\":\"poste-A\"}",
  ]);
});

/** The room the diagram has. */
const room = (width: number, height: number) => {
  const mine = (el: Element) => el.classList.contains("inj-arch__viewport");
  vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(function (this: Element) { return mine(this) ? width : 0; });
  vi.spyOn(Element.prototype, "clientHeight", "get").mockImplementation(function (this: Element) { return mine(this) ? height : 0; });
};
const stage = () => {
  const el = screen.getAllByTestId("arch-stage").at(-1)!;
  const [w, h] = [el.style.width, el.style.height].map((px) => Math.round(Number.parseFloat(px)));
  return `${w}x${h} at ${Number(Number.parseFloat(el.dataset.zoom!).toFixed(2))}, holds ${Math.round(Number.parseFloat(el.parentElement!.style.width))}x${Math.round(Number.parseFloat(el.parentElement!.style.height))}`;
};
const CHAIN = 'Architecture([{id: "a", title: "A"}, {id: "b", title: "B"}, {id: "c", title: "C"}], [{from: "a", to: "b"}, {from: "b", to: "c"}], [], "Chain")';

it("the diagram zooms by its buttons, between two ends, and by the wheel in full screen only", async () => {
  room(900, 300);
  await say(block(CHAIN));
  const tool = (name: string) => screen.getByRole("button", { name });
  const wheel = async (deltaY: number) => {
    const event = new WheelEvent("wheel", { deltaY, bubbles: true, cancelable: true });
    act(() => void screen.getByTestId("arch-viewport").dispatchEvent(event));
    await settled();
    return [event.defaultPrevented ? "held" : "the page scrolls", stage()];
  };
  expect([stage(), await hint(tool("Reset"))]).toEqual(["784x54 at 1, holds 784x54", ["ResetThe diagram is at its starting view."]]);
  const seen = [];
  for (let i = 0; i < 5; i++) {
    fireEvent.click(tool("Zoom in"));
    await settled();
    seen.push(stage());
  }
  expect([seen, await hint(tool("Zoom in")), await hint(tool("Zoom out"))]).toEqual([
    [
      "784x54 at 1.25, holds 980x68",
      "784x54 at 1.56, holds 1225x84",
      "784x54 at 1.95, holds 1531x105",
      "784x54 at 2.44, holds 1914x132",
      "784x54 at 2.5, holds 1960x135",
    ],
    ["Zoom inLargest zoom reached."],
    ["Zoom out"],
  ]);
  seen.length = 0;
  for (let i = 0; i < 9; i++) {
    fireEvent.click(tool("Zoom out"));
    await settled();
    seen.push(stage());
  }
  expect([seen.slice(-3), await hint(tool("Zoom out"))]).toEqual([
    ["784x54 at 0.52, holds 411x28", "784x54 at 0.42, holds 329x23", "784x54 at 0.4, holds 314x22"],
    ["Zoom outSmallest zoom reached."],
  ]);
  await press("Reset");
  expect(stage()).toEqual("784x54 at 1, holds 784x54");
  expect(await wheel(-100)).toEqual(["the page scrolls", "784x54 at 1, holds 784x54"]);
  await press("Full screen");
  const arch = screen.getByTestId("injected-architecture");
  expect([arch.hasAttribute("data-full"), look(arch)[0], zone("chat-frame-tools"), stage()]).toEqual([
    true,
    "Chain",
    [],
    "784x54 at 1.15, holds 900x62",
  ]);
  expect([await wheel(-100), await wheel(100), await wheel(100)]).toEqual([
    ["held", "784x54 at 1.43, holds 1125x77"],
    ["held", "784x54 at 1.15, holds 900x62"],
    ["held", "784x54 at 0.92, holds 720x50"],
  ]);
  fireEvent.keyDown(document, { key: "a" });
  await settled();
  expect(arch.hasAttribute("data-full")).toEqual(true);
  fireEvent.keyDown(document, { key: "Escape" });
  await settled();
  expect([arch.hasAttribute("data-full"), stage(), await wheel(-100)]).toEqual([
    false,
    "784x54 at 0.92, holds 720x50",
    ["the page scrolls", "784x54 at 0.92, holds 720x50"],
  ]);
  await press("Full screen");
  await press("Exit full screen");
  expect(arch.hasAttribute("data-full")).toEqual(false);
  // Asked from the full screen, it goes back to the thread, where the box is.
  await press("Full screen");
  await click("arch-node-b");
  await click("arch-ask");
  expect([arch.hasAttribute("data-full"), document.activeElement === screen.getByTestId("reply-input")]).toEqual([false, true]);
});

it("a diagram drawn at one scale in the thread and in full screen still zooms by the wheel there", async () => {
  room(784, 60);
  await say(block(CHAIN));
  const before = stage();
  await press("Full screen");
  const same = stage();
  const event = new WheelEvent("wheel", { deltaY: -100, bubbles: true, cancelable: true });
  act(() => void screen.getByTestId("arch-viewport").dispatchEvent(event));
  await settled();
  expect([same, event.defaultPrevented, stage()]).toEqual([before, true, "784x54 at 1.25, holds 980x68"]);
});

it("the diagram runs left to right, or top to bottom where that reads larger, and never under a readable size", async () => {
  const seen: Record<string, string> = {};
  for (const [name, width, height, full, phone] of [
    ["a wide column", 1000, 0], ["a column it just fits", 784, 0], ["a narrower one", 700, 0], ["a phone where the other way reads a little larger", 700, 0, false, true], ["a narrow column", 400, 0], ["a sliver", 150, 0],
    ["a phone", 360, 0, false, true], ["a phone's sliver", 60, 0, false, true],
    ["a full screen", 1600, 900, true], ["a low one", 1600, 60, true], ["a small one", 300, 200, true], ["not laid out yet", 0, 0],
  ] as [string, number, number, boolean?, boolean?][]) {
    room(width, height);
    window.innerWidth = phone ? 390 : 1280;
    const page = await say(block(CHAIN));
    if (full) await press("Full screen");
    seen[name] = stage();
    expect(screen.queryByTestId("arch-zoom-in") === null).toBe(!!phone);
    await page.close();
  }
  expect(seen).toEqual({
    "a wide column": "784x54 at 1, holds 784x54",
    "a column it just fits": "784x54 at 1, holds 784x54",
    "a narrower one": "784x54 at 0.89, holds 700x48",
    "a phone where the other way reads a little larger": "224x242 at 1, holds 224x242",
    "a narrow column": "224x242 at 1, holds 224x242",
    "a sliver": "224x242 at 0.85, holds 190x206",
    "a phone": "224x242 at 1, holds 224x242",
    "a phone's sliver": "224x242 at 0.4, holds 90x97",
    "a full screen": "784x54 at 1.6, holds 1254x86",
    "a low one": "784x54 at 1.11, holds 871x60",
    "a small one": "224x242 at 0.83, holds 185x200",
    "not laid out yet": "784x54 at 1, holds 784x54",
  });
  // The column gets narrower while the diagram is on screen.
  window.innerWidth = 1280;
  room(1000, 0);
  await say(block(CHAIN));
  const before = stage();
  room(400, 0);
  await terms.resize({});
  expect([before, stage()]).toEqual(["784x54 at 1, holds 784x54", "224x242 at 1, holds 224x242"]);
});

it("on a phone the diagram's tools are in the enlarged panel, where all of it fits (CORE-482, CORE-484)", async () => {
  room(300, 0);
  window.innerWidth = 390;
  const to = ["db", "bus", "mail"];
  await say(block(`Architecture([{id: "api", title: "API"}, ${to.map((id) => `{id: "${id}", title: "${id}"}`).join(", ")}], [${to.map((id) => `{from: "api", to: "${id}"}`).join(", ")}], [], "Fan")`));
  expect(look(frames()[0])[0]).toEqual("<network> Fan [<maximize2> Expand]");
  const inThread = stage();
  await press("Expand");
  const panel = within(screen.getByTestId("artifact-modal"));
  expect(look(panel.getByTestId("chat-expanded-tools"))).toEqual([
    "[<zoom-in> Zoom in] [<zoom-out> Zoom out] [off <rotate-ccw> Reset] [<maximize2> Full screen]",
  ]);
  expect([inThread, stage()]).toEqual(["504x166 at 0.6, holds 300x99", "504x166 at 0.6, holds 300x99"]);
  fireEvent.click(within(panel.getByTestId("chat-expanded-tools")).getByRole("button", { name: "Zoom in" }));
  await settled();
  expect(stage()).toEqual("504x166 at 0.74, holds 375x124");
});

it("what PDO cannot draw stays the text the agent wrote, in the bubble with the words around it; nothing of it runs", async () => {
  const chart = (kind: string, labels: string, ...series: string[]) => `Chart("${kind}", ${labels}, [${series.map((v, i) => `{name: "s${i}", values: ${v}}`).join(", ")}])`;
  const refused: Record<string, string> = {
    "an unknown component": "root = Gauge(1)",
    "a wrong type": 'root = Table(["A"], 3)',
    "cut short": 'root = Table(["A"], [["x"],',
    "no root": 'x = Table(["A"], [["x"]])',
    "a name never defined": 'root = Table(["A"], rows)',
    prose: "hello",
    "a script": "<img src=x onerror=alert(1)>",
    "an unknown state": 'root = Architecture([{id: "a", title: "A", status: "bogus"}])',
    "a node without a title": 'root = Architecture([{id: "a"}])',
    "an unknown kind of chart": `root = ${chart("radar", '["a"]', "[1]")}`,
    "a chart of words": `root = ${chart("bar", '["a"]', '["many"]')}`,
    "a chart of nothing": 'root = Chart("line", [], [])',
    "a value short": `root = ${chart("line", '["a", "b"]', "[1]")}`,
    "a negative slice": `root = ${chart("pie", '["a", "b"]', "[-1, 2]")}`,
  };
  const told: Record<string, string[]> = {};
  for (const [name, source] of Object.entries(refused)) {
    const page = await say("Before", `\`\`\`openui\n${source}\n\`\`\``, "After");
    const bubbles = screen.getAllByTestId("conversation-message-agent");
    told[name] = [`${bubbles.length} bubble`, ...look(bubbles[0]), ...(screen.queryByTestId("chat-component") ? ["DRAWN"] : []), ...(document.querySelector("img") ? ["RUN"] : [])];
    await page.close();
  }
  expect(told).toEqual({
    "an unknown component": ["1 bubble", "Before", "root = Gauge(1)", "After"],
    "a wrong type": ["1 bubble", "Before", "root = Table([\"A\"], 3)", "After"],
    "cut short": ["1 bubble", "Before", "root = Table([\"A\"], [[\"x\"],", "After"],
    "no root": ["1 bubble", "Before", "x = Table([\"A\"], [[\"x\"]])", "After"],
    "a name never defined": ["1 bubble", "Before", "root = Table([\"A\"], rows)", "After"],
    "prose": ["1 bubble", "Before", "hello", "After"],
    "a script": ["1 bubble", "Before", "<img src=x onerror=alert(1)>", "After"],
    "an unknown state": ["1 bubble", "Before", "root = Architecture([{id: \"a\", title: \"A\", status: \"bogus\"}])", "After"],
    "a node without a title": ["1 bubble", "Before", "root = Architecture([{id: \"a\"}])", "After"],
    "an unknown kind of chart": ["1 bubble", "Before", "root = Chart(\"radar\", [\"a\"], [{name: \"s0\", values: [1]}])", "After"],
    "a chart of words": ["1 bubble", "Before", "root = Chart(\"bar\", [\"a\"], [{name: \"s0\", values: [\"many\"]}])", "After"],
    "a chart of nothing": ["1 bubble", "Before", "root = Chart(\"line\", [], [])", "After"],
    "a value short": ["1 bubble", "Before", "root = Chart(\"line\", [\"a\", \"b\"], [{name: \"s0\", values: [1]}])", "After"],
    "a negative slice": ["1 bubble", "Before", "root = Chart(\"pie\", [\"a\", \"b\"], [{name: \"s0\", values: [-1, 2]}])", "After"],
  });
});

it("a frame is named by the component's caption, else by its kind", async () => {
  await say(block('Table(["A"], [["x"]], "  ")'), "Between.", block('Form([{name: "a", label: "A", type: "text"}])'), block('Architecture([{id: "a", title: "A"}])'));
  expect([...screen.getByTestId("chat-thread-list").querySelectorAll("[data-testid=chat-component], [data-testid=conversation-message-agent]")].map((el) => el.getAttribute("aria-label") ?? el.textContent).slice(-4)).toEqual([
    "Table",
    "Between.",
    "Form",
    "Architecture",
  ]);
  // The frame is its only border.
  expect(frames().map((f) => [f.getAttribute("data-kind"), f.querySelector(".inj-table, .inj-form, .inj-arch")!.hasAttribute("data-framed")])).toEqual([["Table", true], ["Form", true], ["Architecture", true]]);
});
