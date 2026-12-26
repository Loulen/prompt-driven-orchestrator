import { act, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PaletteRow } from "../../app/palette/PaletteRows";
import { ParticipantStack } from "../../pipeline/components/ParticipantAvatar";
import { presenceColor } from "../../pipeline/model/presence";
import { AuthorIcon } from "../../review/components/commentBits";
import RunPresenceStack from "../../run/components/RunPresenceStack";
import type { WsMessage } from "../../run/model/liveStream";
import { applyPresenceMessage } from "../../run/store/presences";
import { fakeDaemon, settle, Status, type FakeDaemon } from "../../test/daemon";
import { seen } from "../../test/seen";
import type { Actor } from "../generated/Actor";
import { Avatar, AvatarStack } from "../ui/kit";
import { AVATAR_HUES, avatarHue, personColor } from "../ui/kit/avatarHue";
import { initials } from "../ui/kit/util";
import ActorLabel from "./ActorLabel";
import { loadCurrentActor, requestDisplays, resetActorsForTests, useActorDisplays, useCurrentActor } from "./store";

const person = (id: string): Actor => ({ kind: "identified", namespace: "test", id });
const [alice, bob] = [person("alice"), person("bob")];
const operator: Actor = { kind: "local_operator" };
const NAMES: Record<string, string> = { alice: "Alice Martin", bob: "Bob Stone" };

let daemon: FakeDaemon;
beforeEach(() => {
  resetActorsForTests();
  daemon = fakeDaemon({
    "GET /actors/me": { actor: alice, display: { name: "Alice Martin", avatar_url: null } },
    "POST /actors/display": ({ body }: { body: { actors: { id?: string }[] } }) => ({
      displays: body.actors.map(({ id }) => (id && NAMES[id] ? { name: NAMES[id], avatar_url: id === "bob" ? "/bob.png" : null } : null)),
    }),
  });
});
const presences = (actors: Actor[]) =>
  act(() => applyPresenceMessage({ type: "presence_arrived", run_id: "r1", presences: actors.map((actor) => ({ actor, since: "2026-10-28T10:00:00Z" })) } as unknown as WsMessage));
afterEach(() => {
  presences([]);
  act(resetActorsForTests);
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("asks once for the names of everyone on the page, and falls back to the core's labels", async () => {
  function List({ actors }: { actors: Actor[] }) {
    return <p>{useActorDisplays(actors).map((d) => d?.name ?? "?").join(", ")} / {useCurrentActor()?.display?.name ?? "nobody"}</p>;
  }
  const page = (actors: Actor[]) => (
    <>
      {[alice, bob, operator].map((actor, i) => <div key={i}><ActorLabel actor={actor} /></div>)}
      <List actors={actors} />
    </>
  );
  const { container, rerender } = render(page([alice, operator]));
  const texts = () => [...container.children].map((el) => el.textContent);
  expect(texts()).toEqual(["alice (test)", "bob (test)", "Local operator", "?, ? / nobody"]);
  await settle();
  expect(texts()).toEqual(["AMAlice Martin", "Bob Stone", "Local operator", "Alice Martin, ? / nobody"]);
  expect([container.querySelector("img")!.getAttribute("src"), screen.getByTitle("alice (test)").textContent]).toEqual(["/bob.png", "AMAlice Martin"]);
  expect(daemon.asked()).toEqual([`POST /actors/display ${JSON.stringify({ actors: [alice, bob, operator] })}`]);

  await act(loadCurrentActor);
  rerender(page([bob, alice]));
  await settle();
  expect([texts()[3], daemon.asked().length]).toEqual(["Bob Stone, Alice Martin / Alice Martin", 1]);

  // One more person, and a daemon that no longer answers: unnamed, not asked for ever.
  daemon.on("POST /actors/display", new Status(500));
  rerender(page([bob, person("carol")]));
  await settle(10_000);
  expect([texts()[3], daemon.asked().slice(1)]).toEqual(["Bob Stone, ? / Alice Martin", [`POST /actors/display ${JSON.stringify({ actors: [person("carol")] })}`]]);
  rerender(page([person("carol"), bob]));
  await act(() => requestDisplays([bob, person("carol")]));
  expect([texts()[3], daemon.asked().length]).toEqual(["?, Bob Stone / Alice Martin", 2]);
});

it("gives one person one face, wherever it shows, and marks its presence in its hue", async () => {
  const participant = (actor: Actor, connection: string) => ({ connection, actor, display: { name: NAMES[(actor as { id: string }).id], avatar_url: null }, can_write: true, assistant: false, selection: null, typing: null });
  const row = {
    kind: "result" as const, key: "people:alice", ranges: [],
    item: { key: "people:alice", extension: { id: "people", name: "People" }, result: { id: "alice", title: "Alice Martin", link: "#/x", avatar: { name: "Alice Martin", actor: alice } } },
  };
  presences([alice, bob]);
  render(
    <>
      <div data-testid="draft"><ParticipantStack participants={[participant(alice, "1"), participant(bob, "2")]} /></div>
      <div data-testid="run"><RunPresenceStack runId="r1" /></div>
      <div data-testid="label"><ActorLabel actor={alice} /></div>
      <div data-testid="palette">
        <PaletteRow row={row} active={false} section={{ key: "ext:people", title: "People", lead: null, rows: [] }} extensionIcons={new Map()} onPick={() => {}} onHover={() => {}} />
      </div>
      <div data-testid="review"><AuthorIcon author="user" actor={alice} /></div>
    </>,
  );
  await settle();
  const hue = (surface: string, name: RegExp) => within(screen.getByTestId(surface)).getByRole("img", { name }).dataset.hue;
  const [hers, his] = [String(avatarHue("identified:test/alice")), String(avatarHue("identified:test/bob"))];
  expect(hers).not.toBe(his);
  expect(["draft", "run", "label", "palette", "review"].map((s) => hue(s, /^Alice Martin/))).toEqual([hers, hers, hers, hers, hers]);
  expect(["draft", "run"].map((s) => hue(s, /^Bob Stone/))).toEqual([his, his]);
  expect(["draft", "run", "label", "palette", "review"].filter((s) => !screen.getByTestId(s).textContent!.includes("AM"))).toEqual([]);

  const solid = `oklch(var(--av-solid-l) var(--av-solid-c) var(--av-h${hers}))`;
  expect([presenceColor(participant(alice, "7")), personColor({ actor: alice }), personColor({ name: "Someone else", actor: alice })]).toEqual([solid, solid, solid]);
  expect(personColor({ name: "Bob" })).toContain(`--av-h${avatarHue("Bob")}`);
});

it("draws an avatar by who it is, and a stack that names those it hides", () => {
  expect(["Alice Martin", "Ada Byron Lovelace", "bob", "  ", "élise durand"].map(initials)).toEqual(["AM", "AL", "B", "?", "ÉD"]);
  // The same hue at each visit, whatever the case, and all of them used.
  expect([avatarHue("  alice martin "), avatarHue("")]).toEqual([avatarHue("Alice Martin"), 5381 % AVATAR_HUES]);
  // Each is one the stylesheet has a colour for: a negative one would leave a person grey.
  expect([...new Set(Array.from({ length: 64 }, (_, i) => avatarHue(`identified:test/user-${i}`)))].sort()).toEqual(Array.from({ length: AVATAR_HUES }, (_, i) => i));

  const twelve = Array.from({ length: 12 }, (_, i) => ({ name: `Person ${String.fromCharCode(65 + i)}` }));
  render(
    <>
      <Avatar name="Alice" title="Alice · Viewing now" present />
      <Avatar name="Olivier Lambert" off hollow size={24} src="/olivier.png" />
      <Avatar name="implement" actor={{ kind: "agent", run_id: "r", node_id: "n" }} src="/ignored.png" />
      <Avatar name="nightly" kind="trigger" />
      <AvatarStack people={[]} />
      <AvatarStack people={twelve.slice(0, 1)} />
      <AvatarStack people={twelve.slice(0, 3)} />
      <AvatarStack people={twelve} />
    </>,
  );
  // Eleven in all, each overlapping the one before in its stack; nobody makes no stack.
  expect([".d-av", ".d-av[data-stacked]", ".d-avstack"].map((part) => document.querySelectorAll(part).length)).toEqual([11, 4, 3]);
  const drawn = screen.getAllByRole("img").map((el) => {
    const { hue, ...data } = el.dataset;
    const inside = el.querySelector("img") ? "photo" : seen(el).join();
    return [`${el.getAttribute("aria-label")}:`, inside, hue ? "in a hue" : "neutral", ...Object.keys(data).filter((k) => !["size", "kind"].includes(k)), data.size].join(" ");
  });
  expect(screen.getAllByRole("img").filter((el) => el.title.split("\n").join(", ") !== el.getAttribute("aria-label")!.replace("9 more: ", ""))).toEqual([]);
  expect(drawn).toEqual([
    "Alice · Viewing now: A in a hue present 20",
    "Olivier Lambert: photo in a hue off hollow 24",
    "implement: <bot> neutral 20",
    "nightly: <zap> neutral 20",
    "Person A: PA in a hue 16",
    ...["Person A: PA in a hue 16", "Person B: PB in a hue stacked 16", "Person C: PC in a hue stacked 16"],
    ...["Person A: PA in a hue 16", "Person B: PB in a hue stacked 16", "Person C: PC in a hue stacked 16"],
    `9 more: ${twelve.slice(3).map((p) => p.name).join(", ")}: +9 neutral 16`,
  ]);
  expect(screen.getByRole("img", { name: /^9 more/ }).title.split("\n")).toEqual(twelve.slice(3).map((p) => p.name));
});
