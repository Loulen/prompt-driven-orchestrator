import { useCallback, useEffect, useRef, useState } from "react";
import { validateRepo } from "../api/repos";
import { isRemoteUrl } from "../model/clone";

/**
 * The target-repo field and its verdict (#359), lifted out of `NewRunModal.tsx`.
 *
 * Typing debounces a `GET /repos/validate`; a valid path is valid AT ONCE, and its
 * branches load behind it, never awaited: a Run launched before the list lands is cut
 * from the repository's default branch, which the daemon resolves (ADR-0117). A list
 * that lands empty means the repository has no commit yet, and turns the verdict to a
 * refusal. An invalid path (or a failed request) clears the branch list, because a
 * branch belonging to the previous repo is worse than none — see #454.
 *
 * `loadBranches` / `clearBranches` come from `useLaunchTargets`, which owns that list.
 * Since the list is no longer awaited, a late answer is checked against `requestSeq`: an
 * answer about a path the user has left writes nothing.
 */
export function useRepoValidation({
  open,
  loadBranches,
  clearBranches,
}: {
  open: boolean;
  /** Resolves with the repo's branches, `null` when the list did not land. */
  loadBranches: (repoPath: string) => Promise<readonly unknown[] | null | void>;
  clearBranches: () => void;
}) {
  const [targetRepo, setTargetRepo] = useState("");
  const [repoValid, setRepoValid] = useState<boolean | null>(null);
  const [repoError, setRepoError] = useState<string | null>(null);
  const [repoValidating, setRepoValidating] = useState(false);
  // The path the verdict is about: while a new value waits out the debounce,
  // `repoValid` still speaks of the previous one.
  const [validatedRepo, setValidatedRepo] = useState<string | null>(null);

  const debounceRef = useRef<ReturnType<typeof setTimeout>>(undefined);
  // Bumped by every validation and every reset: an answer for an older one is dropped.
  const requestSeq = useRef(0);

  const handleRepoChange = useCallback((value: string) => {
    setTargetRepo(value);
    // An answer still in the air is about the path just left.
    requestSeq.current += 1;
    setRepoValidating(false);
    // A URL is no repository yet (CORE-97): it has no verdict until cloned.
    if (!value.trim() || isRemoteUrl(value)) {
      setRepoValid(null);
      setRepoError(null);
      setValidatedRepo(null);
      clearBranches();
    }
  }, [clearBranches]);

  /**
   * Point the field at `value` and throw the verdict away with it (#470). The modal stays
   * mounted (#386), so a `repoValid === true` left over from a previous open would
   * otherwise survive next to a repo the user never validated.
   */
  const resetRepo = useCallback((value: string) => {
    setTargetRepo(value);
    requestSeq.current += 1;
    setRepoValidating(false);
    setRepoValid(null);
    setRepoError(null);
    setValidatedRepo(null);
  }, []);

  useEffect(() => {
    if (!open || !targetRepo.trim() || isRemoteUrl(targetRepo)) return;

    clearTimeout(debounceRef.current);
    debounceRef.current = setTimeout(async () => {
      const path = targetRepo.trim();
      const seq = ++requestSeq.current;
      setRepoValidating(true);
      setRepoError(null);
      setValidatedRepo(null);
      try {
        const result = await validateRepo(path);
        if (seq !== requestSeq.current) return;
        if (!result.valid) {
          setRepoValid(false);
          setRepoError(result.error ?? "Not a valid git repository");
          clearBranches();
          return;
        }
        setRepoValid(true);
        setValidatedRepo(path);
        void loadBranches(path).then((branches) => {
          if (seq !== requestSeq.current) return;
          // A repository without a commit has no branch to cut a Run from:
          // the field says so, once, rather than a git error further down.
          if (branches && branches.length === 0) {
            setRepoValid(false);
            setValidatedRepo(null);
            setRepoError(`${path} has no commit yet`);
            clearBranches();
          }
        }, () => {});
      } catch {
        if (seq !== requestSeq.current) return;
        setRepoValid(false);
        setRepoError("Failed to validate repository");
        clearBranches();
      } finally {
        if (seq === requestSeq.current) setRepoValidating(false);
      }
    }, 400);

    return () => clearTimeout(debounceRef.current);
    // Keyed on the path alone: a new `loadBranches` identity (the Projet's fixed branch
    // changed) is not a new path, and must not re-debounce, and re-validate, the field.
  }, [targetRepo, open]); // eslint-disable-line react-hooks/exhaustive-deps

  return {
    targetRepo,
    repoValid,
    repoError,
    repoValidating,
    validatedRepo,
    handleRepoChange,
    resetRepo,
  };
}
