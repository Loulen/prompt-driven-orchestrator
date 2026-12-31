import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { fetchPipelines } from "../../pipeline/api/pipelines";
import { fetchProjects } from "../../workspace/api/projects";
import type { Project } from "../../workspace/model/project";
import { pickDefaultBranch } from "../../workspace/model/branchSelect";
import { useBranchList } from "../../workspace/store/useBranchList";
import type { PipelineListEntry } from "../../shared/generated/PipelineListEntry";

/**
 * Window bus fired when what the launch forms offer may have changed: a Projet
 * created, edited or deleted, or a Pipeline's validation changed (the daemon's
 * `project_changed` and `pipeline_validation_changed`, relayed by the App). An open
 * form reads its Pipelines and Projets again, so its sections follow without a
 * reload.
 */
export const LAUNCH_OFFER_CHANGED = "pdo:launch-offer-changed";

export function announceLaunchOfferChanged() {
  window.dispatchEvent(new Event(LAUNCH_OFFER_CHANGED));
}

/**
 * What a Run/Trigger can be launched AGAINST (#359): the target repo's branches and the
 * pipelines the instance serves. Both are lists the daemon owns, so both live here,
 * behind the same hook the New Run modal drives.
 *
 * Branch loading is *called*, not reactive: `useRepoValidation` owns the debounce and the
 * verdict, and hands the validated path over once — `loadBranches` on a valid repo,
 * `clearBranches` on an invalid one. The verdict no longer waits for the list (CORE-515):
 * a Run may launch while it loads, and then goes without `source_branch`, from the
 * repository's default branch. So the held branch is never one of ANOTHER repository,
 * not even for the time a list takes to land (`branchRepo`, the #454 shape).
 *
 * #802/ADR-0070: loading a repo's branches also FETCHES its remotes. The écart amont the
 * form shows is only worth the date it carries, and "the last time the operator happened
 * to fetch" is not a date the form can defend. `useBranchList` owns the fetch and its
 * races; what stays here is the SELECTION — which repo's branch is held, and when it is
 * re-seeded.
 */
export function useLaunchTargets(
  open: boolean,
  /**
   * The branch the Projet of the launch fixes for a repository, if any (ADR-0117): the daemon reads the
   * default branche source from it.
   */
  fixedBranchOf: (repoPath: string) => string | undefined = () => undefined,
) {
  const [pipelines, setPipelines] = useState<PipelineListEntry[]>([]);
  // The Projets, to know which one owns the chosen repository and so which
  // Pipelines head the menu (CONTEXT.md « Pipeline validé »). `null` until the
  // first answer: a selection must not be judged « not offered » against a list
  // that has not arrived yet.
  const [projects, setProjects] = useState<Project[] | null>(null);
  const [selectedPipelineId, setSelectedPipelineId] = useState("");
  // Whether the held pipeline is the user's choice (picked in the menu, or the
  // edited Trigger's) rather than the form's default. Only a choice is kept; a
  // default follows the menu.
  const [pipelineChosen, setPipelineChosen] = useState(false);
  const [sourceBranch, setSourceBranchState] = useState("");
  // The same value, read by `loadBranches` at the time it runs rather than through
  // the closure of the render that created it.
  const heldBranch = useRef("");
  const holdSourceBranch = useCallback((branch: string) => {
    heldBranch.current = branch;
    setSourceBranchState(branch);
  }, []);
  // The repository the held branch was chosen or seeded for, and the one whose
  // list was last asked for: a pick in the field is about that one.
  const branchRepo = useRef<string | null>(null);
  const listedRepo = useRef<string | null>(null);
  // The branch held when the field switched to `listedRepo`, judged by every load of
  // it until one lands (a Projet's re-seed can overlap the first one, CORE-380).
  const heldAtSwitch = useRef("");
  // Only the latest load touches the selection.
  const loadSeq = useRef(0);
  const {
    branches,
    defaultSource,
    loading: branchesLoading,
    lastFetchAt,
    fetchError,
    unreadRemotes,
    fetching,
    load,
    refetch: refetchRemotes,
    reread: rereadBranches,
    fastForward,
    clear,
  } = useBranchList();

  const clearBranches = useCallback(() => {
    clear();
    branchRepo.current = null;
    listedRepo.current = null;
    holdSourceBranch("");
  }, [clear, holdSourceBranch]);

  /** A branch picked in the field, for the repository whose list it shows. */
  const setSourceBranch = useCallback((branch: string) => {
    branchRepo.current = listedRepo.current;
    holdSourceBranch(branch);
  }, [holdSourceBranch]);

  /** A branch saved with `repo` (a Trigger edit): it survives that repo's first list. */
  const seedSourceBranch = useCallback((repo: string, branch: string) => {
    branchRepo.current = repo.trim();
    holdSourceBranch(branch);
  }, [holdSourceBranch]);

  // The default the field was last seeded with: still held, it is no choice
  // of the person's, and a new default (the Projet changed) replaces it.
  const seededDefault = useRef<string | null>(null);

  const loadBranches = useCallback(
    async (repoPath: string) => {
      const seq = ++loadSeq.current;
      // CORE-515: until this repo's list lands, the field holds nothing, so a launch
      // meanwhile goes from the default branch rather than another repo's branch.
      const switched = branchRepo.current !== repoPath;
      if (switched && listedRepo.current !== repoPath) heldAtSwitch.current = heldBranch.current;
      listedRepo.current = repoPath;
      const held = switched ? heldAtSwitch.current : heldBranch.current;
      if (switched) holdSourceBranch("");
      const answer = await load(repoPath, fixedBranchOf(repoPath));
      if (!answer || listedRepo.current !== repoPath) return null;
      const list = answer.branches;
      if (seq !== loadSeq.current) return list;
      // #454: re-select whenever the held branch is not one THIS repo has.
      // The old `!sourceBranch` guard only ever seeded an empty field, so
      // switching repos kept a branch the new one lacks — and a `<select>`
      // whose value matches no option renders its FIRST option, so the field
      // DISPLAYED `master` while the state still held `main`. The launch then
      // failed with `branch 'main' does not exist`, blaming the daemon for a
      // value the UI never showed. Testing membership instead subsumes the
      // empty case and still preserves a deliberate choice the new repo honours.
      // #571: membership is on `name` (the verbatim value posted); the default
      // is locality-aware (see `pickDefaultBranch`) so a remote never wins over
      // an available local.
      //
      // #802: this runs on a REPO CHANGE only — never after a refetch. A refetch
      // answers "how fresh is this?", and re-seeding there would yank the field
      // out from under someone who had just picked `origin/main` in the sync
      // popover (an upstream ref the list deliberately does not carry, #571).
      //
      // The default branche source (`origin/main` after the fetch) is the seed,
      // even though the list does not carry it while a local `main` exists.
      const heldIsSeed = held !== "" && held === seededDefault.current;
      if (list.length > 0 && (heldIsSeed || !list.some((b) => b.name === held))) {
        const def = pickDefaultBranch(list, answer.default_source);
        if (def) {
          seededDefault.current = def;
          branchRepo.current = repoPath;
          holdSourceBranch(def);
        }
      } else if (switched && list.length > 0) {
        // A deliberate choice this repo also offers (#454): it comes back.
        branchRepo.current = repoPath;
        holdSourceBranch(held);
      }
      return list;
    },
    [load, holdSourceBranch, fixedBranchOf],
  );

  // Resolves once both lists are in (a clone just joined a Projet, CORE-97).
  const loadPipelines = useCallback(async () => {
    if (!open) return;
    await Promise.all([
      fetchPipelines()
        .then((list) => setPipelines(list))
        .catch(() => {}),
      // Fresh on every open: a Projet created meanwhile (the First run tour makes
      // one) must head the menu the next time the form opens.
      fetchProjects()
        .then((list) => setProjects(list))
        .catch(() => setProjects([])),
    ]);
  }, [open]);

  useEffect(() => {
    void loadPipelines();
  }, [loadPipelines]);

  useEffect(() => {
    if (!open) return;
    window.addEventListener(LAUNCH_OFFER_CHANGED, loadPipelines);
    return () => window.removeEventListener(LAUNCH_OFFER_CHANGED, loadPipelines);
  }, [open, loadPipelines]);

  const selectedPipeline = useMemo(
    () => pipelines.find((p) => p.id === selectedPipelineId),
    [pipelines, selectedPipelineId],
  );

  return {
    pipelines,
    projects,
    selectedPipeline,
    selectedPipelineId,
    setSelectedPipelineId,
    pipelineChosen,
    setPipelineChosen,
    loadPipelines,
    branches,
    defaultSource,
    branchesLoading,
    sourceBranch,
    setSourceBranch,
    seedSourceBranch,
    loadBranches,
    clearBranches,
    lastFetchAt,
    fetchError,
    unreadRemotes,
    fetching,
    refetchRemotes,
    rereadBranches,
    fastForward,
  };
}
