import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { later, settle, Status } from "../test/daemon";
import { serve } from "../test/runsList";
import { aroundEachReview, at, card, changed, click, comment, diffOf, eyes, hint, inThread, key, look, openReview, part, plus, press, reads, review, REFS, reviewRun, sent, settled, sha, tab, thread, threads, type } from "../test/reviewPage";

/** The comments of the Review page: written on a line, kept as drafts, sent to the manager, answered, decided (ADR-0067). */
aroundEachReview();

const editor = () => part("review-comment-editor", true);
const field = () => screen.getByTestId<HTMLTextAreaElement>("review-editor-text");
const toast = () => [...part("review-toast"), ...(screen.queryByTestId("review-toast")?.dataset.error ? ["(error)"] : [])];
const drafts = () => JSON.parse(localStorage.getItem("pdo.review.drafts.r1") ?? "[]") as Record<string, unknown>[];
const draft = (n: number, over = {}) => ({ key: `d${n}`, path: "src/main.tsx", side: "new", line: n, from: "fork", to: "tip", text: `Draft ${n}`, created_at: at("09:00"), updated_at: at("09:30"), ...over });
const hour = (iso: unknown) => new Date(iso as string).toTimeString().slice(0, 8);
const keep = (...all: object[]) => localStorage.setItem("pdo.review.drafts.r1", JSON.stringify(all));
const rows = (titles = false) => screen.queryAllByTestId("review-comment-row").map((el) => `${look(el, titles).join(" / ")}${el.dataset.dim ? " (dim)" : ""}`);
/** The daemon took the comments: they are the Run's now. */
const takes = (over: object = {}) => (asked: { body: unknown }) => {
  const { comments } = asked.body as { comments: { path: string; side: "old" | "new"; line: number; from: string; to: string; text: string }[] };
  const news = comments.map((c, i) => comment(`rc-${(review.state.run.review_comments?.length ?? 0) + i + 1}`, { path: c.path, side: c.side, line: c.line, from_ref: c.from, to_ref: c.to, text: c.text, sent_at: at("10:00") }));
  review.state.run = { ...review.state.run, has_manager: true, review_comments: [...(review.state.run.review_comments ?? []), ...news] };
  return { sent: news, batch_id: "b1", manager_started: false, ...over };
};
const SEND = "POST /runs/*/review/comments/send";
const holding = (...review_comments: ReturnType<typeof comment>[]) => ({ run: reviewRun({ has_manager: true, review_comments }) });

it("a comment is written on a line, previewed, kept as a draft, changed, then dropped", async () => {
  await openReview();
  await plus(2);
  expect([editor(), document.activeElement === field()]).toEqual([
    [
      "New comment main.tsx:R2 · destination side‹main.tsx:R2 · destination side› [on Write] [Preview]",
      "{Leave a comment for the manager… Markdown supported.: (Leave a comment for the manager… Markdown supported.)}",
      "[Cancel]‹Cancel (Esc)› [off Send now]‹Save as draft and send this one comment now› [off Save draft]‹Save as draft (Ctrl+Enter); Markdown›",
    ],
    true,
  ]);
  await type(field(), "Why **two**?");
  await tab("Preview");
  expect([editor(), screen.getByTestId("review-editor-preview-body").innerHTML]).toEqual([
    [
      "New comment main.tsx:R2 · destination side‹main.tsx:R2 · destination side› [Write] [on Preview]",
      "Why two?",
      "[Cancel]‹Cancel (Esc)› [Send now]‹Save as draft and send this one comment now› [Save draft]‹Save as draft (Ctrl+Enter); Markdown›",
    ],
    "<p>Why <strong>two</strong>?</p>",
  ]);
  await tab("Write");
  expect([Object.entries({ ...sessionStorage }), field().value]).toEqual([[["pdo.review.wip.r1|src/main.tsx|new|2|fork|tip", "Why **two**?"]], "Why **two**?"]);
  await click("review-editor-save");
  expect([threads(true), toast(), part("review-send-bar", true), part("review-drafts-pill", true), part("review-comments-section", true), { ...drafts()[0], key: "", created_at: hour(drafts()[0].created_at), updated_at: hour(drafts()[0].updated_at) }, { ...sessionStorage }]).toEqual([
    [
      [
        "✎ Draft you main.tsx:R2‹main.tsx:R2› · just now [<pencil>]‹Edit draft› [<trash2>]‹Delete draft›",
        "Why two?",
        "Only in this browser until sent.‹Only in this browser until sent.› [<send> Send to manager]‹Send this comment to the manager (one message)›",
      ],
    ],
    ["Draft saved — kept in this browser until you send it."],
    ["1 draft [main.tsx:R2]‹Why **two**?› starts the manager first‹starts the manager first› [<send> Send all to manager]‹Send every draft to the manager as one message›"],
    ["<pencil-line> 1 draft‹1 draft not sent yet — the bar at the bottom sends them›"],
    ["Comments 1 draft · 0 sent", "[✎ main.tsx :R2‹main.tsx:R2› Why **two**?]‹Why **two**?›"],
    { "key": "", "path": "src/main.tsx", "side": "new", "line": 2, "from": "fork", "to": "tip", "text": "Why **two**?", "created_at": "10:00:00", "updated_at": "10:00:00" },
    {},
  ]);
  await settle(3_600);
  expect(toast()).toEqual(["(no review-toast)"]);
  // Its line opens it again, as its pencil does.
  await plus(2);
  expect([editor(), document.activeElement === field()]).toEqual([
    [
      "Edit draft main.tsx:R2 · destination side‹main.tsx:R2 · destination side› [on Write] [Preview]",
      "{Leave a comment for the manager… Markdown supported.: Why **two**?}",
      "[Cancel]‹Cancel (Esc)› [Send now]‹Save as draft and send this one comment now› [Update draft]‹Save as draft (Ctrl+Enter); Markdown›",
    ],
    true,
  ]);
  await type(field(), "Dropped");
  fireEvent.keyDown(field(), { key: "Escape" });
  await settled();
  await settle(60_000);
  await click("review-comment-edit");
  await type(field(), "Why?");
  fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true });
  await settled();
  expect([threads(), drafts().map((d) => [d.text, hour(d.created_at), hour(d.updated_at)]), { ...sessionStorage }]).toEqual([
    [["✎ Draft you main.tsx:R2 · just now [<pencil>] [<trash2>]", "Why?", "Only in this browser until sent. [<send> Send to manager]"]],
    [["Why?", "10:00:00", "10:01:04"]],
    {},
  ]);
  await click("review-comment-delete");
  expect([threads(), toast(), part("review-send-bar"), localStorage.getItem("pdo.review.drafts.r1"), sent()]).toEqual([[], ["Draft deleted."], ["(no review-send-bar)"], null, []]);
});

it("a line that is gone takes a comment too, on its side; the head of its file counts the drafts", async () => {
  await openReview();
  await plus(2, "old");
  const opened = editor()[0];
  await type(field(), "Why drop it?");
  await press("Save draft");
  await plus(3);
  await type(field(), "And this?");
  await press("Save draft");
  expect([opened, drafts().map((d) => [d.side, d.line, d.text]), look(card().querySelector("[data-testid=review-file-header]")!), rows()]).toEqual([
    "New comment main.tsx:L2 · source side‹main.tsx:L2 · source side› [on Write] [Preview]",
    [["old", 2, "Why drop it?"], ["new", 3, "And this?"]],
    ["[<chevron-down> M src/ main.tsx] ✎ 2 drafts +2 −1 [<copy> Copy path] <square-arrow-out-up-right>", "{Viewed src/main.tsx}Viewed"],
    ["[✎ main.tsx :L2 Why drop it?]", "[✎ main.tsx :R3 And this?]"],
  ]);
});

it("what is half written outlives a reload, on its own line and pair; blank, it is no comment", async () => {
  const page = await openReview();
  await plus(2);
  await type(field(), "Half a th");
  page.unmount();
  await openReview();
  await plus(3);
  expect([field().value, editor().at(-1)]).toEqual(["", "[Cancel]‹Cancel (Esc)› [off Send now]‹Save as draft and send this one comment now› [off Save draft]‹Save as draft (Ctrl+Enter); Markdown›"]);
  await type(field(), "   ");
  expect(editor().at(-1)).toEqual("[Cancel]‹Cancel (Esc)› [off Send now]‹Save as draft and send this one comment now› [off Save draft]‹Save as draft (Ctrl+Enter); Markdown›");
  await tab("Preview");
  expect(part("review-editor-preview-body")).toEqual(["Nothing to preview"]);
  await tab("Write");
  fireEvent.keyDown(field(), { key: "Enter", metaKey: true });
  await settled();
  expect(drafts()).toEqual([]);
  await click("review-editor-cancel");
  expect(editor()).toEqual(["(no review-comment-editor)"]);
  await plus(2);
  expect(field().value).toBe("Half a th");
  // Enter alone, or while an input method writes, stays in the text.
  fireEvent.keyDown(field(), { key: "Enter" });
  fireEvent.keyDown(field(), { key: "Enter", ctrlKey: true, isComposing: true });
  await settled();
  expect([drafts(), field().value]).toEqual([[], "Half a th"]);
});

it("drafts go to the manager as one message, which starts it when none runs; they are then the Run's", async () => {
  keep(draft(1, { side: "old" }), draft(3), draft(2, { path: "docs/guide.md", line: 1, text: "Say **more**.\nPlease." }));
  await openReview();
  expect([part("review-send-bar", true), rows(true), part("review-comments-count"), threads()]).toEqual([
    [
      "3 drafts [main.tsx:L1]‹Draft 1› [main.tsx:R3]‹Draft 3› [guide.md:R1]‹Say **more**.⏎Please.› starts the manager first‹starts the manager first› [<send> Send all to manager]‹Send every draft to the manager as one message›",
    ],
    ["[✎ guide.md :R1‹guide.md:R1› Say **more**.]‹Say **more**.⏎Please.›", "[✎ main.tsx :L1‹main.tsx:L1› Draft 1]‹Draft 1›", "[✎ main.tsx :R3‹main.tsx:R3› Draft 3]‹Draft 3›"],
    ["3 drafts · 0 sent"],
    [
      ["✎ Draft you guide.md:R1 · 30 min ago [<pencil>] [<trash2>]", "Say more.", "Please.", "Only in this browser until sent. [<send> Send to manager]"],
      ["✎ Draft you main.tsx:L1 · 30 min ago [<pencil>] [<trash2>]", "Draft 1", "Only in this browser until sent. [<send> Send to manager]"],
      ["✎ Draft you main.tsx:R3 · 30 min ago [<pencil>] [<trash2>]", "Draft 3", "Only in this browser until sent. [<send> Send to manager]"],
    ],
  ]);
  const slow = later(null);
  review.on(SEND, async (asked: { body: unknown }) => (await slow.answer(), takes({ manager_started: true })(asked)));
  await press("Send all to manager");
  expect([toast(), threads(), part("review-send-bar").at(-1)]).toEqual([
    ["Manager not running — starting it before sending…"],
    [["Sending you guide.md:R1 · starting the manager…", "Say more.", "Please."], ["Sending you main.tsx:L1 · starting the manager…", "Draft 1"], ["Sending you main.tsx:R3 · starting the manager…", "Draft 3"]],
    "3 drafts [main.tsx:L1] [main.tsx:R3] [guide.md:R1] starts the manager first [off Send all to manager]",
  ]);
  slow.release();
  await settled();
  expect([sent(), toast(), threads(true), rows(true), part("review-state-pills", true), part("review-send-bar"), drafts(), part("review-comment-total", true)]).toEqual([
    [
      "POST /runs/r1/review/comments/send {\"comments\":[{\"path\":\"src/main.tsx\",\"side\":\"old\",\"line\":1,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Draft 1\"},{\"path\":\"src/main.tsx\",\"side\":\"new\",\"line\":3,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Draft 3\"},{\"path\":\"docs/guide.md\",\"side\":\"new\",\"line\":1,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Say **more**.\\nPlease.\"}]}",
    ],
    ["3 comments sent as one message — manager started. Open the Manager tab to see it; replies show up inline."],
    [
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› guide.md :R1‹guide.md:R1› · just now <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Say more.",
        "Please.",
        "rc-3 · Fork point → Run tip‹Fork point → Run tip› Awaiting manager reply",
      ],
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :L1‹main.tsx:L1› · just now <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Draft 1",
        "rc-1 · Fork point → Run tip‹Fork point → Run tip› Awaiting manager reply",
      ],
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R3‹main.tsx:R3› · just now <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Draft 3",
        "rc-2 · Fork point → Run tip‹Fork point → Run tip› Awaiting manager reply",
      ],
    ],
    [
      "[guide.md :R1‹guide.md:R1› Say **more**. <message-square>‹awaiting reply›]‹Say **more**.⏎Please.⏎awaiting reply›",
      "[main.tsx :L1‹main.tsx:L1› Draft 1 <message-square>‹awaiting reply›]‹Draft 1⏎awaiting reply›",
      "[main.tsx :R3‹main.tsx:R3› Draft 3 <message-square>‹awaiting reply›]‹Draft 3⏎awaiting reply›",
    ],
    ["[<message-square> 3]‹3 open comments — jump to the next ( c / C )› [<eye>]‹Hide resolved comments›"],
    ["(no review-send-bar)"],
    [],
    ["<message-square>3/3‹3 comments, 3 open on this pair›"],
  ]);
  // A line that has a sent comment takes no other: its answers come under it.
  await plus(3);
  expect([editor(), toast()]).toEqual([["(no review-comment-editor)"], ["This line already has a sent comment. The agent's replies show up under it; add a new comment on another line.", "(error)"]]);
});

it("one draft is sent alone, from its card or as it is written", async () => {
  keep(draft(3), draft(1));
  await openReview("", { run: reviewRun({ has_manager: true }) });
  review.on(SEND, takes());
  fireEvent.click(screen.getAllByTestId("review-comment-send")[0]);
  await settled();
  expect([toast(), threads(), drafts().map((d) => d.key)]).toEqual([
    ["1 comment sent as one message. Open the Manager tab to see it; replies show up inline."],
    [
      ["<chevron-down> <message-square> <user> main.tsx :R1 · just now <lock>", "Draft 1", "rc-1 · Fork point → Run tip Awaiting manager reply"],
      ["✎ Draft you main.tsx:R3 · 30 min ago [<pencil>] [<trash2>]", "Draft 3", "Only in this browser until sent. [<send> Send to manager]"],
    ],
    ["d3"],
  ]);
  await plus(2);
  await type(field(), "Now");
  await click("review-editor-send");
  expect([sent(), toast(), threads(), drafts().map((d) => d.key), editor(), { ...sessionStorage }]).toEqual([
    [
      "POST /runs/r1/review/comments/send {\"comments\":[{\"path\":\"src/main.tsx\",\"side\":\"new\",\"line\":1,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Draft 1\"}]}",
      "POST /runs/r1/review/comments/send {\"comments\":[{\"path\":\"src/main.tsx\",\"side\":\"new\",\"line\":2,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Now\"}]}",
    ],
    ["1 comment sent as one message. Open the Manager tab to see it; replies show up inline."],
    [
      ["<chevron-down> <message-square> <user> main.tsx :R1 · just now <lock>", "Draft 1", "rc-1 · Fork point → Run tip Awaiting manager reply"],
      ["<chevron-down> <message-square> <user> main.tsx :R2 · just now <lock>", "Now", "rc-2 · Fork point → Run tip Awaiting manager reply"],
      ["✎ Draft you main.tsx:R3 · 30 min ago [<pencil>] [<trash2>]", "Draft 3", "Only in this browser until sent. [<send> Send to manager]"],
    ],
    ["d3"],
    ["(no review-comment-editor)"],
    {},
  ]);
});

it("a send that fails keeps the drafts, and says why once", async () => {
  keep(draft(2));
  await openReview("", { run: reviewRun({ has_manager: true }) });
  review.on(SEND, new Status(500, { error: "tmux is gone" }));
  await press("Send all to manager");
  expect([toast(), part("toast-error"), threads(), drafts().length]).toEqual([
    ["Your drafts are kept."],
    ["<circle-alert> Sending review comments failed: tmux is gone [<x> Dismiss]"],
    [["✎ Draft you main.tsx:R2 · 30 min ago [<pencil>] [<trash2>]", "Draft 2", "Only in this browser until sent. [<send> Send to manager]"]],
    1,
  ]);
});

it("each state of a sent comment: who acted last, when, and what one may decide", async () => {
  const reply = (author: string, time: string, over = {}) => ({ author, text: `${author} says`, at: at(time), ...over });
  const states: Record<string, Partial<ReturnType<typeof comment>>> = {
    waiting: {},
    held: { delivery: { state: "blocked", reason: "The agent waits on a permission." } as never },
    "held, no reason": { delivery: { state: "blocked" } as never },
    answered: { replies: [reply("agent", "09:40"), reply("coder", "09:50")] as never },
    proposed: { replies: [reply("manager", "09:40", { proposes_resolution: true }), reply("coder", "09:45")] as never, proposal_pending: true },
    resolved: { status: "resolved", resolved_by: "user", resolved_at: at("09:55"), replies: [reply("agent", "09:40")] as never },
    "resolved, by whom is not known": { status: "resolved" },
    reopened: { replies: [reply("agent", "09:40")] as never, reopened_at: at("09:45"), reopened_by: "user" },
    declined: { replies: [reply("agent", "09:40", { proposes_resolution: true })] as never, reopened_at: at("09:45"), reopened_by: "user", proposal_declined: true },
    "answered since": { replies: [reply("agent", "09:50")] as never, reopened_at: at("09:45"), reopened_by: "user" },
    lost: { delivery: { state: "exited", reason: "The session ended." } as never },
  };
  const said: Record<string, unknown> = {};
  /** The colour down the side of the card, and that of the dot on its line. */
  const colours: Record<string, unknown> = {};
  for (const [name, over] of Object.entries(states)) {
    const page = await openReview("", holding(comment("rc-1", over)));
    const dot = [...document.querySelectorAll("style")].flatMap((el) => /::before\{[^}]*background:var\(--color-st-(\w+)\)/.exec(el.textContent!)?.[1] ?? []);
    colours[name] = `${/--color-st-(\w+)/.exec(within(thread("rc-1")).getByTestId("review-comment-header").style.boxShadow)?.[1]} ${dot.join()}`;
    if (thread("rc-1").dataset.collapsed) {
      said[`${name}, folded`] = look(thread("rc-1"), true);
      await click("review-comment-header");
    }
    said[name] = [...look(thread("rc-1"), true), ...(over.reopened_by && name !== "answered since" ? rows() : rows(true))];
    page.unmount();
  }
  const [sentOn, decide, closed] = ["running running", "await await", "done done"];
  expect(colours).toEqual({ ...Object.fromEntries(Object.keys(states).map((name) => [name, sentOn])), proposed: decide, resolved: closed, "resolved, by whom is not known": closed });
  expect(said).toEqual({
    "waiting": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› Awaiting manager reply",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square>‹awaiting reply›]‹Remark rc-1⏎awaiting reply›",
    ],
    "held": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<circle-pause> The agent waits on a permission. Open the Run",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-pause> Held for you‹The agent waits on a permission.›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square>‹held: the manager's agent waits for you›]‹Remark rc-1⏎held: the manager's agent waits for you›",
    ],
    "held, no reason": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<circle-pause> The manager is waiting for you. Open the Run",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-pause> Held for you",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square>‹held: the manager's agent waits for you›]‹Remark rc-1⏎held: the manager's agent waits for you›",
    ],
    "answered": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago ‹New reply›",
      "agent says",
      "<cpu>‹coder›",
      "coder‹node coder› 10 min ago ‹New reply›",
      "coder says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <cpu> 10 min ago‹Replied by coder› [<check> Resolve]‹Resolve this comment yourself›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square> <cpu>‹replied by coder›]‹Remark rc-1⏎replied by coder›",
    ],
    "proposed": [
      "<chevron-down> <hourglass>‹Resolution proposed by manager› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago <hourglass>‹Proposes to resolve›",
      "manager says",
      "<cpu>‹coder›",
      "coder‹node coder› 15 min ago",
      "coder says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <hourglass> <bot> 20 min ago‹Resolution proposed by manager› [<check> Resolve]‹Confirm: mark rc-1 resolved (you keep Reopen)› [<undo2> Reopen]‹Decline the proposal, keep the comment open for the agent›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <hourglass> <bot>‹resolution proposed by manager›]‹Remark rc-1⏎resolution proposed by manager›",
    ],
    "resolved, folded": ["<chevron-right> <circle-check>‹Resolved by you› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago “Remark rc-1” <message-square> 1‹1 reply› <user> <check>‹Resolved by you›"],
    "resolved": [
      "<chevron-down> <circle-check>‹Resolved by you› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <user> <check>‹Resolved by you›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago",
      "agent says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-check> <user> 5 min ago‹Resolved by you› [<undo2> Reopen]‹Reopen this comment›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <circle-check> <user>‹resolved by you›]‹Remark rc-1⏎resolved by you› (dim)",
    ],
    "resolved, by whom is not known, folded": ["<chevron-right> <circle-check>‹Resolved by you› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago “Remark rc-1” <user> <check>‹Resolved by you›"],
    "resolved, by whom is not known": [
      "<chevron-down> <circle-check>‹Resolved by you› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <user> <check>‹Resolved by you›",
      "Remark rc-1",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-check> <user> 30 min ago‹Resolved by you› [<undo2> Reopen]‹Reopen this comment›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <circle-check> <user>‹resolved by you›]‹Remark rc-1⏎resolved by you› (dim)",
    ],
    "reopened": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago",
      "agent says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <undo2> <user> 15 min ago‹Reopened by you› [<check> Resolve]‹Resolve this comment yourself›",
      "[main.tsx :R2 Remark rc-1 <message-square> <user>]",
    ],
    "declined": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago <hourglass>‹Proposes to resolve›",
      "agent says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <undo2> <user> 15 min ago‹Proposal declined by you — open for the agent› [<check> Resolve]‹Resolve this comment yourself›",
      "[main.tsx :R2 Remark rc-1 <message-square> <user>]",
    ],
    "answered since": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "10 min ago",
      "agent says",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <bot> 10 min ago‹Replied by manager› [<check> Resolve]‹Resolve this comment yourself›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square> <bot>‹replied by manager›]‹Remark rc-1⏎replied by manager›",
    ],
    "lost": [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<circle-alert> The session ended. Open the Run [<rotate-cw> Send again]‹Hand this comment to a new manager, as written›",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-alert> Manager exited‹The session ended.›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square>‹the manager exited before answering›]‹Remark rc-1⏎the manager exited before answering›",
    ],
  });
});

const DECIDE = (verb: string) => `POST /runs/*/review/comments/*/${verb}`;
/** The daemon decides on `rc-1`: the comment becomes `over`. */
const decides = (over: object, changed = true) => () => {
  const now = { ...review.state.run.review_comments![0], ...over } as ReturnType<typeof comment>;
  review.state.run = { ...review.state.run, review_comments: [now, ...review.state.run.review_comments!.slice(1)] };
  return { comment: now, changed };
};
const answered = (over = {}) => comment("rc-1", { replies: [{ author: "agent", text: "Done", at: at("09:40") }] as never, ...over });
const status = () => look(thread("rc-1")).at(-1);

it("a comment is resolved, opened again, a proposal declined: each once, and the page says what came of it", async () => {
  await openReview("", holding(answered()));
  const slow = later(null);
  const resolved = { status: "resolved", resolved_by: "user", resolved_at: at("10:00"), proposal_pending: false };
  review.on(DECIDE("resolve"), async () => (await slow.answer(), decides(resolved)()));
  await inThread("rc-1", "Resolve");
  const during = [status(), toast()];
  await inThread("rc-1", /Resolve/);
  slow.release();
  await settled();
  expect([during, sent(), toast(), look(thread("rc-1")), rows(true), part("review-state-pills", true), part("review-comment-total", true)]).toEqual([
    ["rc-1 · Fork point → Run tip <bot> 20 min ago [off <check> Resolve]", ["(no review-toast)"]],
    ["POST /runs/r1/review/comments/rc-1/resolve {}"],
    ["rc-1 resolved — collapsed; Reopen stays in its footer."],
    ["<chevron-right> <circle-check> <user> main.tsx :R2 · 30 min ago “Remark rc-1” <message-square> 1 <user> <check>"],
    ["[main.tsx :R2‹main.tsx:R2› Remark rc-1 <circle-check> <user>‹resolved by you›]‹Remark rc-1⏎resolved by you› (dim)"],
    ["<circle-check> 1‹1 resolved (skipped by c / C)› [<eye>]‹Hide resolved comments›"],
    ["<message-square>0/1‹1 comment, 0 open on this pair›"],
  ]);
  await click("review-comment-header");
  review.on(DECIDE("reopen"), decides({ status: "sent", resolved_by: undefined, resolved_at: undefined, reopened_at: at("10:00"), reopened_by: "user" }));
  await inThread("rc-1", "Reopen");
  expect([toast(), look(thread("rc-1"))]).toEqual([
    ["rc-1 reopened — back to open, the agent sees it in pdo review list."],
    ["<chevron-down> <message-square> <user> main.tsx :R2 · 30 min ago <lock>", "Remark rc-1", "<bot>", "20 min ago", "Done", "rc-1 · Fork point → Run tip <undo2> <user> just now [<check> Resolve]"],
  ]);

  // Declined: it stays open for who proposed it.
  review.state.run = reviewRun({ review_comments: [answered({ proposal_pending: true, replies: [{ author: "coder", text: "Fixed", at: at("09:40"), proposes_resolution: true }] })] });
  await review.emit({ type: "resync" });
  await settled();
  const proposed = look(thread("rc-1"), true);
  review.on(DECIDE("reopen"), decides({ proposal_pending: false, proposal_declined: true, reopened_at: at("10:00"), reopened_by: "user" }));
  await inThread("rc-1", "Reopen");
  expect([proposed, toast(), look(thread("rc-1"))]).toEqual([
    [
      "<chevron-down> <hourglass>‹Resolution proposed by coder› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<cpu>‹coder›",
      "coder‹node coder› 20 min ago <hourglass>‹Proposes to resolve›",
      "Fixed",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <hourglass> <cpu> 20 min ago‹Resolution proposed by coder› [<check> Resolve]‹Confirm: mark rc-1 resolved (you keep Reopen)› [<undo2> Reopen]‹Decline the proposal, keep the comment open for the agent›",
    ],
    ["rc-1: proposal declined — the comment stays open for coder."],
    ["<chevron-down> <message-square> <user> main.tsx :R2 · 30 min ago <lock>", "Remark rc-1", "<cpu>", "coder 20 min ago <hourglass>", "Fixed", "rc-1 · Fork point → Run tip <undo2> <user> just now [<check> Resolve]"],
  ]);
  // Decided elsewhere meanwhile, then a daemon that breaks.
  review.on(DECIDE("resolve"), decides({ ...resolved, resolved_at: at("10:01") }, false));
  await inThread("rc-1", "Resolve");
  const elsewhere = toast();
  await click("review-comment-header");
  review.on(DECIDE("reopen"), decides({ status: "sent" }, false));
  await inThread("rc-1", "Reopen");
  const open = toast();
  review.on(DECIDE("resolve"), new Status(500, { error: "disk" }));
  await inThread("rc-1", "Resolve");
  expect([elsewhere, open, toast(), part("toast-error"), status()]).toEqual([
    ["rc-1 was already resolved."],
    ["rc-1 was already open."],
    ["rc-1 was already open."],
    ["<circle-alert> Resolving review comment failed: disk [<x> Dismiss]"],
    "rc-1 · Fork point → Run tip <undo2> <user> just now [<check> Resolve]",
  ]);
  // A proposal confirmed.
  review.state.run = reviewRun({ review_comments: [answered({ proposal_pending: true, replies: [{ author: "coder", text: "Fixed", at: at("09:40"), proposes_resolution: true }] })] });
  await review.emit({ type: "resync" });
  await settled();
  const asked = sent().length;
  review.on(DECIDE("resolve"), decides(resolved));
  await inThread("rc-1", /Resolve/);
  expect([sent().slice(asked), look(thread("rc-1"))]).toEqual([
    ["POST /runs/r1/review/comments/rc-1/resolve {}"],
    ["<chevron-right> <circle-check> <user> main.tsx :R2 · 30 min ago “Remark rc-1” <message-square> 1 <user> <check>"],
  ]);
});

it("who may not send, resolve or reopen reads why on each button, and nothing leaves", async () => {
  keep(draft(3));
  await openReview("", { ...holding(answered(), comment("rc-2", { line: 1, status: "resolved", resolved_by: "user", resolved_at: at("09:50") })), denied: { create: "Only the team comments.", resolve: "Only its author resolves.", reopen: "Only its author reopens." } });
  fireEvent.click(within(thread("rc-2")).getByTestId("review-comment-header"));
  await settled();
  const greyed = () => [...document.querySelectorAll<HTMLElement>("button[aria-disabled=true]")].map((el) => look(el)[0]);
  expect(greyed()).toEqual(["[off <undo2> Reopen]", "[off <check> Resolve]", "[off <send> Send to manager]", "[off <send> Send all to manager]"]);
  const said = [];
  for (const el of [...document.querySelectorAll<HTMLElement>("button[aria-disabled=true]")]) {
    fireEvent.click(el);
    said.push(await hint(el));
  }
  await settled();
  // One question holds the send on this Run and what may be decided of each comment.
  expect(review.asked(/authorize/)).toEqual([
    "POST /authorize {\"operations\":[{\"resource\":\"review_comment\",\"verb\":\"create\",\"target\":\"r1\"}]}",
    "POST /authorize {\"operations\":[{\"resource\":\"repository\",\"verb\":\"read\"},{\"resource\":\"run\",\"verb\":\"create\",\"projects\":[]}]}",
    "POST /authorize {\"operations\":[{\"resource\":\"review_comment\",\"verb\":\"create\",\"target\":\"r1\"},{\"resource\":\"review_comment\",\"verb\":{\"action\":\"resolve\"},\"target\":\"r1/rc-1\"},{\"resource\":\"review_comment\",\"verb\":{\"action\":\"reopen\"},\"target\":\"r1/rc-1\"},{\"resource\":\"review_comment\",\"verb\":{\"action\":\"resolve\"},\"target\":\"r1/rc-2\"},{\"resource\":\"review_comment\",\"verb\":{\"action\":\"reopen\"},\"target\":\"r1/rc-2\"}]}",
  ]);
  expect([said, sent(), drafts().length]).toEqual([
    [["Reopen this commentOnly its author reopens."], ["Resolve this comment yourselfOnly its author resolves."], ["Send to managerOnly the team comments."], ["Send all to managerOnly the team comments."]],
    [],
    1,
  ]);
  await plus(2);
  expect([editor()]).toEqual([["(no review-comment-editor)"]]);
  // As it is written, and on a proposal: the same.
  keep();
  await openReview("", { ...holding(answered({ proposal_pending: true })), denied: { create: "Only the team comments.", resolve: "Only its author resolves.", reopen: "Only its author reopens." } });
  const buttons: unknown[] = [part("review-state-pills", true)];
  await plus(3);
  for (const el of [...document.querySelectorAll<HTMLElement>("button[aria-disabled=true]")]) {
    fireEvent.click(el);
    buttons.push([look(el)[0], await hint(el)]);
  }
  expect([buttons, sent()]).toEqual([
    [
      ["[<hourglass> 1]‹1 resolution proposed — your call› [<eye>]‹Hide resolved comments›"],
      ["[off <check> Resolve]", ["Confirm: mark rc-1 resolved (you keep Reopen)Only its author resolves."]],
      ["[off <undo2> Reopen]", ["Decline the proposal, keep the comment open for the agentOnly its author reopens."]],
      ["[off Send now]", ["Send nowOnly the team comments."]],
    ],
    [],
  ]);
});

it("an answer is new until it was in view a moment, or pointed at; one that lands lights its thread", async () => {
  const two = (n: number) => answered({ replies: ["First", "Second", "Third"].slice(0, n).map((text, i) => ({ author: "agent", text, at: at(`09:4${i}`) })) });
  localStorage.setItem("pdo.review.seen.r1", JSON.stringify({ "rc-1": 1 }));
  await openReview("", holding(two(2), comment("rc-2", { line: 3, replies: [{ author: "agent", text: "Yes", at: at("09:41") }] as never })));
  const fresh = () => [part("review-unread-pill", true), screen.queryAllByTestId("review-comment").map((el) => el.dataset.unread ?? "0"), screen.queryAllByTestId("review-reply-unread").length, localStorage.getItem("pdo.review.seen.r1")];
  // Opening the page counts them as seen for the other tabs; this one still points at them.
  expect([fresh(), look(thread("rc-1"), true)]).toEqual([
    [["[<bell> 2]‹2 comments with an unread reply — jump to the first›"], ["1", "1"], 2, "{\"rc-1\":2,\"rc-2\":1}"],
    [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹manager›",
      "20 min ago",
      "First",
      "<bot>‹manager›",
      "19 min ago ‹New reply›",
      "Second",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <bot> 19 min ago‹Replied by manager› [<check> Resolve]‹Resolve this comment yourself›",
    ],
  ]);
  eyes.see(thread("rc-1"));
  await settle(1_000);
  eyes.see(thread("rc-1"), false);
  await settle(5_000);
  const passed = fresh();
  eyes.see(thread("rc-1"));
  await settle(1_500);
  expect([passed, fresh()]).toEqual([
    [["[<bell> 2]‹2 comments with an unread reply — jump to the first›"], ["1", "1"], 2, "{\"rc-1\":2,\"rc-2\":1}"],
    [["[<bell> 1]‹1 comment with an unread reply — jump to the first›"], ["0", "1"], 1, "{\"rc-1\":2,\"rc-2\":1}"],
  ]);
  fireEvent.mouseEnter(thread("rc-2"));
  await settled();
  expect(fresh()).toEqual([["(no review-unread-pill)"], ["0", "0"], 0, "{\"rc-1\":2,\"rc-2\":1}"]);

  const lit = () => screen.getAllByTestId("review-comment").map((el) => el.classList.contains("pdo-review-flash"));
  review.state.run = { ...review.state.run, review_comments: [two(3), ...review.state.run.review_comments!.slice(1)] };
  await review.emit({ type: "event", event: { run_id: "r1", kind: "review_replied" } });
  await settled();
  const landed = [fresh(), lit()];
  await settle(2_400);
  expect([landed, lit()]).toEqual([[[["[<bell> 1]‹1 comment with an unread reply — jump to the first›"], ["1", "0"], 1, "{\"rc-1\":2,\"rc-2\":1}"], [true, false]], [false, false]]);
  // The pill leads to it, and reads it.
  const seenAt: unknown[] = [];
  Element.prototype.scrollIntoView = function (this: Element, how) { seenAt.push([this.getAttribute("data-line"), how]); };
  await click("review-unread-pill");
  expect([seenAt, fresh()]).toEqual([[["2", { behavior: "smooth", block: "center" }]], [["(no review-unread-pill)"], ["0", "0"], 0, "{\"rc-1\":3,\"rc-2\":1}"]]);
});

it("the first answer of all lights its thread too; what the agent resolved itself waits for nobody", async () => {
  const said = [{ author: "agent", text: "Yes", at: at("09:41") }] as never;
  await openReview("", holding(comment("rc-1", { line: 2 }), comment("rc-2", { line: 3, status: "resolved", resolved_by: "agent", resolved_at: at("09:50"), replies: said })));
  expect(part("review-unread-pill")).toEqual(["(no review-unread-pill)"]);
  review.state.run = { ...review.state.run, review_comments: [comment("rc-1", { line: 2, replies: said }), ...review.state.run.review_comments!.slice(1)] };
  await review.emit({ type: "event", event: { run_id: "r1", kind: "review_replied" } });
  await settled();
  expect([part("review-unread-pill"), screen.getAllByTestId("review-comment").map((el) => el.classList.contains("pdo-review-flash"))]).toEqual([["[<bell> 1]"], [true, false]]);
});

it("several drafts and several proposals are counted as several, one file as one", async () => {
  const lost = (key: string, line: number) => ({ key, path: "src/main.tsx", side: "new", line, from: "fork", to: "tip", text: key, created_at: at("09:00"), updated_at: at("09:00") });
  localStorage.setItem("pdo.review.drafts.r1", JSON.stringify([lost("d1", 40), lost("d2", 41)]));
  const asks = { proposal_pending: true, replies: [{ author: "agent", text: "Done?", at: at("09:41"), proposes_resolution: true }] as never };
  await openReview("", { ...holding(comment("rc-1", asks), comment("rc-2", { ...asks, line: 3 })), diffs: { "*": diffOf([changed("src/main.tsx")]) } });
  expect([part("review-stats"), part("review-orphan-drafts")[0], part("review-drafts-pill", true), part("review-needs-you", true)]).toEqual([
    ["<file-diff> 1 file +2 −1"],
    "✎ 2 drafts on a line that changed line changed",
    ["<pencil-line> 2 drafts‹2 drafts not sent yet — the bar at the bottom sends them›"],
    ["<hourglass>2‹2 need your decision›"],
  ]);
  // The states are counted once no draft is left.
  localStorage.clear();
  await openReview("", holding(comment("rc-1", asks), comment("rc-2", { ...asks, line: 3 })));
  expect(screen.getByTestId("review-proposed-pill").title).toBe("2 resolutions proposed — your call");
});

it("a draft belongs to the two refs it was written on: another destination leaves it out", async () => {
  localStorage.setItem("pdo.review.drafts.r1", JSON.stringify([{ key: "d1", path: "src/main.tsx", side: "new", line: 2, from: "fork", to: "tip", text: "Hm", created_at: at("09:00"), updated_at: at("09:00") }]));
  const worktree = { id: "worktree", kind: "worktree" as const, label: "Working tree", git_ref: "pdo/run-r1", sha: null };
  await openReview("", { refs: { "": { ...REFS, refs: [...REFS.refs, worktree] } } });
  const drawn = () => [part("review-drafts-pill"), screen.queryAllByTestId("review-comment").length];
  const here = drawn();
  await click("review-to");
  await click("review-ref-option-worktree");
  await settled();
  const elsewhere = drawn();
  expect([here, elsewhere]).toEqual([[["<pencil-line> 1 draft"], 1], [["(no review-drafts-pill)"], 0]]);
});

it("resolved threads fold, and hide with the eye; a fold is the reader's until the comment changes", async () => {
  const resolved = (id: string, line: number) => comment(id, { line, status: "resolved", resolved_by: "agent", resolved_at: at("09:50"), text: "A long remark that says far more than the forty-four letters of a folded line\nand more", replies: [{ author: "agent", text: "ok", at: at("09:40") }, { author: "coder", text: "ok", at: at("09:41") }] as never });
  await openReview("", holding(resolved("rc-1", 2), comment("rc-2", { line: 3 })));
  expect([threads(true), part("review-state-pills", true)]).toEqual([
    [
      [
        "<chevron-right> <circle-check>‹Resolved by manager› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago “A long remark that says far more than the fo…” <message-square> 2‹2 replies› <bot> <check>‹Resolved by manager›",
      ],
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R3‹main.tsx:R3› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Remark rc-2",
        "rc-2 · Fork point → Run tip‹Fork point → Run tip› Awaiting manager reply",
      ],
    ],
    ["[<message-square> 1]‹1 open comment — jump to the next ( c / C )› <circle-check> 1‹1 resolved (skipped by c / C)› [<eye>]‹Hide resolved comments›"],
  ]);
  const header = (id: string) => within(thread(id)).getByTestId("review-comment-header");
  await key({ key: "Enter" }, header("rc-1"));
  await key({ key: " " }, header("rc-2"));
  await key({ key: "x" }, header("rc-2"));
  expect(threads().map((t) => t.length)).toEqual([10, 1]);
  await click("review-toggle-resolved");
  expect([threads(), part("review-state-pills", true), localStorage.getItem("pdo.review.showResolved")]).toEqual([
    [["<chevron-right> <message-square> <user> main.tsx :R3 · 30 min ago “Remark rc-2” <lock>"]],
    ["[<message-square> 1]‹1 open comment — jump to the next ( c / C )› <circle-check> 1‹1 resolved (skipped by c / C)› [on <eye-off>]‹Show resolved comments›"],
    "false",
  ]);
  await openReview("", holding(resolved("rc-1", 2), comment("rc-2", { line: 3 })));
  expect(screen.getAllByTestId("review-comment")).toHaveLength(1);
  await click("review-toggle-resolved");
  expect([screen.getAllByTestId("review-comment").length, localStorage.getItem("pdo.review.showResolved")]).toEqual([2, "true"]);
});

/** A thread, but the pair it names. */
const unpaired = (lines: string[]) => lines.map((l) => l.replace(/ · Fork point → Run tip(‹[^›]*›)?/, "").replace(/‹Written at [^›]*›/, ""));
it("on another pair a comment follows its line, or is kept apart when the line changed (#752)", async () => {
  const written = { from_ref: "node:coder:1:before", to_ref: "node:coder:1:after", from_sha: sha("a"), to_sha: sha("b") };
  const held = {
    ...holding(
      comment("rc-1", { ...written, line: 1 }),
      comment("rc-2", { ...written, line: 9, excerpt: "  8 | before\n> 9 | the line\n not a line\n 10 |after", replies: [{ author: "agent", text: "Done", at: at("09:40") }] as never }),
      comment("rc-3", { ...written, line: 1, side: "old", excerpt: "" }),
      comment("rc-4", { ...written, path: "gone.ts" }),
      comment("rc-5", { line: 2 }),
    ),
    mapped: { "rc-1": { outdated: false, mapped_line: 3, moved: true }, "rc-2": { outdated: true }, "rc-3": { outdated: true }, "rc-4": { outdated: false, mapped_line: 1 }, "rc-5": { outdated: false, mapped_line: 2 } },
  };
  await openReview("", held);
  expect([part("review-remap-note"), reads()]).toEqual([["1 comment moved · 2 outdated"], ["GET /runs/r1/diff/structured", "GET /runs/r1/review/comments?from=fork&to=tip"]]);
  // Kept apart, a comment is not on its old line too, though this line is there.
  expect(document.querySelectorAll("[data-comment-id=rc-3]").length).toBe(1);
  await settle(5_000);
  expect([part("review-remap-note"), threads(true).map(unpaired), part("review-outdated-group", true)[0], rows(true), part("review-file-outdated", true), part("review-file-row-outdated", true)]).toEqual([
    ["(no review-remap-note)"],
    [
      [
        "<chevron-right> <history>‹Outdated — the line changed since this comment was written› <message-square>‹Sent · open› <user>‹you› L1 on Coder · iter 1 · before · aaaaaaa‹Written on Coder · iter 1 · before · aaaaaaa, at main.tsx:L1› · 30 min ago “Remark rc-3” <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      ],
      [
        "<chevron-right> <history>‹Outdated — the line changed since this comment was written› <message-square>‹Sent · open› <user>‹you› R9 on Coder · iter 1 · after · bbbbbbb‹Written on Coder · iter 1 · after · bbbbbbb, at main.tsx:R9› · 30 min ago “Remark rc-2” <message-square> 1‹1 reply› <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      ],
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Remark rc-5",
        "rc-5 Awaiting manager reply",
      ],
      [
        "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R3‹main.tsx:R3› <corner-down-right> from R1 · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
        "Remark rc-1",
        "rc-1 Awaiting manager reply",
      ],
    ],
    "<history> 2 outdated comments what is this?‹Its line changed between the destination it was written on and this one. Still answerable, still resolvable.›",
    [
      "[main.tsx :L1‹main.tsx:L1› Remark rc-3 <message-square>‹awaiting reply›]‹Remark rc-3⏎awaiting reply›",
      "[main.tsx :R2‹main.tsx:R2› Remark rc-5 <message-square>‹awaiting reply›]‹Remark rc-5⏎awaiting reply›",
      "[main.tsx :R3‹main.tsx:R3› Remark rc-1 <message-square>‹awaiting reply›]‹Remark rc-1⏎awaiting reply›",
      "[main.tsx :R9‹main.tsx:R9› Remark rc-2 <message-square> <bot>‹replied by manager›]‹Remark rc-2⏎replied by manager›",
      "[gone.ts :R2‹gone.ts:R2› at Coder · iter 1 · before → Coder · iter 1 · after <message-square>‹awaiting reply›]‹Remark rc-4⏎(at Coder · iter 1 · before → Coder · iter 1 · after)› (dim)",
    ],
    ["<history> 2‹2 outdated comments — the line changed on this destination›"],
    ["<history>‹2 outdated — the line changed on this destination›"],
  ]);
  for (const id of ["rc-2", "rc-3"]) {
    fireEvent.click(within(thread(id)).getByTestId("review-comment-header"));
    await settled();
  }
  expect([unpaired(look(thread("rc-2"), true)), screen.getAllByTestId("review-original-line").map((el) => el.dataset.marked), unpaired(look(thread("rc-3")))]).toEqual([
    [
      "<chevron-down> <history>‹Outdated — the line changed since this comment was written› <message-square>‹Sent · open› <user>‹you› R9 on Coder · iter 1 · after · bbbbbbb‹Written on Coder · iter 1 · after · bbbbbbb, at main.tsx:R9› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "<history>Original hunk · Coder · iter 1 · after · bbbbbbb · this is what the comment was written against",
      "8 before",
      "9 the line",
      "10 after",
      "Remark rc-2",
      "<bot>‹manager›",
      "20 min ago ‹New reply›",
      "Done",
      "rc-2 <history> line changed‹The line this comment points at changed on the displayed destination› <bot> 20 min ago‹Replied by manager› [<check> Resolve]‹Resolve this comment yourself›",
    ],
    [undefined, "true", undefined],
    [
      "<chevron-down> <history> <message-square> <user> L1 on Coder · iter 1 · before · aaaaaaa · 30 min ago <lock>",
      "<history>Original hunk · Coder · iter 1 · before · aaaaaaa · this is what the comment was written against",
      "No excerpt was stored with this comment.",
      "Remark rc-3",
      "rc-3 <history> line changed Awaiting manager reply",
    ],
  ]);
  expect(part("review-toggle-outdated", true)).toEqual(["[on <history> Show outdated]‹Hide outdated comments (they stay counted)›"]);
  await click("review-toggle-outdated");
  expect([part("review-toggle-outdated", true), part("review-outdated-group"), threads().length, localStorage.getItem("pdo.review.showOutdated")]).toEqual([
    ["[<history> Show outdated]‹Show outdated comments›"],
    ["<history> 2 outdated comments what is this?"],
    2,
    "false",
  ]);
});

it("one comment alone whose line changed is kept apart, and told on its file, just as well", async () => {
  await openReview("", {
    ...holding(comment("rc-1", { from_ref: "node:coder:1:before", to_ref: "node:coder:1:after", from_sha: sha("a"), to_sha: sha("b"), line: 9 })),
    mapped: { "rc-1": { outdated: true } },
  });
  expect([part("review-outdated-group")[0], part("review-file-outdated", true), part("review-file-row-outdated", true)]).toEqual([
    "<history> 1 outdated comment what is this?",
    ["<history> 1‹1 outdated comment — the line changed on this destination›"],
    ["<history>‹1 outdated — the line changed on this destination›"],
  ]);
});

it("a draft whose line left the diff stays above the file, to be changed, sent or dropped", async () => {
  keep(draft(40), draft(2));
  await openReview("", { run: reviewRun({ has_manager: true }) });
  expect(part("review-orphan-drafts", true)).toEqual([
    "✎ 1 draft on a line that changed line changed‹Drafts are never re-mapped: the line this draft was written under is no longer in the diff. Edit, send or delete it.›",
    "✎ Draft you main.tsx:R40‹main.tsx:R40› · 30 min ago [<pencil>]‹Edit draft› [<trash2>]‹Delete draft›",
    "Draft 40",
    "Only in this browser until sent.‹Only in this browser until sent.› [<send> Send to manager]‹Send this comment to the manager (one message)›",
  ]);
  // Chosen in the list, it leads to its file: it has no line to go to.
  const went: unknown[] = [];
  screen.getByTestId("review-main").scrollTo = ((to: ScrollToOptions) => went.push(to)) as never;
  fireEvent.click(screen.getAllByTestId("review-comment-row").find((el) => el.textContent!.includes("Draft 40"))!);
  await settle(400);
  expect(went).toEqual([{ top: 0, behavior: "smooth" }]);
  const orphan = () => within(screen.getByTestId("review-orphan-drafts"));
  fireEvent.click(orphan().getByTestId("review-comment-edit"));
  await settled();
  await type(field(), "Changed");
  await click("review-editor-save");
  expect([part("review-orphan-drafts"), drafts().map((d) => d.text)]).toEqual([
    ["✎ 1 draft on a line that changed line changed", "✎ Draft you main.tsx:R40 · just now [<pencil>] [<trash2>]", "Changed", "Only in this browser until sent. [<send> Send to manager]"],
    ["Changed", "Draft 2"],
  ]);
  fireEvent.click(orphan().getByTestId("review-comment-edit"));
  await settled();
  await click("review-editor-cancel");
  review.on(SEND, takes());
  fireEvent.click(orphan().getByTestId("review-comment-send"));
  await settled();
  expect([part("review-orphan-drafts"), drafts().map((d) => d.text), sent()]).toEqual([
    ["(no review-orphan-drafts)"],
    ["Draft 2"],
    ["POST /runs/r1/review/comments/send {\"comments\":[{\"path\":\"src/main.tsx\",\"side\":\"new\",\"line\":40,\"from\":\"fork\",\"to\":\"tip\",\"text\":\"Changed\"}]}"],
  ]);
});

it("comments of other pairs are listed apart; a click shows their pair, then their line", async () => {
  const went: unknown[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { went.push(`${this.closest<HTMLElement>("[data-path]")!.dataset.path}:${this.getAttribute("data-line")}`); };
  keep(draft(1, { from: "tip", to: "live:critic" }));
  await openReview("", { ...holding(comment("rc-1"), comment("rc-2", { line: 3, from_ref: "node:coder:1:before", to_ref: "node:coder:1:after" }), comment("rc-3", { from_ref: "lost", to_ref: "tip", proposal_pending: true, replies: [{ author: "agent", text: "x", at: at("09:41"), proposes_resolution: true }] as never })) });
  expect([rows(true), part("review-comments-count", true)]).toEqual([
    [
      "[main.tsx :R2‹main.tsx:R2› Remark rc-1 <message-square>‹awaiting reply›]‹Remark rc-1⏎awaiting reply›",
      "[✎ main.tsx :R1‹main.tsx:R1› at Run tip → Critic · iter 1 · live]‹Draft 1⏎(at Run tip → Critic · iter 1 · live)› (dim)",
      "[main.tsx :R3‹main.tsx:R3› at Coder · iter 1 · before → Coder · iter 1 · after <message-square>‹awaiting reply›]‹Remark rc-2⏎(at Coder · iter 1 · before → Coder · iter 1 · after)› (dim)",
      "[main.tsx :R2‹main.tsx:R2› at lost → Run tip <hourglass> <bot>‹resolution proposed by manager›]‹Remark rc-3⏎(at lost → Run tip)› (dim)",
    ],
    ["0 drafts · 1 sent"],
  ]);
  fireEvent.click(screen.getAllByTestId("review-comment-row")[0]);
  await settled();
  fireEvent.click(screen.getAllByTestId("review-comment-row").find((el) => el.textContent!.includes("Coder"))!);
  await settled();
  await settled();
  expect([went, location.pathname + location.search, rows()]).toEqual([
    ["src/main.tsx:2", "src/main.tsx:3"],
    "/runs/r1/review?from=node%3Acoder%3A1%3Abefore&to=node%3Acoder%3A1%3Aafter",
    [
      "[main.tsx :R3 Remark rc-2 <message-square>]",
      "[✎ main.tsx :R1 at Run tip → Critic · iter 1 · live] (dim)",
      "[main.tsx :R2 at Fork point → Run tip <message-square>] (dim)",
      "[main.tsx :R2 at lost → Run tip <hourglass> <bot>] (dim)",
    ],
  ]);
  fireEvent.click(screen.getAllByTestId("review-comment-row").find((el) => el.textContent!.includes("live"))!);
  await settled();
  await settled();
  expect([went, location.search]).toEqual([["src/main.tsx:2", "src/main.tsx:3", "src/main.tsx:1"], "?from=tip&to=live%3Acritic"]);
  // Each pair is asked where the comments are on it.
  expect(review.asked(/comments/)).toEqual([
    "GET /runs/r1/review/comments?from=fork&to=tip",
    "GET /runs/r1/review/comments?from=node:coder:1:before&to=node:coder:1:after",
    "GET /runs/r1/review/comments?from=tip&to=live:critic",
  ]);
});

it("c and C go round the open comments, a resolved one apart; a folded file opens for them", async () => {
  const went: unknown[] = [];
  Element.prototype.scrollIntoView = function (this: Element) { went.push(`${this.closest<HTMLElement>("[data-path]")!.dataset.path}:${this.getAttribute("data-line")}`); };
  await openReview("");
  await key({ key: "c" }, document.body);
  expect(went).toEqual([]);
  keep(draft(1, { path: "docs/guide.md" }));
  await openReview("", holding(comment("rc-1", { line: 3 }), comment("rc-2", { line: 1, status: "resolved", resolved_at: at("09:50") })));
  fireEvent.click(within(card()).getByTestId("review-file-toggle"));
  await settled();
  for (const k of ["c", "c", "c", "C", "C"]) {
    await key({ key: k }, document.body);
    await settle(400);
  }
  expect([went, card().dataset.collapsed]).toEqual([["docs/guide.md:1", "src/main.tsx:3", "docs/guide.md:1", "src/main.tsx:3", "docs/guide.md:1"], "false"]);
});

it("comments a manager left unanswered are handed to a new one, all at once (CORE-239)", async () => {
  const lost = { delivery: { state: "exited", reason: "The session ended." } as never };
  await openReview("", { run: reviewRun({ has_manager: false, review_comments: [comment("rc-1", lost), comment("rc-2", { line: 3 }), comment("rc-3", { line: 1, status: "resolved" }), answered({ id: "rc-4", path: "docs/guide.md", line: 1 })] }) });
  expect([look(thread("rc-1"), true), look(thread("rc-2"), true), look(thread("rc-4"))]).toEqual([
    [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<circle-alert> The session ended. Open the Run [<rotate-cw> Send again]‹Hand the 2 unanswered comments to a new manager, as written›",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <circle-alert> Manager exited‹The session ended.›",
    ],
    [
      "<chevron-down> <message-square>‹Sent · open› <user>‹you› main.tsx :R3‹main.tsx:R3› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-2",
      "<circle-alert> The manager exited before answering. Open the Run [<rotate-cw> Send again]‹Hand the 2 unanswered comments to a new manager, as written›",
      "rc-2 · Fork point → Run tip‹Fork point → Run tip› <circle-alert> Manager exited",
    ],
    ["<chevron-down> <message-square> <user> guide.md :R1 · 30 min ago <lock>", "Remark rc-1", "<bot>", "20 min ago", "Done", "rc-4 · Fork point → Run tip <bot> 20 min ago [<check> Resolve]"],
  ]);
  expect(within(thread("rc-1")).getByRole("link", { name: "Open the Run" })).toHaveAttribute("href", "/#/runs/r1");
  expect(["rc-1", "rc-3"].map((id) => within(thread(id)).getByTestId("review-comment-header").getAttribute("aria-expanded"))).toEqual(["true", "false"]);
  const slow = later({ resent: ["rc-1", "rc-2"], manager_started: true });
  review.on("POST /runs/*/review/comments/resend", slow.answer);
  await inThread("rc-1", "Send again");
  const during = [look(thread("rc-1")).at(-2), screen.getAllByTestId("review-comment-resend").map((el) => (el as HTMLButtonElement).disabled)];
  await inThread("rc-2", "Sending…");
  slow.release();
  await settled();
  expect([during, sent(), toast()]).toEqual([
    ["<circle-alert> The session ended. Open the Run [off <rotate-cw> Sending…]", [true, true]],
    ["POST /runs/r1/review/comments/resend {\"ids\":[\"rc-1\",\"rc-2\"]}"],
    ["2 comments sent again — manager started. Replies show up inline."],
  ]);
  review.on("POST /runs/*/review/comments/resend", new Status(500, { error: "no tmux" }));
  await settle(4_000);
  await inThread("rc-1", "Send again");
  expect([toast(), part("toast-error")]).toEqual([["(no review-toast)"], ["<circle-alert> Sending review comments again failed: no tmux [<x> Dismiss]"]]);
  // Handed over, they wait for the new manager at once.
  review.state.run = { ...review.state.run, has_manager: true, review_comments: [comment("rc-1"), comment("rc-2", { line: 3 })] };
  review.on("POST /runs/*/review/comments/resend", { resent: ["rc-1"], manager_started: false });
  await inThread("rc-1", "Send again");
  expect(toast()).toEqual(["1 comment sent again. Replies show up inline."]);
  expect(["rc-1", "rc-2"].map((id) => look(thread(id)).at(-1))).toEqual(["rc-1 · Fork point → Run tip Awaiting manager reply", "rc-2 · Fork point → Run tip Awaiting manager reply"]);
});

it("the people of a thread have the name an extension gives them (CORE-63)", async () => {
  const who = (id: string) => ({ type: "user", namespace: "test", id }) as never;
  const page = { ...holding(comment("rc-1", { actor: who("ada"), proposal_pending: true, replies: [{ author: "agent", actor: who("bot"), text: "x", at: at("09:41"), proposes_resolution: true }, { author: "user", actor: who("ada"), text: "y", at: at("09:42") }, { author: "coder", actor: who("bob"), text: "z", at: at("09:43") }] as never }), comment("rc-2", { line: 3, status: "resolved", resolved_by: "user", resolved_by_actor: who("ada"), resolved_at: at("09:50") })) };
  await openReview("", page, { "POST /actors/display": ({ body }: { body: unknown }) => ({ displays: (body as { actors: { id: string }[] }).actors.map(({ id }) => ({ name: { ada: "Ada", bot: "Robot", bob: "Bob" }[id], avatar_url: null })) }) });
  expect(threads(true)).toEqual([
    [
      "<chevron-down> <hourglass>‹Resolution proposed by Robot (agent) · manager› A‹Ada› Ada‹Ada› main.tsx :R2‹main.tsx:R2› · 30 min ago <lock>‹Sent comments are Run events: immutable, readable post-mortem. Replies and Resolve / Reopen are events too.›",
      "Remark rc-1",
      "<bot>‹Robot (agent) · manager›",
      "Robot (agent) 19 min ago <hourglass>‹Proposes to resolve› ‹New reply›",
      "x",
      "<user>‹Ada›",
      "Ada 18 min ago ‹New reply›",
      "y",
      "<cpu>‹Bob (agent) · coder›",
      "Bob (agent) coder‹node coder› 17 min ago ‹New reply›",
      "z",
      "rc-1 · Fork point → Run tip‹Fork point → Run tip› <hourglass> <bot> 19 min ago‹Resolution proposed by Robot (agent) · manager› [<check> Resolve]‹Confirm: mark rc-1 resolved (you keep Reopen)› [<undo2> Reopen]‹Decline the proposal, keep the comment open for the agent›",
    ],
    ["<chevron-right> <circle-check>‹Resolved by Ada› <user>‹you› main.tsx :R3‹main.tsx:R3› · 30 min ago “Remark rc-2” <user> <check>‹Resolved by Ada›"],
  ]);
});

it("a browser that keeps nothing, or kept nonsense, still takes comments", async () => {
  for (const [name, raw] of Object.entries({ broken: "{", "not a list": "{}", "not drafts": JSON.stringify([null, 3, draft(1, { side: "left" }), draft(1, { repo: 3 }), draft(1, { line: "1" }), draft(2)]) })) {
    localStorage.setItem("pdo.review.drafts.r1", raw);
    localStorage.setItem("pdo.review.seen.r1", raw);
    const page = await openReview();
    expect([name, rows()]).toEqual([name, name === "not drafts" ? ["[✎ main.tsx :R2 Draft 2]"] : []]);
    page.unmount();
  }
  localStorage.clear();
  const none = () => { throw new Error("no storage"); };
  for (const method of ["getItem", "setItem", "removeItem"] as const) vi.spyOn(Storage.prototype, method).mockImplementation(none);
  await openReview();
  await plus(2);
  await type(field(), "Kept for the session");
  await click("review-editor-save");
  expect([threads(), part("review-send-bar")]).toEqual([
    [["✎ Draft you main.tsx:R2 · just now [<pencil>] [<trash2>]", "Kept for the session", "Only in this browser until sent. [<send> Send to manager]"]],
    ["1 draft [main.tsx:R2] starts the manager first [<send> Send all to manager]"],
  ]);
});

it("an extension completes what is written after its sign, and draws what was put in (CORE-63)", async () => {
  const asked: unknown[] = [];
  let broken = false;
  const suggest = (query: string, context: { location: string; review: object; anchor: object }) => {
    asked.push([query, context.location, context.review, context.anchor]);
    if (broken) throw new Error("down");
    return ["bug", "build", "perf"].filter((tag) => tag.startsWith(query)).map((tag) => ({ id: tag, label: tag, insert: `#${tag}`, hint: "tag", detail: "Test", ...(tag === "bug" ? { avatar: { name: "Bug" } } : {}) }));
  };
  const [entry] = serve([["review/composer", "completion", "tags", "Tags"]], { suggest, Tag: ({ text }: { text: string }) => <mark>{text}</mark> });
  Object.assign(entry.ui!.contributions[0], { trigger: "#", suggest: "suggest", render: { pattern: "#[a-z]+", component: "Tag" } });
  await openReview("", { run: reviewRun({ has_manager: true }) }, { "GET /ext": [entry] });
  await plus(2);
  const write = async (value: string, caret = value.length) => {
    fireEvent.change(field(), { target: { value } });
    field().setSelectionRange(caret, caret);
    fireEvent.keyUp(field(), { key: "End" });
    await settle(500);
  };
  const offered = () => part("review-completion-list");
  await write("See #b");
  expect([offered(), asked.splice(0)]).toEqual([
    ["[on B bug tag Test]", "[build tag Test]"],
    [["b", "review/composer", { from: "fork", to: "tip" }, { path: "src/main.tsx", side: "new", line: 2 }], ["b", "review/composer", { from: "fork", to: "tip" }, { path: "src/main.tsx", side: "new", line: 2 }]],
  ]);
  await key({ key: "ArrowDown" }, field());
  const down = offered();
  await key({ key: "Enter" }, field());
  await settle(1);
  expect([down, field().value, field().selectionStart, offered()]).toEqual([["[B bug tag Test]", "[on build tag Test]"], "See #build ", 11, ["(no review-completion-list)"]]);
  await write("See #build and #p");
  fireEvent.mouseEnter(screen.getAllByTestId("review-completion-option")[0]);
  fireEvent.click(screen.getAllByTestId("review-completion-option")[0]);
  await settle(1);
  expect(field().value).toBe("See #build and #perf ");
  // Escape closes the list, then the editor.
  await write("#b");
  await key({ key: "Escape" }, field());
  expect([offered(), field().value]).toEqual([["(no review-completion-list)"], "#b"]);
  // It goes with the focus, and is back once one writes again; a source that fails offers nothing.
  const steps: unknown[] = [];
  for (const [text, then] of [["On #b", () => {}], ["On #b", () => fireEvent.blur(field())], ["On #p", () => {}], ["On #pe", () => (broken = true)], ["On #per", () => {}]] as const) {
    await write(text);
    then();
    await settled();
    steps.push([text, offered()]);
  }
  expect(steps).toEqual([
    ["On #b", ["[on B bug tag Test]", "[build tag Test]"]],
    ["On #b", ["(no review-completion-list)"]],
    ["On #p", ["[on perf tag Test]"]],
    ["On #pe", ["[on perf tag Test]"]],
    ["On #per", ["(no review-completion-list)"]],
  ]);
  await write("Fix #bug, not `#code`");
  await tab("Preview");
  const preview = screen.getByTestId("review-editor-preview-body");
  expect([preview.textContent, ...["mark", "code"].map((tag) => [...preview.querySelectorAll(tag)].map((el) => el.textContent))]).toEqual(["Fix #bug, not #code", ["#bug"], ["#code"]]);
});
