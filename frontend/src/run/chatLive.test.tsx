import { act, fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import type { TranscriptEntry } from "../shared/generated/TranscriptEntry";
import { analyst, aroundEachChat, at, block, calls, chat, chatRun, click, lap, live, look, openChat, press, ran, says, sent, settled, thread, write, zone } from "../test/chatPage";
import { refused, settle } from "../test/daemon";

/** What the agents write in `live/`: the components the thread shows at their write (CORE-483, CORE-490), all of them in the Files. */
aroundEachChat();

const TABLE = block('Table(["Step", "Status"], [["Cart", "done"]], "Checkout steps")');
const FORM = block('Form([{name: "env", label: "Environment", type: "choice", options: ["staging", "prod"], required: true}], "Deploy")');
const ME = "reviewer/2";
const wrote = (name: string, tool = "Write", over = {}) => calls(tool, `/repo/.pdo/artifacts/${ME.replace("/", "/iter-")}/live/${name}.md`, over);
const file = (name: string, where = ME) => `${where.replace("/", "/iter-")}/live/${name}.md`;
const of = (key = ME) => look(lap(key)).slice(1);
const closeModal = async () => (fireEvent.click(within(screen.getByTestId("artifact-modal")).getByRole("button", { name: "Close" })), settled());
/** The daemon's clock goes by; the sections and the Files read again. */
const later_ = () => settle(4_000);
const say = (...entries: TranscriptEntry[]) => (chat.state.transcripts[ME] = thread(...entries));

it("a component shows under the row that first wrote its file, updated in place, its writes counted; a text is in the Files alone", async () => {
  await openChat(undefined, {
    transcripts: { [ME]: thread(says("Go", "prompt"), says("Here are the steps."), wrote("results"), wrote("report"), says("Anything else?")) },
    io: { [ME]: { live: [live(ME, "report"), live(ME, "results", "09:55")] } },
    files: { [file("results")]: TABLE, [file("report")]: "# Progress\n\nStep 3/4." },
  });
  expect(of()).toEqual([
    "Here are the steps.",
    "[<circle-check> 2 actions · Write live/results.md, Write live/report.md <chevron-right>]",
    "<table2> Checkout steps live/results.md live 09:55 [<maximize2>Expand]",
    "[Step] [Status]",
    "Cart done",
    "Anything else?",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
  ]);
  expect(zone("chat-files-live")).toEqual([
    "<file-text> [report] markdown reviewer/iter-2/live/report.md 09:50 [<maximize2> Expand report]",
    "<table2> [results] component · table reviewer/iter-2/live/results.md 09:55 [<maximize2> Expand results]",
  ]);
  // Written again: at its first write still, with what it now says.
  chat.state.files[file("results")] = TABLE.replace("done", "shipped");
  chat.state.io[ME] = { live: [live(ME, "report"), live(ME, "results", "09:58")] };
  say(says("Go", "prompt"), says("Here are the steps."), wrote("results"), wrote("report"), says("Anything else?"), says("Ship it", "prompt"), calls("Edit", "/repo/src/cart.ts"), wrote("results", "Edit"), wrote("results", "Write", { status: "error" }), calls("Read", `/repo/.pdo/artifacts/${file("results")}`));
  await later_();
  expect(of()).toEqual([
    "Here are the steps.",
    "[<circle-check> 2 actions · Write live/results.md, Write live/report.md <chevron-right>]",
    "<table2> Checkout steps live/results.md live 09:58 · 2nd write [<maximize2>Expand]",
    "[Step] [Status]",
    "Cart shipped",
    "Anything else?",
    "Ship it",
    "[<circle-x> 4 actions · Edit cart.ts, Edit live/results.md, Write live/results.md, Read live/results.md <chevron-right>]",
    "<loader-circle> Reviewer is working… 29m 4s [<square> Interrupt]",
  ]);
  expect(chat.asked(/artifact\?/).filter((read) => read.includes("results"))).toHaveLength(2);
});

it("a component no write names closes its section until its write is read; what is not produced, or found on disk, shows nowhere in the thread", async () => {
  const names = ["pending", "found", "chart", "photo", "broken"];
  const [pending, found, chart, photo, broken] = names.map((name) => live(ME, name));
  pending.files[0].exists = false;
  found.files[0].inherited = true;
  photo.port_type = "image";
  await openChat(undefined, {
    transcripts: { [ME]: thread(says("Go", "prompt"), calls("Bash", "cat > live/chart.md"), says("Chart written.")) },
    io: { [ME]: { live: [pending, found, chart, photo, broken] } },
    files: { [file("found")]: TABLE, [file("chart")]: block('Chart("bar", ["a", "b"], [{name: "n", values: [1, 2]}], "Costs")'), [file("broken")]: block('Table(["Step"') },
  });
  expect(of()).toEqual([
    "[<circle-check> 1 action · Bash cat > live/chart.md <chevron-right>]",
    "Chart written.",
    "<chart-line> Costs live/chart.md live 09:50 [<table2> Show the values] [<maximize2>Expand]",
    "n",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
  ]);
  expect(zone("chat-files-live", true)).toEqual([
    "pending not produced",
    "‹pending · not produced›",
    "found not produced",
    "‹found · not produced›",
    "<chart-line> [chart] component · chart‹component · chart› reviewer/iter-2/live/chart.md 09:50 [<maximize2> Expand chart]",
    "‹chart · reviewer/iter-2/live/chart.md›",
    "<file-image> [photo] image‹image› reviewer/iter-2/live/photo.md 09:50 [<maximize2> Expand photo]",
    "‹photo · reviewer/iter-2/live/photo.md›",
    "<file-text> [broken] markdown‹markdown› reviewer/iter-2/live/broken.md 09:50 [<maximize2> Expand broken]",
    "‹broken · reviewer/iter-2/live/broken.md›",
  ]);
  say(says("Go", "prompt"), calls("Bash", "cat > live/chart.md"), says("Chart written."), wrote("chart"), says("There."));
  await settle(2_000);
  expect(of().map((line) => line.slice(0, 60))).toEqual([
    "[<circle-check> 1 action · Bash cat > live/chart.md <chevron",
    "Chart written.",
    "[<circle-check> 1 action · Write live/chart.md <chevron-righ",
    "<chart-line> Costs live/chart.md live 09:50 [<table2> Show t",
    "n",
    "There.",
    "<loader-circle> Reviewer is working… 29m 2s [<square> Interr",
  ]);
});

it("each section shows the components of its own node and lap, a finished one's as well", async () => {
  await openChat(undefined, {
    transcripts: { "analyst/1": thread(says("Go", "prompt"), calls("Write", `/repo/${file("plan", "analyst/1")}`), says("Planned.")) },
    io: { "analyst/1": { live: [live("analyst/1", "plan", "09:05"), live("analyst/1", "notes", "09:06")] } },
    files: { [file("plan", "analyst/1")]: `Some context.\n\n${TABLE}\n\nMore text.\n\n${block('Table(["Step"')}`, [file("notes", "analyst/1")]: "# Notes" },
  });
  expect([of("analyst/1"), of("analyst/2"), zone("chat-files-live")]).toEqual([
    [
      "[<circle-check> 1 action · Write live/plan.md <chevron-right>]",
      "<file-text> plan live/plan.md live 09:05 [<maximize2>Expand]",
      "Some context.",
      "Checkout steps",
      "[Step] [Status]",
      "Cart done",
      "More text.",
      "root = Table([\"Step\"",
      "Planned.",
    ],
    ["<message-square> No message"],
    ["(no chat-files-live)"],
  ]);
  // The text around a component keeps off the edge of its frame.
  expect(screen.getByText("Some context.").closest(".chat-art__body > * .chat-art__mixed, .chat-art__body > .chat-art__mixed")).not.toBeNull();
});

it("Expand opens it in the enlarged panel, whose header is the frame's; a phone's frame keeps its caption alone (CORE-482, CORE-484)", async () => {
  await openChat(undefined, {
    transcripts: { [ME]: thread(wrote("results"), wrote("mixed")) },
    io: { [ME]: { live: [live(ME, "results"), live(ME, "mixed")] } },
    files: { [file("results")]: TABLE, [file("mixed")]: `Some context.\n\n${TABLE}` },
  });
  const frames = () => screen.getAllByTestId("chat-live-artifact");
  const expand = async (i: number) => (fireEvent.click(within(frames()[i]).getByTestId("chat-live-expand")), await settled(), look(screen.getByTestId("artifact-modal"), true));
  expect(await expand(0)).toEqual([
    "<table2> Checkout steps‹Checkout steps› live/results.md 09:50 <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "[Step] [Status]",
    "Cart done",
    "markdown‹reviewer/iter-2/live/results.md›",
  ]);
  await closeModal();
  expect(await expand(1)).toEqual([
    "<file-text> mixed‹mixed› reviewer/iter-2/live/mixed.md‹reviewer/iter-2/live/mixed.md› <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Some context.",
    "Checkout steps",
    "[Step] [Status]",
    "Cart done",
    "Nightly · markdown · 10 B‹reviewer/iter-2/live/mixed.md›",
  ]);
  await closeModal();
  expect(screen.queryByTestId("artifact-modal")).toBeNull();
  window.innerWidth = 390;
  act(() => void fireEvent(window, new Event("resize")));
  await settled();
  expect(look(frames()[0], true)).toEqual([
    "<table2> Checkout steps‹Checkout steps · live/results.md · 09:50› live [<maximize2> Expand]",
    "[Step] [Status]",
    "Cart done",
  ]);
  expect((await expand(0)).slice(0, 3)).toEqual([
    "<table2> Checkout steps‹Checkout steps› live/results.md 09:50 <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
  ]);
});

it("a form is answered in the thread by a readable message, stays answered after a reload, and is posed again at its next write", async () => {
  const said = [says("Go", "prompt", { at: at("09:50") }), wrote("deploy", "Write", { at: at("09:51") })];
  const held = { transcripts: { [ME]: thread(...said) }, io: { [ME]: { live: [live(ME, "deploy", "09:51")] } }, files: { [file("deploy")]: FORM } };
  const page = await openChat(undefined, held);
  const form = () => [...look(screen.getByTestId("injected-form")), screen.getByTestId("injected-form").dataset.state ?? "open"];
  const pick = async (value: string) => (fireEvent.change(within(screen.getByTestId("injected-form")).getByRole("combobox"), { target: { value } }), settled());
  const alerts = () => within(screen.getByTestId("injected-form")).queryAllByRole("alert").map((el) => el.textContent);
  expect([form(), alerts()]).toEqual([["Environment *", "{Environment *: (Choose…) | staging | prod}", "[<chevron-right>Comment] [Submit]", "open"], []]);
  chat.on("POST /runs/*/nodes/*/reply", refused("The node no longer has a live session."));
  await pick("staging");
  await click("injected-form-submit");
  expect(form()).toEqual([
    "Environment *",
    "{Environment *: Choose… | (staging) | prod}",
    "[<chevron-right>Comment] [Submit]",
    "The node no longer has a live session.",
    "open",
  ]);
  expect(alerts()).toEqual(["The node no longer has a live session."]);
  chat.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false });
  await pick("prod");
  await click("injected-form-submit");
  expect([form(), sent()]).toEqual([
    ["Environment *", "{Environment *: Choose… | staging | (prod)}", "<check> Sent as your reply", "sent"],
    [
      "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Form reply: env: staging\",\"poste\":\"poste-A\"}",
      "POST /runs/r1/nodes/reviewer/reply {\"iter\":2,\"text\":\"Form reply: env: prod\",\"poste\":\"poste-A\"}",
    ],
  ]);
  say(...said, says("Form reply: env: prod", "prompt", { at: at("09:52") }));
  await later_();
  // Enlarged, it reads: what it sent, and nothing to send.
  fireEvent.click(screen.getByTestId("chat-live-expand"));
  await settled();
  expect(look(screen.getByTestId("artifact-modal")).slice(0, 12)).toEqual([
    "<list-checks> Deploy live/deploy.md 09:51 <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Environment *",
    "{Environment *: Choose… | staging | (prod)}",
    "<check> Sent as your reply",
    "markdown",
  ]);
  await closeModal();
  await page.close();

  const reloaded = await openChat(undefined, { ...held, transcripts: { [ME]: thread(...said, says("Form reply: env: prod", "prompt", { at: at("09:52") })) } });
  expect(form()).toEqual(["Environment *", "{Environment *: Choose… | staging | (prod)}", "<check> Sent as your reply", "sent"]);
  chat.state.io[ME] = { live: [live(ME, "deploy", "09:55")] };
  await later_();
  expect(form()).toEqual(["Environment *", "{Environment *: (Choose…) | staging | prod}", "[<chevron-right>Comment] [Submit]", "open"]);
  // Sent from here, then written again before the thread says so: posed again all the same.
  chat.on("POST /runs/*/nodes/*/reply", { ok: true, pilot_elsewhere: false });
  await pick("staging");
  await click("injected-form-submit");
  const before = form().at(-1);
  chat.state.io[ME] = { live: [live(ME, "deploy", "09:58")] };
  await later_();
  expect([before, form()]).toEqual(["sent", ["Environment *", "{Environment *: (Choose…) | staging | prod}", "[<chevron-right>Comment] [Submit]", "open"]]);
  // Its node over, nobody reads an answer any more.
  await reloaded.nodes(ran("reviewer", [["completed", "09:11", "09:19"], ["completed", "09:31", "10:00"]]));
  expect(form()).toEqual(["Environment *", "{Environment *: (Choose…) | staging | prod}", "[<chevron-right>Comment] [off Submit]", "open"]);
  expect(screen.getByRole("combobox")).toBeEnabled();
});

it("a component may fill the box, never send it; without anyone to answer it does not offer to (CORE-469)", async () => {
  const page = await openChat(undefined, {
    transcripts: { [ME]: thread(wrote("flow")) },
    io: { [ME]: { live: [live(ME, "flow")] } },
    files: { [file("flow")]: block('Architecture([{id: "api", title: "Checkout API"}, {id: "web", title: "Web shop"}], [{from: "web", to: "api"}], [], "Checkout flow")') },
  });
  const field = () => screen.getByTestId<HTMLTextAreaElement>("reply-input");
  await click("arch-node-api");
  await click("arch-ask");
  expect([field().value, document.activeElement === field(), field().selectionStart]).toEqual(["About Checkout API: ", true, 20]);
  await write("About Checkout API: is it slow?");
  await click("arch-node-web");
  await click("arch-ask");
  expect([field().value, sent()]).toEqual(["About Checkout API: is it slow?\nAbout Web shop: ", []]);
  await page.nodes(ran("reviewer", [["completed", "09:11", "09:19"], ["completed", "09:31", "10:00"]]));
  await click("arch-node-api");
  expect(screen.queryByTestId("arch-ask")).toBeNull();
});

it("a block written in a message, as in earlier Runs, is still a component; what cannot be read stays text", async () => {
  await openChat(undefined, { transcripts: { [ME]: thread(says(`Look:\n\n${TABLE}\n\nand this:\n\n${block('Table(["Step"')}`)) } });
  expect(of()).toEqual([
    "Look:",
    "<table2> Checkout steps [<maximize2>Expand]",
    "[Step] [Status]",
    "Cart done",
    "and this:",
    "root = Table([\"Step\"",
    "<loader-circle> Reviewer is working… 29m 0s [<square> Interrupt]",
  ]);
  // On the agent's side, as its other words.
  expect(screen.getAllByTestId("conversation-message-agent").map((bubble) => bubble.dataset.from)).toEqual(["agent", "agent"]);
  // The words are in bubbles, the component is out of them.
  expect(screen.getAllByTestId("conversation-message-agent").map((bubble) => look(bubble).join(" "))).toEqual(["Look:", 'and this: root = Table(["Step"']);
  await press("Expand");
  expect(zone("artifact-modal")).toEqual([
    "<table2> Checkout steps",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "[Step] [Status]",
    "Cart done",
    "markdown",
  ]);
});

it("the Files: this lap's or every lap's, what is still expected, read again while the node works (CORE-463, CORE-490)", async () => {
  const port = (name: string, paths: string[], over = {}) => ({ port: name, port_type: "markdown", repeated: false, missing: false, files: paths.map((path) => ({ path, exists: true, size: 10, frontmatter: null })), ...over }) as never;
  const unwritten = (name: string, where: string) => ({ ...live(where, name), declared: true, files: [], updated_at: null });
  const page = await openChat(chatRun(), {
    io: {
      "reviewer/1": { inputs: [port("spec", ["analyst/iter-1/spec.md"])], outputs: [port("review", ["reviewer/iter-1/review.md"])], live: [live("reviewer/1", "notes"), unwritten("results", "reviewer/1"), unwritten("summary", "reviewer/1")] },
      [ME]: { inputs: [port("spec", ["analyst/iter-1/spec.md", "analyst/iter-2/spec.md"])], outputs: [port("review", [], { missing: true })], live: [live(ME, "results"), unwritten("summary", ME)] },
    },
    files: { [file("results")]: TABLE, [file("notes", "reviewer/1")]: "# Notes" },
  });
  expect(zone("chat-files", true)).toEqual([
    "Files",
    "[on Current] [All]",
    "[<chevron-down> Inputs 1]",
    "<file-text: markdown> [spec]‹spec› analyst/iter-1/spec.md‹spec · markdown · analyst/iter-1/spec.md · 20 B› 20 B <download> [<arrow-up-right> Open spec]",
    "Input files MD spec.md 10 B‹spec.md›",
    "[<chevron-down> Outputs 1]",
    "<circle> review‹review› expected",
    "[<chevron-down> Live artifacts 2]",
    "<table2> [results] component · table‹component · table› reviewer/iter-2/live/results.md 09:50 [<maximize2> Expand results]",
    "‹results · reviewer/iter-2/live/results.md›",
    "summary not produced",
    "‹summary · not produced›",
  ]);
  fireEvent.click(screen.getByRole("radio", { name: "All" }));
  await settled();
  expect([zone("chat-files"), chat.asked(/\/io\?/).map((r) => r.split("/nodes/")[1])]).toEqual([
    [
      "Files",
      "[Current] [on All]",
      "[<chevron-down> Inputs 1]",
      "<file-text: markdown> [spec] analyst/iter-1/spec.md 20 B <download> [<arrow-up-right> Open spec]",
      "Input files MD spec.md 10 B",
      "[<chevron-down> Outputs 1]",
      "<file-text: markdown> [review] reviewer/iter-1/review.md 10 B [<copy> Copy raw file] <download> [<arrow-up-right> Open review]",
      "[<chevron-down> Live artifacts 3]",
      "<file-text> [notes] markdown reviewer/iter-1/live/notes.md 09:50 [<maximize2> Expand notes]",
      "summary not produced",
      "<table2> [results] component · table reviewer/iter-2/live/results.md 09:50 [<maximize2> Expand results]",
    ],
    [
      "reviewer/io?iter=2",
      "reviewer/io?iter=2",
      "analyst/io?iter=1",
      "reviewer/io?iter=1",
      "analyst/io?iter=2",
      "reviewer/io?iter=2",
      "reviewer/io?iter=1",
      "reviewer/io?iter=2",
    ],
  ]);
  fireEvent.click(screen.getByRole("radio", { name: "Current" }));
  await settled();
  // The output is written: seen at the next reading, every 4 s, then no more once the node is over.
  chat.state.io[ME].outputs = [port("review", ["reviewer/iter-2/review.md"])];
  chat.state.files["reviewer/iter-2/review.md"] = "# Fine by me";
  await later_();
  expect(zone("chat-files-outputs")).toEqual([
    "<file-text: markdown> [review] reviewer/iter-2/review.md 10 B [<copy> Copy raw file] <download> [<arrow-up-right> Open review]",
  ]);
  fireEvent.click(within(screen.getByTestId("chat-files-outputs")).getAllByRole("button", { name: "Open review" })[0]);
  await settled();
  expect(zone("artifact-modal")).toEqual([
    "<file-text> review reviewer/iter-2/review.md <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Fine by me",
    "markdown · 10 B",
  ]);
  await closeModal();
  await page.nodes(ran("reviewer", [["completed", "09:11", "09:19"], ["completed", "09:31", "10:00"]]));
  const before = chat.asked(/\/io\?/).length;
  await settle(9_000);
  expect(chat.asked(/\/io\?/)).toHaveLength(before);
  // Read in vain: the lists are empty, not the last ones.
  chat.on("GET /runs/*/nodes/*/io", refused("Not yours."));
  await page.show({ run: chatRun([analyst()]), selectedNodeId: "analyst" });
  expect(zone("chat-files")).toEqual(["Files", "[on Current] [All]", "[<chevron-down> Inputs 0]", "[<chevron-down> Outputs 0]"]);
});

it("a write pulses its row once and marks it fresh until it is opened, whatever is on screen meanwhile", async () => {
  await openChat(chatRun(undefined, { run_id: "fresh" }), {
    io: { [ME]: { live: [live(ME, "report", "09:50"), live(ME, "results", "09:50")] } },
    files: { [file("report")]: "# Progress", [file("results")]: TABLE },
  });
  const rows = () => screen.getAllByTestId("chat-live-row").map((row) => [row.dataset.live, row.dataset.pulse, row.dataset.fresh, within(row).getByTestId("chat-live-when").textContent].filter(Boolean).join(" "));
  const writes = async (report: string, results: string) => ((chat.state.io[ME] = { live: [live(ME, "report", report), live(ME, "results", results)] }), later_());
  const seen: unknown[] = [rows()];
  const then = async (what: string, gesture: () => unknown) => (await gesture(), seen.push([what, ...rows()]));
  await then("the report is written", () => writes("09:58", "09:50"));
  expect(screen.getAllByTestId("chat-live-when")[0]).toHaveAttribute("datetime", at("09:58"));
  await then("the pulse is over", () => settle(1_400));
  await then("written twice in a row", () => writes("09:59", "09:59"));
  await then("every lap's, then this one's", async () => {
    fireEvent.click(screen.getByRole("radio", { name: "All" }));
    await settled();
    fireEvent.click(screen.getByRole("radio", { name: "Current" }));
    await settled();
  });
  await then("the report opened by its name", async () => (fireEvent.click(screen.getAllByTestId("chat-live-row-open")[0]), await settled()));
  expect(zone("artifact-modal").slice(0, 6)).toEqual([
    "<file-text> report reviewer/iter-2/live/report.md <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Progress",
    "markdown · 10 B",
  ]);
  await closeModal();
  await press("Expand report");
  expect(zone("artifact-modal")[0]).toBe("<file-text> report reviewer/iter-2/live/report.md <download> [<copy> Copy raw file]");
  await closeModal();
  await then("the other from anywhere on its row", async () => (fireEvent.click(screen.getAllByTestId("chat-live-row")[1]), await settled()));
  expect(zone("artifact-modal").slice(0, 6)).toEqual([
    "<file-text> results reviewer/iter-2/live/results.md <download> [<copy> Copy raw file]",
    "[<minus> Zoom out] [100%] [<plus> Zoom in]",
    "[<maximize2> Expand] [<x> Close]",
    "Checkout steps",
    "[Step] [Status]",
    "Cart done",
  ]);
  await then("once opened, every lap's, then this one's", async () => {
    await closeModal();
    fireEvent.click(screen.getByRole("radio", { name: "All" }));
    await settled();
    fireEvent.click(screen.getByRole("radio", { name: "Current" }));
    await settled();
  });
  expect(seen).toEqual([
    ["report 09:50", "results 09:50"],
    ["the report is written", "report odd true 09:58", "results 09:50"],
    ["the pulse is over", "report true 09:58", "results 09:50"],
    ["written twice in a row", "report even true 09:59", "results odd true 09:59"],
    ["every lap's, then this one's", "report true 09:59", "results true 09:59"],
    ["the report opened by its name", "report 09:59", "results true 09:59"],
    ["the other from anywhere on its row", "report 09:59", "results 09:59"],
    ["once opened, every lap's, then this one's", "report 09:59", "results 09:59"],
  ]);
});
