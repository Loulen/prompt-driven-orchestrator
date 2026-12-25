/** The sections extensions add to a form of the app: they save, cancel and give their values with it (ADR-0081, API 0.9). */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import ExtensionPanels from "../../settings/components/settingsSurface/ExtensionPanels";
import { fakeDaemon, settle } from "../../test/daemon";
import { anExtension, at, serveExtensions } from "../../test/extension";
import { seen } from "../../test/seen";
import type { UiContribution } from "../generated/UiContribution";
import type { EntityContext, SectionProps } from "./contract";
import ExtensionSections from "./ExtensionSections";
import { sectionSaveError, useSectionForm, type SectionFormHost } from "./sectionForm";
import { resetExtensions } from "./store";

let daemon: ReturnType<typeof fakeDaemon>;
let log: unknown[];
let host: SectionFormHost;
beforeEach(() => {
  daemon = fakeDaemon();
  log = [];
  vi.spyOn(console, "warn").mockImplementation((...said) => void log.push(["warn", said[0]]));
});
afterEach(() => {
  cleanup();
  resetExtensions();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A section whose draft is typed; it registers again at each keystroke, as a real one does. */
const Draft = ({ entity, form, context, extension }: SectionProps) => {
  const [draft, setDraft] = useState("");
  useEffect(() => {
    if (!form) return undefined;
    const offs = [form.onSave((saved) => void log.push(["save", extension.id, draft, saved.id])), form.onCancel(() => void log.push(["cancel", extension.id, draft])), form.provide?.(() => (draft ? { [extension.id]: draft } : undefined))];
    return () => offs.forEach((off) => off?.());
  }, [form, draft, extension.id]);
  return <input aria-label={`${extension.id} for ${entity?.name}, ${(context as { more?: string }).more ?? "nothing more"}${form ? "" : ", no form"}`} value={draft} onChange={(e) => setDraft(e.target.value)} />;
};
const bundle = {
  Draft,
  Refuses: ({ form }: SectionProps) => {
    useEffect(() => form?.onSave(() => Promise.reject(new Error("not this one"))), [form]);
    useEffect(() => form?.onCancel(() => { throw new Error("cancel broke"); }), [form]);
    useEffect(() => form?.onCancel(() => Promise.reject(new Error("cancel broke later"))), [form]);
    return "refuses";
  },
  Lists: ({ form }: SectionProps) => (useEffect(() => form?.provide?.(() => Promise.resolve({ more: true })), [form]), "gives more"),
  Text: ({ form }: SectionProps) => (useEffect(() => form?.provide?.(() => "a text"), [form]), "gives a text"),
  Picks: ({ form }: SectionProps) => (useEffect(() => form?.provide?.(() => Promise.reject(new Error("pick a task first"))), [form]), "wants a task"),
  Boom: () => { throw new Error("boom"); },
};
const PROJECT = { kind: "project", id: null, name: "Shop", attributes: {} };
const EXTRA = { entity: PROJECT };
const EXTRA_OF = { first: { more: "its own value" } };
function Form({ location = "project/edit", bare = false }: { location?: "project/edit" | "run/info"; bare?: boolean }) {
  const sections = useSectionForm();
  useEffect(() => void (host = sections), [sections]);
  return <ExtensionSections location={location} extra={EXTRA} extraOf={EXTRA_OF as never} form={bare ? undefined : sections.form} />;
}
const section = (id: string, component = "Draft", more: object = {}): UiContribution => at("project/edit", "section", id, { component, ...more });
async function open(sections: Record<string, UiContribution[]>, ui = <Form />, icon?: string) {
  serveExtensions(daemon, Object.entries(sections).map(([id, own]) => anExtension(id, own, { icon })), Object.fromEntries(Object.keys(sections).map((id) => [id, bundle])));
  const view = render(ui);
  await settle();
  return view;
}
const outcome = (work: Promise<unknown>) => work.then((value) => value ?? "done", sectionSaveError);
const SAVED: EntityContext = { kind: "project", id: "p-new", attributes: {} };

it("each section shows under its label and its extension, and saves with the form, in the order of the screen", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  const load = vi.fn(async () => SAVED);
  const { container } = await open({ first: [section("attach"), section("hidden", "Draft", { when: { has: "nothing" } }), section("broken", "Boom")], second: [section("rights")] });
  expect(seen(container, { titles: true })).toEqual([
    "attachF‹attach · First›",
    "{first for Shop, its own value: ()}",
    "brokenF‹broken · First›",
    "This element of the extension first failed.",
    "rightsS‹rights · Second›",
    "{second for Shop, nothing more: ()}",
  ]);
  // Typing in the first registers it again: it still saves first.
  fireEvent.change(screen.getByLabelText(/^second/), { target: { value: "b" } });
  fireEvent.change(screen.getByLabelText(/^first/), { target: { value: "a" } });
  log = [];
  expect([await outcome(host.save(load)), await outcome(host.save(SAVED)), load.mock.calls.length, await host.provided()]).toEqual(["done", "done", 1, { first: { first: "a" }, second: { second: "b" } }]);
  host.cancel();
  expect(log).toEqual([["save", "first", "a", "p-new"], ["save", "second", "b", "p-new"], ["save", "first", "a", "p-new"], ["save", "second", "b", "p-new"], ["cancel", "first", "a"], ["cancel", "second", "b"]]);
});

it("a section that refuses stops the save there and says why, and never a cancel", async () => {
  await open({ first: [section("one")], second: [section("two", "Refuses")], third: [section("three")] });
  const save = await outcome(host.save(SAVED));
  host.cancel();
  await settle();
  expect([save, sectionSaveError("a word"), log]).toEqual([
    "An extension section could not save: not this one",
    "An extension section could not save: a word",
    [["save", "first", "", "p-new"], ["cancel", "first", ""], ["warn", "an extension section failed on cancel"], ["cancel", "third", ""], ["warn", "an extension section failed on cancel"]],
  ]);
});

it("gives the form each extension's values, one extension's together, or the reason one is not ready", async () => {
  await open({ first: [section("draft"), section("silent"), section("list", "Lists")], second: [section("text", "Text"), section("none")] });
  fireEvent.change(screen.getAllByLabelText(/^first/)[0], { target: { value: "T-1" } });
  expect(await host.provided()).toEqual({ first: { first: "T-1", more: true }, second: "a text" });
  cleanup();
  resetExtensions();
  await open({ first: [section("draft"), section("task", "Picks")] });
  await expect(host.provided()).rejects.toThrow("pick a task first");
});

it("without a section the form saves alone, reading nothing back; a panel without a save has no form", async () => {
  const load = vi.fn(async () => SAVED);
  const { container } = await open({ first: [at("run/info", "section", "note", { component: "Draft" })] });
  expect([container.textContent, await outcome(host.save(load)), load.mock.calls.length, await host.provided()]).toEqual(["", "done", 0, {}]);
  cleanup();
  const panel = render(<Form location="run/info" bare />);
  await settle();
  expect(seen(panel.container)).toEqual(["noteF", "{first for Shop, its own value, no form: ()}"]);
});

/** Another drawing at each run: the page keeps those it has loaded. */
let drawing = 0;

it("in the Settings, a section stands under its own head, with the extension it comes from and its icon, saves by itself, and fails alone", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  const drawn: string[] = [];
  vi.stubGlobal("Image", class { set src(url: string) { drawn.push(url); } });
  const logo = `/ext/first/head-${++drawing}.svg`;
  await open({ first: [at("settings", "section", "keys", { component: "Draft", label: "Keys" }), at("settings", "section", "later", { component: "Draft", when: { has: "run" } }), at("settings", "section", "broken", { component: "Boom" })] }, <ExtensionPanels active onOpenPage={() => {}} onOpenScreen={() => {}} />, logo);
  expect([[...new Set(drawn)], seen(screen.getByTestId("extension-settings-first:broken")).at(-1)]).toEqual([[logo], "This element of the extension first failed."]);
  expect(seen(screen.getByTestId("extension-settings-first:keys"), { titles: true })).toEqual(["Keys", "<zap: Saved at once>‹Saved at once› F First‹Added by the extension First 1.0.0›", "{first for undefined, nothing more, no form: ()}"]);
  expect(screen.queryByTestId("extension-settings-first:later")).toBeNull();
});

it("draws the extension's icon beside the label once it is there, its first letter before and when it is not", async () => {
  const images: { src: string; onload?: () => void; onerror?: () => void }[] = [];
  vi.stubGlobal("Image", class { constructor() { images.push(this as never); } });
  const [there, gone] = [`/ext/first/logo-${++drawing}.svg`, `/ext/first/gone-${drawing}.svg`];
  const { unmount } = await open({ first: [section("attach")] }, <Form />, there);
  const icon = () => screen.getByRole("img", { name: "First" }).innerHTML.replace(/ (class|aria-hidden|data-testid)="[^"]*"/g, "");
  const got = [images.map((i) => i.src), icon()];
  images[0].onload!();
  await settle();
  got.push(icon());
  unmount();
  resetExtensions();
  await open({ first: [section("attach")] }, <Form />, gone);
  images[1].onerror!();
  await settle();
  got.push(icon());
  expect(got).toEqual([
    [there],
    "<span style=\"width: 11px; height: 11px;\">F</span>",
    `<span style="width: 11px; height: 11px; mask: url(&quot;${there}&quot;) center / contain no-repeat; -webkit-mask: url(&quot;${there}&quot;) center / contain no-repeat;"></span>`,
    "<span style=\"width: 11px; height: 11px;\">F</span>",
  ]);
});
