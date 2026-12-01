import { create } from "zustand";
import { useEditStore } from "../../pipeline/store/editStore";
import { formatRunLink } from "./deepLink";

/**
 * The way back from a Pipeline opened by its deep link (`#/pipelines/<name>`,
 * MT-15): the editor shows « Back to <screen> » over the Pipeline's template
 * while it is the active tab, and the button goes back one entry in the
 * history, to the screen the link was followed from.
 *
 * `screen` is the label of the screen on show, as a surface declares it while
 * it is open (Stats: its tab, « Trust » say); `back` is the way back once a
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
  from?: string | null;
}

interface PipelineLinkReturnState {
  screen: string | null;
  back: PipelineLinkWayBack | null;
  returning: PipelineLinkWayBack | null;
}

export const usePipelineLinkReturn = create<PipelineLinkReturnState>(() => ({ screen: null, back: null, returning: null }));

/** Declare `label` as the screen on show, until the returned function is called. */
export function noteScreen(label: string): () => void {
  usePipelineLinkReturn.setState({ screen: label });
  return () => {
    if (usePipelineLinkReturn.getState().screen === label) usePipelineLinkReturn.setState({ screen: null });
  };
}

/** The text of the button back: « Back to Trust », or « Back » for a screen without a label. */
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
 * the Pipeline's template is still the one on show. A Run's tab comes back
 * through the Run's deep link, so the Run is selected as before. An entry
 * holding a link (`#/ext/trust/stats/tab/…`) is followed by its own route.
 */
export function restorePipelineReturn(): void {
  const { back, returning } = usePipelineLinkReturn.getState();
  const way = returning ?? back;
  forgetPipelineReturn();
  if (!way?.from || way.from === way.tabId || window.location.hash !== "") return;
  const edit = useEditStore.getState();
  if (edit.activeTabId !== way.tabId) return;
  const tab = edit.openTabs.find((t) => t.id === way.from);
  if (!tab) return;
  if (tab.runId) {
    window.history.replaceState(window.history.state, "", formatRunLink(tab.runId));
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  } else {
    edit.setActiveTab(tab.id);
  }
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
