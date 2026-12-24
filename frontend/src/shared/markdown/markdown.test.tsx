/** Every Markdown text of the app: its links, and what a search finds in it. */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import Markdown from "react-markdown";
import { afterEach, expect, it } from "vitest";
import { registerPageHost, resetPages } from "../extensions/deepLink";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "./plugins";
import { rehypeMarkQuery } from "./rehypeMarkQuery";

afterEach(() => {
  cleanup();
  resetPages();
  window.history.replaceState(null, "", "/");
});

it("a link of the app is followed in place, written as a link or as text; the others go to their own tab or stay as they are", () => {
  const text = [
    "[the task](#/ext/pm/topbar/end/t/1), see #/ext/audit/journal. Then (#/ext/pm/topbar/start/a_b?x=1!), **#/ext/pm**",
    "[a Run](#/runs/r1) [a pipeline](#/pipelines/ship) [out](HTTPS://x.y/z) [near](/docs) [part](#part) https://auto.link",
    "#/extra #/ext/ `#/ext/pm/code` [#/ext/pm/inside](/docs)",
    "```\n#/ext/pm/block\n```",
  ].join("\n\n");
  const { container } = render(<Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>{text}</Markdown>);
  const links = screen.getAllByRole("link").map((a) => `${a.textContent} > ${a.getAttribute("href")}${a.hasAttribute("target") ? ` ${a.getAttribute("target")} ${a.getAttribute("rel")}` : ""}${a.hasAttribute("node") ? " node" : ""}`);
  expect([links, container.textContent]).toEqual([
    [
      "the task > #/ext/pm/topbar/end/t/1",
      "#/ext/audit/journal > #/ext/audit/journal",
      "#/ext/pm/topbar/start/a_b?x=1 > #/ext/pm/topbar/start/a_b?x=1",
      "#/ext/pm > #/ext/pm",
      "a Run > #/runs/r1",
      "a pipeline > #/pipelines/ship",
      "out > HTTPS://x.y/z _blank noreferrer",
      "near > /docs",
      "part > #part",
      "https://auto.link > https://auto.link _blank noreferrer",
      "#/ext/pm/inside > /docs",
    ],
    "the task, see #/ext/audit/journal. Then (#/ext/pm/topbar/start/a_b?x=1!), #/ext/pm\na Run a pipeline out near part https://auto.link\n#/extra #/ext/ #/ext/pm/code #/ext/pm/inside\n#/ext/pm/block\n",
  ]);
  const leave = registerPageHost();
  const press = (name: string, init?: MouseEventInit) => {
    window.history.replaceState(null, "", "/");
    return fireEvent.click(screen.getByRole("link", { name }), init) ? "left to the browser" : window.location.hash;
  };
  expect(["the task", "a Run", "a pipeline", "out"].map((name) => press(name))).toEqual(["#/ext/pm/topbar/end/t/1", "#/runs/r1", "#/pipelines/ship", "left to the browser"]);
  // Another tab, another window, the middle button: the browser's own.
  expect([{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { button: 1 }].map((init) => press("the task", init))).toEqual(Array(4).fill("left to the browser"));
  leave();
});

it.each([
  ["debounce", "The [Debounce] and the [debounce], `use[Debounce]`"],
  [" (x) ", "a [(x)] b (y)"],
  [".*", "all [.*] but not this"],
  ["é", "l'[É]t[é]"],
  ["  ", "nothing asked"],
  ["z", "nothing found"],
])("a search for %j marks each match, whatever its case", (query, expected) => {
  const { container } = render(<Markdown rehypePlugins={[[rehypeMarkQuery, { query }]]}>{expected.replace(/[[\]]/g, "").replace("*", "\\*")}</Markdown>);
  container.querySelectorAll("mark").forEach((mark) => mark.replaceWith(`[${mark.textContent}]`));
  expect([container.textContent, container.querySelectorAll("mark").length]).toEqual([expected.replace(/`/g, ""), 0]);
});
