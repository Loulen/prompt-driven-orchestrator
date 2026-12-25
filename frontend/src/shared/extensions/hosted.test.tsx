/** An extension that hosts a place of its own, for the others to fill (API 0.6): `HostedContributions` of `@pdo/extension-ui`. */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { fakeDaemon, settle } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import type { CommandContext } from "./contract";
import { resetExtensions } from "./store";
import { extensionUiModule } from "./uiModule";

let daemon: ReturnType<typeof fakeDaemon>;
beforeEach(() => void (daemon = fakeDaemon()));
afterEach(() => {
  cleanup();
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
const { HostedContributions, HostedContribution, useHostedContributions } = extensionUiModule;

/** Another lane at each run: the page tells of a place nobody hosts once. */
let lane = 0;

it("shows what every extension adds there, handed the host's context and props, a failing one kept to itself", async () => {
  const nobody = `board/lane-${++lane}`;
  const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.spyOn(console, "error").mockImplementation(() => {});
  const called: CommandContext[] = [];
  const Line = ({ extension, context, tone }: { extension: { id: string }; context: object; tone?: string }) => <p>{`${extension.id} ${tone}: ${JSON.stringify(context)}`}</p>;
  const place = (type: string, id: string, more: object = {}) => at("board/card", type, id, more);
  serveExtensions(
    daemon,
    [
      anExtension("board", [place("section", "own", { component: "Line" })], { locations: [{ id: "board/card", label: "A card", accepts: ["section", "action"] }, { id: "board/foot", label: "Its foot", accepts: ["section"] }] }),
      anExtension("notes", [at("board/foot", "section", "alone", { component: "Line" }), place("section", "note", { component: "Line", when: { eq: ["card.open", "true"] } }), place("section", "closed", { component: "Line", when: { eq: ["card.open", "false"] } }), place("section", "broken", { component: "Boom" }), place("section", "missing"), place("action", "pin", { label: "Pin it" }), at(nobody, "section", "lost", { component: "Line" })]),
    ],
    { board: { Line }, notes: { Line, Boom: () => { throw new Error("boom"); }, pin: (context: CommandContext) => void called.push(context) } },
  );
  const context = { card: { id: "c1", open: true } };
  const props = { tone: "loud" };
  const Own = () => useHostedContributions("board/card", context).map((element) => <li key={element.key}>{`${element.key} ${element.type} ${element.label}`}<HostedContribution element={{ ...element }} /></li>);
  const page = (
    <>
      <HostedContributions location="board/card" context={context} props={props} />
      <HostedContributions location="board/foot" context={{}} props={{ tone: "alone" }} />
      <HostedContributions location={nobody} context={context} wrap={() => "a lane"} />
      <HostedContributions location="board/card" context={{ card: { open: false } }} wrap={(element, rendered) => <div>{element.label} {rendered}</div>} />
      <Own />
    </>
  );
  const before = render(page);
  expect([before.container.textContent, warn.mock.calls]).toEqual(["", []]);
  await settle();
  expect(seen(before.container)).toEqual([
    "board loud: {\"run\":null,\"project\":null,\"card\":{\"id\":\"c1\",\"open\":true},\"location\":\"board/card\"}",
    "notes loud: {\"run\":null,\"project\":null,\"card\":{\"id\":\"c1\",\"open\":true},\"location\":\"board/card\"}",
    "This element of the extension notes failed. [PPin it]",
    "notes alone: {\"run\":null,\"project\":null,\"location\":\"board/foot\"}",
    "own",
    "board undefined: {\"run\":null,\"project\":null,\"card\":{\"open\":false},\"location\":\"board/card\"}",
    "closed",
    "notes undefined: {\"run\":null,\"project\":null,\"card\":{\"open\":false},\"location\":\"board/card\"}",
    "broken This element of the extension notes failed.",
    "Pin it [PPin it]",
    "board:own section own",
    "notes:note section note",
    "notes:broken section broken",
    "notes:pin action Pin it",
  ]);
  expect(warn.mock.calls.map(([said]) => said).filter((said) => /hosts/.test(said))).toEqual([`@pdo/extension-ui: no loaded extension hosts the location ${nobody}`]);
  fireEvent.click(screen.getAllByRole("button", { name: /Pin it/ })[0]);
  await settle();
  expect(called).toEqual([{ run: null, project: null, card: { id: "c1", open: true }, location: "board/card", extension: { id: "notes", name: "Notes" }, contribution: "pin" }]);
});
