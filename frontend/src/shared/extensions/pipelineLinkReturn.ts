import { create } from "zustand";
import { useEditStore } from "../../pipeline/store/editStore";
import { formatRunLink } from "./deepLink";
import { followInPlace } from "./linkFollowed";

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
 * was active when the link was followed (a Run's, another template's): an
 * entry the link was followed from that holds no link of its own (a
 * document's tab has no address) shows that tab again
 * (`restorePipelineReturn`). `returning` is the way back « Back » took, until
 * the history reaches the entry behind. `pending` is the screen to show again
 * over the entry reached (`at`), once its Sélection is the one on show.
 */
export interface PipelineLinkWayBack {
  tabId: string;
  label: string | null;
  /** The deep link that shows the screen `label` names again. */
  link?: string | null;
  from?: string | null;
  /** The address of the entry the link was followed from: the screen comes back there only. */
  at?: string;
  /**
   * The link's own address, when the app did not follow it (an `<a href>`,
   * `location.hash`): the entry it was followed from is then the one the
   * browser left for it (`arrivedFrom`), `at` (the Sélection's address) when
   * the browser did not say.
   */
  followedLink?: string;
}

/** The address the browser last left for `hash`, `null` when it did not say. */
export type ArrivedFrom = (hash: string) => string | null;

/** A screen a Pipeline link can return to: its label, and the deep link that shows it again. */
export interface LinkedScreen {
  label: string;
  link: string;
}

/** A screen to show again through its deep link, over the entry `at` of the history. */
export interface PendingScreen {
  link: string;
  at: string;
}

interface PipelineLinkReturnState {
  screen: LinkedScreen | null;
  back: PipelineLinkWayBack | null;
  returning: PipelineLinkWayBack | null;
  pending: PendingScreen | null;
}

const EMPTY: PipelineLinkReturnState = { screen: null, back: null, returning: null, pending: null };

export const usePipelineLinkReturn = create<PipelineLinkReturnState>(() => EMPTY);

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

/**
 * Forget the way back (it was taken, or the person went elsewhere: a new
 * Sélection pushes its address, `writeAddress`).
 */
export function forgetPipelineReturn(): void {
  const { back, returning } = usePipelineLinkReturn.getState();
  if (back || returning) usePipelineLinkReturn.setState({ back: null, returning: null });
}

/**
 * The history left the Pipeline a link opened from the app (« Back », the
 * browser's Back, or any other link): forget the way back and, on the entry
 * the link was followed from (`at`; for a link the browser followed, the
 * address it left for the link, `arrivedFrom`: a node's link under Stats
 * included), show again the screen it was followed from. The entry reached holds the Sélection's
 * address (ADR « l'adresse suit la Sélection »), whose own route selects it
 * again (the Run, the other template, the home). A screen declared with its
 * link (Stats on an extension's tab) keeps nothing in the URL: it is left
 * `pending`, and its link is followed once that Sélection is on show
 * (`showPendingScreen`), so the route's selection does not close it. An entry
 * holding no link while the template still covers it (a document's tab, which
 * has no address) shows that tab again, or the Run's through its deep link.
 */
export function restorePipelineReturn(arrivedFrom: ArrivedFrom): void {
  const { back, returning } = usePipelineLinkReturn.getState();
  const way = returning ?? back;
  forgetPipelineReturn();
  if (!way) return;
  const at = window.location.hash;
  // Another link followed from the template, or « Forward »: not the way back.
  const entry = (way.followedLink !== undefined ? arrivedFrom(way.followedLink) : null) ?? way.at;
  if (entry !== undefined && at !== entry) return;
  const edit = useEditStore.getState();
  if (at === "" && edit.activeTabId === way.tabId) {
    const tab = way.from && way.from !== way.tabId ? edit.openTabs.find((t) => t.id === way.from) : undefined;
    if (tab && !tab.runId) edit.setActiveTab(tab.id);
    const link = way.link ?? (tab?.runId ? formatRunLink(tab.runId) : null);
    if (link) followInPlace(link);
    return;
  }
  if (way.link) usePipelineLinkReturn.setState({ pending: { link: way.link, at } });
}

/**
 * Show the `pending` screen again once the entry it waits on shows the
 * Sélection `address` (`shows`: whether the address bar says it). The address
 * bar gone elsewhere meanwhile drops it.
 */
export function showPendingScreen(address: string, shows: (hash: string, address: string) => boolean): void {
  const pending = usePipelineLinkReturn.getState().pending;
  if (!pending) return;
  const hash = window.location.hash;
  if (hash !== pending.at) {
    usePipelineLinkReturn.setState({ pending: null });
    return;
  }
  if (!shows(hash, address)) return;
  usePipelineLinkReturn.setState({ pending: null });
  followInPlace(pending.link);
}

/** Forget everything (tests). */
export function resetPipelineReturn(): void {
  usePipelineLinkReturn.setState(EMPTY);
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
