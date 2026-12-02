import { create } from "zustand";
import { useEditStore } from "../../pipeline/store/editStore";
import { formatRunLink } from "./deepLink";

/**
 * The way back from a Pipeline opened by its deep link (`#/pipelines/<name>`):
 * the editor shows « Back to <screen> » over the Pipeline's template
 * while it is the active tab, and the button goes back one entry in the
 * history, to the screen the link was followed from.
 *
 * `screen` is the screen on show, as a surface declares it while it is open:
 * its label and the deep link that shows it again (Stats: an extension's tab,
 * « Panel » say, and its `#/ext/<extension>/stats/tab/<path>`). A screen
 * without such a link declares nothing: the core could not bring it back, so
 * the button says « Back » alone. `back` is the way back once a
 * link opened a Pipeline from the app, `null` when the address bar opened it
 * on load (no screen of the app behind it). `from` is the editor's tab that
 * was active when the link was followed (a Run's, another template's): the
 * entry the link was followed from may hold no link of its own (the app keeps
 * no Run in its URL), so going back to it shows that tab again
 * (`restorePipelineReturn`). `returning` is the way back « Back » took, until
 * the history reaches the entry behind.
 */
export interface PipelineLinkWayBack {
  tabId: string;
  label: string | null;
  /** The deep link that shows the screen `label` names again. */
  link?: string | null;
  from?: string | null;
}

/** A screen a Pipeline link can return to: its label, and the deep link that shows it again. */
export interface LinkedScreen {
  label: string;
  link: string;
}

interface PipelineLinkReturnState {
  screen: LinkedScreen | null;
  back: PipelineLinkWayBack | null;
  returning: PipelineLinkWayBack | null;
}

export const usePipelineLinkReturn = create<PipelineLinkReturnState>(() => ({ screen: null, back: null, returning: null }));

/** Declare the screen `label`, shown again by `link`, as the one on show, until the returned function is called. */
export function noteScreen(label: string, link: string): () => void {
  const screen = { label, link };
  usePipelineLinkReturn.setState({ screen });
  return () => {
    if (usePipelineLinkReturn.getState().screen === screen) usePipelineLinkReturn.setState({ screen: null });
  };
}

/** The text of the button back: « Back to Panel », or « Back » when no screen was declared. */
export function backLabel(label: string | null): string {
  return label ? `Back to ${label}` : "Back";
}

/** Forget the way back (it was taken, or the person went elsewhere). */
export function forgetPipelineReturn(): void {
  const { back, returning } = usePipelineLinkReturn.getState();
  if (back || returning) usePipelineLinkReturn.setState({ back: null, returning: null });
}

/**
 * The history left the Pipeline a link opened from the app (« Back », the
 * browser's Back, or any other link): forget the way back and, when the entry
 * reached holds no link (the screen the link was followed from, as the app
 * keeps it without one), show again the editor's tab that was active then, if
 * the Pipeline's template is still the one on show. A screen declared with
 * its link (Stats on an extension's tab) comes back through that link; a Run's
 * tab through the Run's deep link, so the Run is selected as before. An entry
 * holding a link (`#/ext/demo/stats/tab/…`) is followed by its own route.
 */
export function restorePipelineReturn(): void {
  const { back, returning } = usePipelineLinkReturn.getState();
  const way = returning ?? back;
  forgetPipelineReturn();
  if (!way || window.location.hash !== "") return;
  const edit = useEditStore.getState();
  if (edit.activeTabId !== way.tabId) return;
  const tab = way.from && way.from !== way.tabId ? edit.openTabs.find((t) => t.id === way.from) : undefined;
  if (tab && !tab.runId) edit.setActiveTab(tab.id);
  const link = way.link ?? (tab?.runId ? formatRunLink(tab.runId) : null);
  if (link) followFromHere(link);
}

/** Follow `link` from the entry on show, without a new one. */
function followFromHere(link: string): void {
  window.history.replaceState(window.history.state, "", link);
  window.dispatchEvent(new HashChangeEvent("hashchange"));
}

/** Forget everything (tests). */
export function resetPipelineReturn(): void {
  usePipelineLinkReturn.setState({ screen: null, back: null, returning: null });
}

/**
 * « Back to <screen> » for the editor's toolbar: its text and its gesture
 * (go back one entry in the history, where `restorePipelineReturn` shows the
 * screen the link was followed from), while the
 * template a Pipeline link opened from the app is the active tab; `null`
 * otherwise.
 */
export function usePipelineLinkBack(): { label: string; back: () => void } | null {
  const way = usePipelineLinkReturn((s) => s.back);
  const activeTabId = useEditStore((s) => s.activeTabId);
  if (!way || way.tabId !== activeTabId) return null;
  return {
    label: backLabel(way.label),
    back: () => {
      usePipelineLinkReturn.setState({ back: null, returning: way });
      window.history.back();
    },
  };
}
