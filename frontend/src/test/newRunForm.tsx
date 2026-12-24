import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useEffect, useState } from "react";
import { afterEach, beforeEach, expect, vi } from "vitest";
import { useEditStore } from "../pipeline/store/editStore";
import NewRunModal from "../run/components/NewRunModal";
import type { OpenIntent } from "../run/model/openIntent";
import { useRunCreationRightsStore } from "../run/store/runCreationRightsStore";
import type { RunNewContext, SectionProps } from "../shared/extensions/contract";
import { hostReactMajor } from "../shared/extensions/shared";
import { resetExtensions, setBundleLoader } from "../shared/extensions/store";
import { resetToasts, useToasts } from "../shared/ui/toast";
import { useRecentReposStore } from "../stores/recentReposStore";
import { settle } from "./daemon";
import { launchDaemon, type LaunchDaemon, local, remote } from "./launchDaemon";
import { seen } from "./seen";

/** The New Run form open over a daemon in memory, and the hands on it: what the scenarios of `run/newRun*.test.tsx` share. */
export const SHOP = "/home/me/shop";
export const API = "/home/me/api";
export const DOCS = "/home/me/docs";
export const BLOG = "/home/me/blog";
export const REPOS = {
  [SHOP]: { branches: [local("main", { head: true }), local("fix/x"), remote("origin/dev")] },
  [API]: { branches: [local("develop"), local("main"), remote("origin/next")] },
  [DOCS]: { branches: [local("trunk")] },
  [BLOG]: { branches: [local("trunk")] },
};
export let daemon: LaunchDaemon;
export const start = (seed: Parameters<typeof launchDaemon>[0] = {}) => (daemon = launchDaemon({ repos: REPOS, ...seed }));
export const [onClose, onCreated, onTriggerSaved] = [vi.fn(), vi.fn(), vi.fn()];
/** Around each scenario: nothing kept from the one before, no request the daemon does not know. */
export function aroundEachForm() {
  beforeEach(() => {
    localStorage.clear();
    onClose.mockClear();
    onCreated.mockClear();
    onTriggerSaved.mockClear();
    useRecentReposStore.setState(useRecentReposStore.getInitialState());
    useRunCreationRightsStore.setState(useRunCreationRightsStore.getInitialState());
  });
  afterEach(() => {
    cleanup();
    resetExtensions();
    resetToasts();
    useEditStore.setState(useEditStore.getInitialState());
    expect(daemon.unknown).toEqual([]);
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });
}
export const settled = async () => (await settle(20), await settle(500), settle(20));
interface Props { openIntent?: OpenIntent; onManageStagingProfiles?: () => void; repoExplorerStartPath?: string }
/** Open the form, as the app does: it stays mounted, closed or not. */
export async function open(props: Props = {}) {
  const ui = (open: boolean, more: Props = {}) => <NewRunModal open={open} onClose={onClose} onCreated={onCreated} onTriggerSaved={onTriggerSaved} {...props} {...more} />;
  // The app reads the recent repositories, not the form.
  await act(async () => void useRecentReposStore.getState().refresh());
  const view = render(ui(true));
  await settled();
  return {
    close: async () => (view.rerender(ui(false)), settled()),
    reopen: async (more: Props = {}) => (view.rerender(ui(true, more)), settled()),
  };
}
/** The control of the row labelled `name`: what it shows, its help with `titles`. */
export function row(name: string, titles = false): string[] {
  const label = [...document.querySelectorAll(".ln-row__label")].find((el) => el.textContent === name);
  return label ? seen(label.nextElementSibling!, { titles }) : ["(no row)"];
}
export const shown = (name: string) => row(name).join(" ");
export const repo = () => screen.getByRole("textbox", { name: "Target repository" }) as HTMLInputElement;
export const typeRepo = async (path: string) => (fireEvent.change(repo(), { target: { value: path } }), settled());
export const prompt = () => screen.getByTestId("input-textarea") as HTMLTextAreaElement;
export const say = (text: string) => fireEvent.change(prompt(), { target: { value: text } });
export const press = async (testId: string | RegExp) => (fireEvent.click(screen.getByTestId(testId)), settled());
export const tick = async (name: string) => (fireEvent.click(screen.getByRole("checkbox", { name })), settled());
export const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** The list open by the name `name`, and a row of the open list. */
export const list = (name: string) => seen(screen.getByRole("listbox", { name }), { titles: true });
export const pick = async (name: string | RegExp) => (fireEvent.mouseDown(screen.getByRole("option", { name })), settled());
export const choose = async (testId: string, value: string) => (fireEvent.change(screen.getByTestId(testId), { target: { value } }), settled());
export const footer = () => screen.getByTestId("new-run-summary").textContent;
/** What the app says besides the form, and what the form says over its button. */
export const toasts = () => useToasts.getState().toasts.map((toast) => toast.message);
export const refusal = () => document.querySelector(".d-frame__alert")?.textContent ?? null;
/** Whether Run may be pressed, and why not when the form says it. */
export const run = () => {
  const button = screen.getByTestId("launch-button") as HTMLButtonElement;
  const why = document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent;
  return button.disabled ? `off${why ? `: ${why}` : ""}` : "on";
};
export const posted = () => daemon.state.launched;
export const asked = (route: RegExp) => daemon.asked(route).map((line) => { const [head, ...body] = line.split(" {"); return body.length ? [head, JSON.parse(`{${body.join(" {")}`)] : head; });
export const pickBranch = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name: "Source branch" }));
  fireEvent.mouseDown(screen.getAllByTestId("source-branch-option").find((o) => o.dataset.branch === name)!);
  await settled();
};
export const pickProject = async (name: string) => {
  fireEvent.click(screen.getByTestId("project-combobox"));
  fireEvent.mouseDown(screen.getByRole("option", { name: new RegExp(name) }));
  await settled();
};
export const pickPipeline = async (id: string) => (await press("pipeline-select"), press(`pipeline-select-option-${id}`));
export const file = (name: string, type: string, size: number) => new File([new Uint8Array(size)], name, { type });
export const drop = async (files: File[], on: "drop" | "paste" | "pick" = "pick") => {
  if (on === "pick") fireEvent.change(screen.getByTestId("image-file-input"), { target: { files } });
  if (on === "drop") fireEvent.drop(screen.getByTestId("image-drop-zone"), { dataTransfer: { files } });
  if (on === "paste") fireEvent.paste(prompt(), { clipboardData: { files } });
  await settle(400);
};
export const TOOL = "https://example.com/acme/tool.git";
export const CLONE = "/home/me/pdo/repos/tool";
export const cloneJob = (state: string, over = {}) => ({ id: "c1", url: TOOL, path: CLONE, project_ids: [], state, reused: false, progress: null, error: null, ...over });
/** Two extensions with a section in New Run: each says what it is handed; `shop` also provides, saves and cancels. */
export function serveSections() {
  const heard: string[] = [];
  const extension = (id: string) => ({
    id, name: id, version: "1.0.0",
    ui: { bundle_url: `/ext/${id}/ui.js`, react_major: hostReactMajor(), ui_module_major: null, commands: [], locations: [], contributions: [{ location: "run/new", id: "s", label: id, type: "section", component: id }] },
  });
  resetExtensions();
  daemon.on("GET /ext", [extension("shop"), extension("other")]);
  const said = (context: RunNewContext) => <p data-testid={`ext-${context.location}`}>{JSON.stringify(context)}</p>;
  setBundleLoader(async () => ({
    shop: function Shop({ form, context }: SectionProps<RunNewContext>) {
      const [draft] = useState((context.prefill as { ticket?: string } | undefined)?.ticket ?? null);
      useEffect(() => form?.provide?.(() => {
        if (draft === "broken") throw new Error("Pick a ticket first");
        return draft ? { ticket: draft } : undefined;
      }), [form, draft]);
      useEffect(() => form?.onSave?.((saved) => void heard.push(`saved ${JSON.stringify(saved)}`)), [form]);
      useEffect(() => form?.onCancel?.(() => void heard.push("cancelled")), [form]);
      return <div data-testid="shop">{said(context)}</div>;
    },
    other: ({ context }: SectionProps<RunNewContext>) => <div data-testid="other">{said(context)}</div>,
  }));
  return { heard, handed: (id: string) => JSON.parse(screen.getByTestId(id).textContent!) as RunNewContext };
}
