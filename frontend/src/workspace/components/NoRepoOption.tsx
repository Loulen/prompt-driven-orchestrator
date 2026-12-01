/**
 * CORE-383: « No repository », the last option of the Repo field (New Run): apart from the
 * repositories, it launches a Run that works in `work/` under its folder, with no git.
 */

import { Check, SquareDashed } from "lucide-react";

/** The help of the « No repository » choice. */
export const NO_REPO_HELP = "work/ folder, no git";

/** What the field offers about « No repository »: whether it is chosen, and how to choose it. */
export interface NoRepoChoice {
  chosen: boolean;
  onChoose: () => void;
}

/** The option row, after a separator when repositories are listed above it. */
export default function NoRepoOption({
  choice,
  separated,
  onChosen,
}: {
  choice: NoRepoChoice;
  separated: boolean;
  /** After the choice: the list closes. */
  onChosen: () => void;
}) {
  return (
    <>
      {separated && <div className="d-pop__sep" role="separator" />}
      <div
        role="option"
        aria-selected={choice.chosen}
        title={`No repository: ${NO_REPO_HELP}`}
        className="d-pop__row ln-repo__row"
        onMouseDown={(e) => {
          e.preventDefault();
          choice.onChoose();
          onChosen();
        }}
        data-testid="repo-no-repo-option"
      >
        <span className="d-pop__mark">{choice.chosen && <Check size={12} strokeWidth={2} aria-hidden />}</span>
        <SquareDashed size={13} strokeWidth={1.5} className="d-pop__ic" aria-hidden />
        <span className="d-pop__label">No repository</span>
        <span className="d-pop__sub">{NO_REPO_HELP}</span>
      </div>
    </>
  );
}
