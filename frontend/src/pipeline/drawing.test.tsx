import { act, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it } from "vitest";
import type { DraftParticipant } from "../shared/generated/DraftParticipant";
import { useWiringStore } from "../stores/wiringStore";
import { cards, daemon, openEditor, startEditor, stopEditor, store, tab, wires } from "../test/editor";
import { end, flow, node, outputs, start, wire } from "../test/pipelineDoc";
import { click, look, settle, shown } from "../test/steps";

beforeEach(startEditor);
afterEach(stopEditor);
const person = (connection: string, name: string, over: Partial<DraftParticipant> = {}): DraftParticipant => ({ connection, display: { name, avatar_url: null }, actor: { kind: "identified", namespace: "corp", id: name }, can_write: true, assistant: false, selection: null, typing: null, ...over });
const at = (x: number, y: number) => ({ view: { x, y } });

it("draws each card of a template with what runs it, where it works and what it gives", async () => {
  const profile = { id: "fast", name: "Fast", harness: "opencode", model: "openai/gpt-5", created_at: "", updated_at: "" };
  await openEditor(
    {
      p: flow([
        start(at(0, 0)),
        node("plain", { ...at(0, 100), outputs: ["markdown", "html", "image", "image_list", "files"].map((port_type) => ({ name: `a_${port_type}`, port_type })) as never }),
        node("own", { ...at(300, 100), agent_choice: { mode: "custom", harness: "claude", model: "opus", effort: "high" }, isolated_worktree: true, interactive: true }),
        node("known", { ...at(600, 100), agent_choice: { mode: "profile", profile_id: "fast" }, on_demand: true }),
        node("gone", { ...at(900, 100), agent_choice: { mode: "profile", profile_id: "zed" }, orchestrator: true, outputs: [] }),
        node("sh", { ...at(300, 300), type: "script", outputs: outputs("log") }),
        node("unnamed", { ...at(600, 300), name: undefined }),
        node("nowhere", { view: undefined }),
        end(at(900, 300)),
      ], [], {
        loops: [
          { id: "again", kind: "bounded", members: ["plain"], max_iter: 4, max_cost_usd: 2 },
          { id: "each", kind: "collection", members: ["sh"], over: "own.out" },
          { id: "both", kind: "bounded", members: ["own", "known"], max_iter: "$laps", max_cost_usd: "$nobody" },
          { id: "all", kind: "collection", members: ["gone", "unnamed"], over: "own.out" },
          { id: "empty", kind: "bounded", members: [], max_iter: 2 },
        ],
        notes: [{ id: "n1", content: "# Why\n\nBecause **so**.", ...at(0, 400) }, { id: "n2", content: "", view: null }],
        variables: { laps: { type: "int", default: 5 } } as never,
      }),
    },
    { before: (d) => d.on("GET /settings/agent-profiles", { profiles: [profile] }) },
  );
  expect(cards()).toEqual([
    "region-both @280,74 548x111 | ",
    "region-chrome-both @280,74 548x111 | [<repeat> max $laps · ≤ $nobody]‹Loop region both · max $laps›",
    "region-all @580,74 548x375 | ",
    "region-chrome-all @580,74 548x375 | [<split> over own.out]‹Collection region all · over own.out›",
    "start @0,0 80x24 | <play> Start / ‹Run start›",
    "plain @0,100 208x129 | <bot: Agent> PLAIN‹PLAIN› ↻ max 4 · ≤ $2‹Loop region› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> a_markdown‹a_markdown · markdown› <file-code: html> a_html‹a_html · html› <file-image: image> a_image‹a_image · image› <images: image_list> a_image_list‹a_image_list · image_list› <files: files> a_files‹a_files · files›",
    "own @300,100 208x65 | <user-round: Interactive agent> <sliders-horizontal: Custom agent> OWN‹OWN› <git-fork: Isolated worktree>‹Isolated worktree› / <user-round> opus‹claude · opus · high: opus› <git-fork> isolated‹Worktree: isolated› <file-text: markdown> out‹out · markdown›",
    "known @600,100 208x65 | <bot: Agent> <bookmark: Agent profile> KNOWN‹KNOWN› <play: On demand>‹On demand› / <bot> gpt-5‹Fast · opencode · openai/gpt-5: gpt-5› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
    "gone @900,100 208x49 orch | <network: Orchestrator> <triangle-alert: Missing agent profile> GONE‹GONE› / <network> profile‹Missing profile zed: profile› <git-fork> run‹Worktree: run›",
    "sh @300,364 208x65 | <square-terminal: Script> SH‹SH› ⇉ over own.out‹Collection region› / <square-terminal> bash‹Script · bash: bash› <git-fork> run‹Worktree: run› <file-text: markdown> log‹log · markdown›",
    "unnamed @600,364 208x65 | <bot: Agent> unnamed‹unnamed› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
    "nowhere @200,1124 208x65 | <bot: Agent> NOWHERE‹NOWHERE› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
    "end @900,364 80x24 | <square> End‹Run end›",
    "n1 @0,464 200x40 | <sticky-note: Note> / # Why / Because **so**.",
    "n2 @240,264 200x40 | <sticky-note: Note> / Empty note",
  ]);
  const own = document.querySelector<HTMLElement>("[data-id=own]")!;
  // Read aloud: what kind of node, then the type of each output.
  expect(within(own).getAllByRole("img").map((i) => i.getAttribute("aria-label"))).toEqual(["Interactive agent", "markdown"]);
  // The kind of a node stands out in the accent, a marker's stays quiet.
  expect(["own", "start"].map((id) => document.querySelector(`[data-id=${id}] svg`)!.getAttribute("class"))).toEqual([expect.stringContaining("cv-n__type"), expect.stringContaining("cv-mk__ic")]);
  // Start is told from End by its colour too.
  expect([...document.querySelectorAll<HTMLElement>(".cv-mk")].map((marker) => marker.dataset.kind)).toEqual(["start", "end"]);
  // A wire leaves from the whole border: its strips are above what a wire lands on, which covers the card.
  const layer = (el: HTMLElement) => Number(el.style.zIndex || 0);
  const landing = layer(own.querySelector<HTMLElement>(".emergent-body-target")!);
  expect(within(own).getAllByTestId(/^rim-source-/).map((strip) => layer(strip) > landing)).toEqual([true, true, true, true]);
});

it("draws each wire along its bends, with what it carries and when it goes", async () => {
  await openEditor({
    p: flow([start(at(0, 0)), node("one", at(0, 200)), node("two", { ...at(400, 200), outputs: outputs("x", "y") }), node("far", at(800, 500)), end(at(400, 600))], [
      "start.prompt>one.in",
      "one.out>two.in",
      wire("two.x+y>far.in", { when: { ok: { eq: true }, score: { gte: "$min" } } }),
      wire("two.x>far.in", { else: true, target_side: "top" }),
      wire("two.y>end.result", { source_anchor: { side: "bottom", offset: 40 }, target_anchor: { side: "top" }, target_side: "top" }),
      wire("one.out>far.in", { source_anchor: { side: "bottom" }, target_side: "bottom", mode: "manual", waypoints: [{ x: 200, y: 700 }], show_output_labels: true, below_nodes: true }),
      wire("two.x+y>one.in", { source_anchor: { side: "top" }, target_anchor: { side: "top", offset: 20 }, show_output_labels: false, when: { any: [{ a: { eq: 1 } }, { b: { in: ["u", "v"] } }] } }),
      wire("far.out>end.result", { target_anchor: { side: "right" }, when: "iter >= max" as never, condition_label_pos: { x: 700, y: 640 }, show_output_labels: true, output_label_pos: { out: { x: 900, y: 660 } } }),
      wire("far.out+gone>two.in", { source_anchor: { side: "left" }, target_side: "bottom" }),
      wire("far.out>two.in", { source_anchor: { side: "left" }, target_side: "right", when: {} }),
    ], { variables: { min: { type: "int", default: 3 } } as never }),
  });
  // An output is written away from its card, whatever its length; one that was moved sits where it was dropped.
  expect([...document.querySelectorAll<HTMLElement>("[data-testid^=edge-output-label]")].map((label) => `${label.textContent} ${label.style.transform.split(") ")[0]})`)).toEqual([
    "x translate(0%, -50%)",
    "y translate(0%, -50%)",
    "x translate(0%, -50%)",
    "y translate(-100%, -50%)",
    "out translate(-100%, -50%)",
    "out translate(-50%, -50%)",
  ]);
  expect(wires()).toEqual([
    "e-0 start>one 80,12 110,12 120,12 120,180 -30,180 -30,233 0,233",
    "e-1 one>two 208,233 238,233 370,233 400,233",
    "e-2 two>far 608,233 638,233 690,233 690,549 770,549 800,549",
    "  output @617,213 x",
    "  output @617,253 y",
    "  condition @675,405 ok = true and score ≥ $min‹ok = true and score ≥ $min›",
    "e-3 two>far 608,233 638,233 904,233 904,486 904,516 dashed",
    "  output @617,198 x",
    "  condition @898,218 else else‹else›",
    "e-4 two>end 440,281 440,311 440,586 440,616 dashed",
    "  output @420,307 y",
    "e-5 one>far 104,265 104,295 104,716 904,716 904,610 904,580 under the cards",
    "  output @84,291 under the cards out",
    "e-6 two>one 504,200 504,170 20,170 20,200",
    "  condition @262,155 a = 1 or b in [u, v]‹a = 1 or b in [u, v]›",
    "e-7 far>end 1008,549 1038,549 1050,549 1050,628 510,628 480,628 dashed",
    "  output @900,676 out",
    "  condition @700,656 neverFires iter >= max‹iter >= max: never fires. Write the condition as a mapping, e.g. when: { iter: { gte: $max } }›",
    "e-8 far>two 800,549 770,549 504,549 504,310 504,280 st-failed dashed",
    "  broken @518,549 <unlink> gone · port absent [<trash2> Delete broken edge]‹Delete edge›‹gone · port absent›",
    "e-9 far>two 800,549 770,549 638,549 638,233 608,233",
  ]);
  // Picked, a wire changes colour, and it alone.
  await act(async () => store().setSelection({ kind: "edge", id: null, edgeIndex: 1 }));
  expect(wires().filter((line) => line.includes("selected-edge"))).toEqual(["e-1 one>two 208,233 238,233 370,233 400,233 selected-edge 1 handles"]);
  // The broken one goes in one click, from its label.
  await click("edge-broken-delete-e-8");
  await settle(100);
  expect([wires().filter((line) => !/^ /.test(line)).slice(-2), shown("edge-broken-label-e-8")]).toEqual([
    ["e-7 far>end 1008,549 1038,549 1050,549 1050,628 510,628 480,628 dashed", "e-8 far>two 800,549 770,549 638,549 638,233 608,233"],
    false,
  ]);
  // A condition is a framed chip, the name of an output a bare label.
  const looks = (kind: string) => [...new Set([...document.querySelectorAll(`[data-testid^="edge-${kind}"]:not(button)`)].flatMap((el) => [...el.classList].filter((name) => name.startsWith("cv-"))))];
  expect([looks("condition-label"), looks("output-label")]).toEqual([["cv-pill"], ["cv-port-label"]]);
});

it("writes a condition clear of the ones the author placed, of the cards and of what is broken", async () => {
  const p = (over: object = {}) => flow([node("one", at(0, 0)), node("two", at(400, 200)), node("three", at(400, 400))], [wire("one.out>two.in", { when: { verdict: { eq: "PASS" } }, ...over }), wire("one.out>three.in", { else: true })]);
  await openEditor({ free: p() });
  const labels = () => wires().filter((l) => l.startsWith("  condition"));
  const free = labels();
  const [, x, y] = free[1].match(/@(-?\d+),(-?\d+)/)!;
  await stopEditor();
  startEditor();
  // The first one put right where the second one is written by itself, which leaves it the place.
  await openEditor({ placed: p({ condition_label_pos: { x: Number(x), y: Number(y) } }) });
  expect([free, labels()]).toEqual([
    ["  condition @285,137 verdict = PASS‹verdict = PASS›", "  condition @285,237 else else‹else›"],
    ["  condition @285,237 verdict = PASS‹verdict = PASS›", "  condition @285,178 else else‹else›"],
  ]);
  // A card above the middle of the wire, two cards close together, a wire whose output is gone: nothing is written over anything.
  await stopEditor();
  startEditor();
  const passes = { when: { verdict: { eq: "PASS" } } };
  await openEditor({ crowded: flow([node("one", at(0, 0)), node("above", at(300, -45)), node("two", at(700, 0)), node("near", at(0, 300)), node("by", at(308, 300)), node("last", at(0, 600)), node("end", at(500, 600))], [
    wire("one.out>two.in", passes),
    wire("near.out>by.in", { when: { verdict: { eq: "a verdict of many words, which no room between two cards can hold" } } }),
    wire("last.gone>end.in", passes),
  ]) });
  const widest = [...document.querySelectorAll<HTMLElement>("[data-testid^=edge-condition-label]")].map((pill) => pill.style.maxWidth);
  expect([wires().filter((l) => /condition|broken/.test(l)).map((l) => l.replace(/‹.*/, "")), widest]).toEqual([
    [
      // Under the wire, at y 33: the card above it goes down to 20.
      "  condition @454,48 verdict = PASS",
      // Between the two cards, from 208 to 308: cut there.
      "  condition @258,318 verdict = a verdict of many words, which no room between two cards can hold",
      // One on each side of the wire.
      "  broken @354,663 <unlink> gone · port absent [<trash2> Delete broken edge]",
      "  condition @354,618 verdict = PASS",
    ],
    ["220px", "92px", "220px"],
  ]);
});

it("leaves a card by one step of the pipeline's own grid, else of the reader's", async () => {
  const two = [node("one", at(0, 200)), node("two", at(400, 340))];
  await openEditor({ p: flow(two, ["one.out>two.in"]), large: flow(two, ["one.out>two.in"], { grid_size: "L" }) });
  const usual = wires();
  await act(async () => useWiringStore.setState({ defaultGridSize: "S" }));
  const small = wires();
  await store().openPipeline("large");
  await settle(100);
  expect([usual, small, wires()].flat()).toEqual([
    "e-0 one>two 208,233 238,233 300,233 300,373 370,373 400,373",
    "e-0 one>two 208,233 228,233 300,233 300,373 380,373 400,373",
    "e-0 one>two 208,233 248,233 320,233 320,373 360,373 400,373",
  ]);
});

it("greets an empty pipeline", async () => {
  await openEditor({ p: flow() });
  expect(look("canvas")).toEqual([
    "[<plus> Add] [off <undo2> Undo] [off <redo2> Redo] [<maximize> Fit view] [<zoom-in> Zoom in] [<zoom-out> Zoom out] [<bot> Pipeline assistant] [<info> Pipeline info]",
    "<icon>",
    "83%‹Canvas zoom›",
    "Press enter or space to select a node. You can then use the arrow keys to move the node around. Press delete to remove it and escape to cancel.",
    "Press enter or space to select an edge. You can then press delete to remove it or escape to cancel.",
  ]);
});

it("shows who else is on the draft, and what they hold", async () => {
  await openEditor({ p: flow([node("one", at(0, 200)), node("two", at(400, 340))], ["one.out>two.in"], { loops: [{ id: "l", kind: "bounded", members: ["one", "two"], max_iter: 2 }], notes: [{ id: "n", content: "hi", ...at(0, 0) }] }) });
  const here = (...people: DraftParticipant[]) => {
    daemon.draft("p").tell({ type: "participants", participants: [person(tab().draft!.connection!, "Me"), ...people] });
    return settle(100);
  };
  const seen = () => [look("draft-presence"), ...cards(/^(one|region-chrome-l|n)$/)];
  // Open twice, once to read and once to write: she writes, whichever came first.
  await here(person("p1", "Ada Lovelace", { can_write: false, selection: { kind: "node", id: "one" } }), person("p3", "Ada Lovelace"), person("p4", "Ada Lovelace", { can_write: false }), person("p2", "Bo", { assistant: true, selection: { kind: "note", id: "n" } }));
  const two = seen();
  await here(person("p1", "Ada Lovelace", { selection: { kind: "region", id: "l" } }), ...["C", "D", "E", "F", "G"].map((n) => person(n, n)));
  const many = seen();
  // In a prompt: who types there, next to its name, and nobody in the others'.
  await act(async () => store().setSelection({ kind: "node", id: "one" }));
  const prompt = { typing: { node_id: "one", field: "prompt" } } as Partial<DraftParticipant>;
  const typing: unknown[] = [];
  for (const people of [[person("p1", "Ada Lovelace", prompt)], [person("p1", "Ada Lovelace", prompt), person("p2", "Bo Li", prompt)], [person("p1", "Ada Lovelace", { typing: { node_id: "two", field: "prompt" } } as never)]]) {
    await here(...people);
    typing.push(shown("prompt-typing") ? look("prompt-typing") : null);
  }
  expect(typing).toEqual([["AL‹Ada Lovelace› Ada is typing‹Ada is typing›"], ["AL‹Ada Lovelace› Ada, Bo are typing‹Ada, Bo are typing›"], null]);
  await act(async () => store().setSelection({ kind: "none", id: null }));
  // Whether the others stay in the corner once the page is alone is not decided: they leave first.
  await here();
  daemon.options.canWrite = false;
  daemon.down(true);
  await settle(1000);
  const alone = seen();
  daemon.down(false);
  await settle(60000);
  expect([two, many, alone, seen()]).toEqual([
    [
      ["AL‹Ada Lovelace› <bot>‹Bo's agent›"],
      "region-chrome-l @-20,174 648x252 | [<repeat> max 2]‹Loop region l · max 2›",
      "one @0,200 208x65 | Ada‹Ada Lovelace› / <bot: Agent> ONE‹ONE› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      "n @0,0 200x40 | <sticky-note: Note> / hi",
    ],
    [
      ["AL‹Ada Lovelace› C‹C› D‹D› +3‹E⏎F⏎G›"],
      "region-chrome-l @-20,174 648x252 | [<repeat> max 2]‹Loop region l · max 2›",
      "one @0,200 208x65 | <bot: Agent> ONE‹ONE› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      "n @0,0 200x40 | <sticky-note: Note> / hi",
    ],
    [
      ["<circle-question-mark> offline‹Draft offline›"],
      "region-chrome-l @-20,174 648x252 | [<repeat> max 2]‹Loop region l · max 2›",
      "one @0,200 208x65 | <bot: Agent> ONE‹ONE› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      "n @0,0 200x40 | <sticky-note: Note> / hi",
    ],
    [
      ["<eye> read only‹You may read this pipeline, not change it›"],
      "region-chrome-l @-20,174 648x252 | [<repeat> max 2]‹Loop region l · max 2›",
      "one @0,200 208x65 | <bot: Agent> ONE‹ONE› / <bot> inherit‹Inherits the run agent: inherit› <git-fork> run‹Worktree: run› <file-text: markdown> out‹out · markdown›",
      "n @0,0 200x40 | <sticky-note: Note> / hi",
    ],
  ]);
});
