import { create } from "zustand";
import { useEditStore } from "../../pipeline/store/editStore";

/**
 * The way back from a Pipeline opened by its deep link (`#/pipelines/<name>`,
 * MT-15): the editor shows « Back to <screen> » over the Pipeline's template
 * while it is the active tab, and the button goes back one entry in the
 * history, to the screen the link was followed from.
 *
 * `screen` is the label of the screen on show, as a surface declares it while
 * it is open (Stats: its tab, « Trust » say); `back` is the way back once a
 * link opened a Pipeline from the app, `null` when the address bar opened it
 * on load (no screen of the app behind it).
 */
interface PipelineLinkReturnState {
  screen: string | null;
  back: { tabId: string; label: string | null } | null;
}

export const usePipelineLinkReturn = create<PipelineLinkReturnState>(() => ({ screen: null, back: null }));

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
  if (usePipelineLinkReturn.getState().back) usePipelineLinkReturn.setState({ back: null });
}

/** Forget everything (tests). */
export function resetPipelineReturn(): void {
  usePipelineLinkReturn.setState({ screen: null, back: null });
}

/**
 * « Back to <screen> » for the editor's toolbar: its text and its gesture
 * (forget the way back, then go back one entry in the history), while the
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
      forgetPipelineReturn();
      window.history.back();
    },
  };
}
