import { useEffect, useRef } from "react";
import { useFrontAsked } from "../pipeline/store/useFrontAsked";
import { DEEP_LINK_PREFIX, formatDeepLink, formatNodeLink, parsePipelineLink, parseRunTarget, usePages, type PipelineTarget } from "../shared/extensions/deepLink";
import { forgetPipelineReturn } from "../shared/extensions/pipelineLinkReturn";
import { toast } from "../shared/ui/toast";
import { addressShows, isBareAddress } from "./selection";
import { listenToAddress } from "./addressListener";

/** Point the address bar at `address` (`""`: the bare address), as a new entry or in place. */
export function writeAddress(address: string, mode: "push" | "replace"): void {
  const { pathname, search } = window.location;
  const next = address || `${pathname}${search}`;
  if (mode === "push") {
    // A new Sélection, chosen in the app: a way back from a Pipeline link no longer leads anywhere.
    forgetPipelineReturn();
    window.history.pushState(window.history.state, "", next);
  }
  else window.history.replaceState(window.history.state, "", next);
}

/**
 * Give the address bar back, in place, to what is on screen (a link unknown, or
 * given up): the extension page still open, else the Sélection's `address`.
 */
export function giveAddressBack(address: string): void {
  const open = usePages.getState().open;
  writeAddress(open ? formatDeepLink(open.extension, open.location, open.path) : address, "replace");
}

/**
 * A node picked in the Mode Chat's thread or Path names itself in the address
 * (`#/runs/<run>/nodes/<node>`), as a new entry: « Back » gives the node read
 * before back, not the page before the Run. The entry left is first made to
 * name the node it showed (`from`), so « Back » returns to it, not to the
 * Run's landing nor to a node the address named before (a canvas pick does
 * not write it). Nothing is written when the node does not change.
 */
export function writeNodeAddress(runId: string, from: string | null, to: string): void {
  if (from === to) return;
  const shown = parseRunTarget(window.location.hash);
  if (from && shown?.runId === runId && shown.nodeId !== from) writeAddress(formatNodeLink(runId, from), "replace");
  writeAddress(formatNodeLink(runId, to), "push");
}

/**
 * The address follows the Sélection (ADR « l'adresse suit la Sélection »): a
 * new Sélection pushes its address, so « Back » gives the one before back. An
 * extension page on screen owns the address meanwhile (`#/ext/…`); once it
 * closes, the address of the Sélection under it takes its place, in place.
 * Nothing is written while the Sélection stays put: a link pasted in the
 * address bar is still being followed. The tab in front asked for again (a
 * page's included) gives that link up: its address takes the link's place
 * (CORE-706).
 */
export function useAddressFollowsSelection(address: string, pageOwnsAddress: boolean): void {
  const frontAsked = useFrontAsked();
  const last = useRef<{ address: string; pageOwnsAddress: boolean; frontAsked: number } | null>(null);
  useEffect(() => {
    const previous = last.current;
    last.current = { address, pageOwnsAddress, frontAsked };
    if (previous === null || pageOwnsAddress) return;
    const moved = previous.address !== address;
    const pageClosed = previous.pageOwnsAddress;
    const askedAgain = previous.frontAsked !== frontAsked;
    if (!moved && !pageClosed && !askedAgain) return;
    const hash = window.location.hash;
    if (addressShows(hash, address)) return;
    // A page closed by a link toward a Run or a Pipeline: that link is being
    // followed, and its Sélection will say it. Only the page's own trace goes.
    if (!moved && !askedAgain && !isBareAddress(hash) && !hash.startsWith(DEEP_LINK_PREFIX)) return;
    writeAddress(address, moved ? "push" : "replace");
  }, [address, pageOwnsAddress, frontAsked]);
}

/**
 * Follow the links of the Sélection the Run links leave to others (`useRunLink`):
 * `#/pipelines/<scope>/<id>` opens that Pipeline (`openPipeline` says whether it
 * exists; an unknown one opens the home with an error toast), and the bare
 * address brought back by « Back » or « Forward » is the home.
 */
export function useSelectionLinks({
  openPipeline,
  goHome,
  address,
}: {
  openPipeline: (target: PipelineTarget) => Promise<boolean>;
  goHome: () => void;
  /** The address of the Sélection now. */
  address: string;
}): void {
  const openRef = useRef(openPipeline);
  const homeRef = useRef(goHome);
  const addressRef = useRef(address);
  useEffect(() => {
    openRef.current = openPipeline;
    homeRef.current = goHome;
    addressRef.current = address;
  }, [openPipeline, goHome, address]);

  useEffect(() => {
    // Only the last link followed counts: a late answer for an earlier one is dropped.
    let latest = 0;
    const follow = async (event?: Event) => {
      const hash = window.location.hash;
      const target = parsePipelineLink(hash);
      if (target) {
        const attempt = ++latest;
        let opened = false;
        let failure: string | null = null;
        try {
          opened = await openRef.current(target);
        } catch (cause) {
          failure = cause instanceof Error ? cause.message : String(cause);
        }
        if (attempt !== latest || window.location.hash !== hash) return;
        if (opened) return;
        toast(
          failure === null
            ? `Pipeline “${target.id}” (${target.scope}) not found: this link can't be opened.`
            : `Pipeline “${target.id}” can't be opened: ${failure}`,
          "error",
        );
        homeRef.current();
        writeAddress("", "replace");
        return;
      }
      // On load, the bare address is already the home; afterwards, it brings it back.
      if (event && isBareAddress(hash) && !isBareAddress(addressRef.current)) {
        ++latest;
        homeRef.current();
      }
    };
    void follow();
    const stop = listenToAddress(follow);
    return () => {
      latest = -1;
      stop();
    };
  }, []);
}
