/** The sources of completion an extension adds to the review composer (API 0.13): the word being typed, its suggestions, and how what they insert reads afterwards. */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import Markdown from "react-markdown";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import { activeQuery, compilePattern, insertSuggestion, splitRendered } from "./completion";
import { useCompletionMarkdown } from "./completionRender";
import type { ReviewComposerContext } from "./contract";
import { resetExtensions } from "./store";
import { useCompletion } from "./useCompletion";

let daemon: ReturnType<typeof fakeDaemon>;
beforeEach(() => {
  daemon = fakeDaemon();
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  cleanup();
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** `|` is the caret. */
it.each([
  ["@|", "@ '' > @x |"],
  ["@jo|", "@ 'jo' > @x |"],
  ["hello @jo|", "@ 'jo' > hello @x |"],
  ["line\n@jo| ok", "@ 'jo' > line\n@x| ok"],
  ["a @jo|hn, b", "@ 'jo' > a @x |hn, b"],
  ["see #12|", "# '12' > see @x |"],
  ["me@jo|", null],
  ["@jo |", null],
  ["jo|", null],
  ["|@jo", null],
  ["|", null],
])("the word typed at the caret of %j", (typed, expected) => {
  const caret = typed.indexOf("|");
  const text = typed.replace("|", "");
  const query = activeQuery(text, caret, ["", "@", "#"]);
  const picked = query && insertSuggestion(text, query, "@x");
  expect(picked && `${query.trigger} '${query.query}' > ${picked.text.slice(0, picked.caret)}|${picked.text.slice(picked.caret)}`).toBe(expected);
});

it("cuts a text at what the sources inserted: the leftmost first, an empty or a broken pattern never", () => {
  const renders = [["people", "@\\w+"], ["tasks", "T-\\d+"], ["empty", "x*"]].map(([source, pattern]) => ({ source, pattern: compilePattern(pattern)! }));
  const cut = (text: string) => splitRendered(text, renders).map((piece) => ({ text: piece.text, match: `<${"source" in piece ? piece.source : ""} ${piece.text}>` })[piece.kind]);
  expect([cut("ask @ann about T-12, xx"), cut("T-1@bob"), cut("nothing"), cut(""), compilePattern("(")]).toEqual([["ask ", "<people @ann>", " about ", "<tasks T-12>", ", ", "<empty xx>"], ["<tasks T-1>", "<people @bob>"], ["nothing"], [], null]);
});

const source = (id: string, trigger = "@", render?: { pattern: string; component: string }) => at("review/composer", "completion", id, { suggest: id, trigger, render });
const CONTEXT = { location: "review/composer", run: null, project: null, review: { from: "fork", to: "tip" }, anchor: { path: "a.rs", side: "new", line: 3 } } as unknown as ReviewComposerContext;
/** A composer as the Review's: Enter sends when the list does not take the key. */
function Composer({ log }: { log: string[] }) {
  const [text, setText] = useState("");
  const completion = useCompletion("review/composer", CONTEXT);
  return (
    <div onKeyDown={(e) => log.push(`the page gets ${e.key}`)}>
      <input
        aria-label="Comment"
        value={text}
        onChange={(e) => (setText(e.target.value), completion.update(e.target.value, e.target.value.length))}
        onKeyDown={(e) => completion.onKeyDown(e, (item) => setText(completion.pick(text, item)!.text))}
        onBlur={completion.close}
      />
      {completion.items.length > 0 && <ul>{completion.items.map((item, i) => <li key={item.key} role="option" aria-selected={i === completion.selected}>{item.key}</li>)}</ul>}
    </div>
  );
}

it("lists every source's suggestions for the word being typed, and gives the keys back once closed", async () => {
  const waiting: Record<string, (answer: unknown) => void> = {};
  const people = vi.fn<(query: string, context: unknown) => unknown>((query) => (query === "slow" ? new Promise((resolve) => (waiting.slow = resolve)) : query === "none" ? [] : ["ann", "anna"].map((id) => ({ id, label: id, insert: `@${id}` }))));
  const teams = () => [{ id: "core", label: "Core", insert: "@team/core" }, { id: "no insert", label: "x" }, null];
  const broken = () => { throw new Error("down"); };
  const tasks = () => "not a list";
  serveExtensions(daemon, [anExtension("a", [source("people"), source("broken"), source("tasks", "#"), source("lost")]), anExtension("b", [source("teams")])], { a: { people, broken, tasks }, b: { teams } });
  const log: string[] = [];
  render(<Composer log={log} />);
  await settle();
  const input = screen.getByLabelText<HTMLInputElement>("Comment");
  const got: unknown[] = [];
  const look = async (what: string) => {
    await settle();
    got.push([what, input.value, screen.queryAllByRole("option").map((o) => `${o.ariaSelected === "true" ? "on " : ""}${o.textContent}`), log.splice(0)]);
  };
  const type = async (value: string) => (fireEvent.change(input, { target: { value } }), look(`types ${value}`));
  const press = async (key: string, more = {}) => (fireEvent.keyDown(input, { key, ...more }), look(`presses ${Object.keys(more)}${key}`));
  await type("hey @an");
  await press("ArrowUp");
  await press("ArrowDown");
  await press("ArrowDown");
  await press("a");
  await press("Enter", { ctrlKey: true });
  await press("Enter", { isComposing: true });
  await press("Enter");
  await press("Enter");
  await type("@a");
  await press("Escape");
  await type("@an");
  await press("Tab");
  await type("@an, @a");
  await press("Tab");
  await type("@slow");
  await type("@none");
  waiting.slow([{ id: "late", label: "late", insert: "@late" }]);
  await look("the older answer comes");
  await type("#1");
  await type("@a");
  fireEvent.blur(input);
  await look("leaves the field");
  expect(got).toEqual([
    ["types hey @an", "hey @an", ["on a:people:ann", "a:people:anna", "b:teams:core"], []],
    ["presses ArrowUp", "hey @an", ["a:people:ann", "a:people:anna", "on b:teams:core"], []],
    ["presses ArrowDown", "hey @an", ["on a:people:ann", "a:people:anna", "b:teams:core"], []],
    ["presses ArrowDown", "hey @an", ["a:people:ann", "on a:people:anna", "b:teams:core"], []],
    ["presses a", "hey @an", ["a:people:ann", "on a:people:anna", "b:teams:core"], ["the page gets a"]],
    ["presses ctrlKeyEnter", "hey @an", ["a:people:ann", "on a:people:anna", "b:teams:core"], ["the page gets Enter"]],
    ["presses isComposingEnter", "hey @an", ["a:people:ann", "on a:people:anna", "b:teams:core"], ["the page gets Enter"]],
    ["presses Enter", "hey @anna ", [], []],
    ["presses Enter", "hey @anna ", [], ["the page gets Enter"]],
    ["types @a", "@a", ["on a:people:ann", "a:people:anna", "b:teams:core"], []],
    ["presses Escape", "@a", [], []],
    ["types @an", "@an", [], []],
    ["presses Tab", "@an", [], ["the page gets Tab"]],
    ["types @an, @a", "@an, @a", ["on a:people:ann", "a:people:anna", "b:teams:core"], []],
    ["presses Tab", "@an, @ann ", [], []],
    ["types @slow", "@slow", [], []],
    ["types @none", "@none", ["on b:teams:core"], []],
    ["the older answer comes", "@none", ["on b:teams:core"], []],
    ["types #1", "#1", [], []],
    ["types @a", "@a", ["on a:people:ann", "a:people:anna", "b:teams:core"], []],
    ["leaves the field", "@a", [], []],
  ]);
  expect(people.mock.calls[0]).toEqual(["an", CONTEXT]);
});

it("draws what a source inserted in the sent text, never inside a link or code, and the text itself when that fails", async () => {
  const Text = ({ children }: { children: string }) => <Markdown {...useCompletionMarkdown("review/composer")}>{children}</Markdown>;
  const Person = ({ text, extension }: { text: string; extension: { name: string } }) => <b>{`${extension.name}'s ${text}`}</b>;
  vi.spyOn(console, "error").mockImplementation(() => {});
  const text = "**@ann** and T-1, see [@bob](https://x.y/@bob) `@code`\n\n- @cat";
  const plain = render(<Text>{text}</Text>);
  await settle();
  const before = seen(plain.container);
  resetExtensions();
  cleanup();
  const component = "Person";
  serveExtensions(daemon, [anExtension("a", [source("people", "@", { pattern: "@\\w+", component }), source("tasks", "#", { pattern: "T-\\d+", component: "Boom" }), source("invalid", "!", { pattern: "(", component }), source("quiet")])], {
    a: { people: () => [], tasks: () => [], invalid: () => [], quiet: () => [], Person, Boom: () => { throw new Error("boom"); } },
  });
  const { container } = render(<Text>{text}</Text>);
  await settle();
  expect([before, seen(container), [...container.querySelectorAll("b")].map((b) => b.textContent)]).toEqual([["@ann and T-1, see @bob @code", "@cat"], ["A's @ann and T-1, see @bob @code", "A's @cat"], ["A's @ann", "A's @cat"]]);
});
