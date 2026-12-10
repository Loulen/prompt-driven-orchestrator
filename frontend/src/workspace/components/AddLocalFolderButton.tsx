import { useState, type Ref } from "react";
import { HardDrive } from "lucide-react";
import { Button } from "../../shared/ui/kit";
import { validateRepo } from "../api/repos";
import FsExplorerModal from "./FsExplorerModal";

/**
 * « Add a local folder… » (CORE-522): a repository no list offers (a blank
 * instance has no recent one), picked in the folder explorer, then validated
 * as a git repository. `onAdd` gets a valid one (then `onError(null)` clears
 * an earlier refusal); `onError` says why another was not, or why `onAdd`
 * failed. The caller gives its texts.
 */
export default function AddLocalFolderButton({
  label,
  title,
  confirmLabel,
  refused,
  startPath,
  onAdd,
  onError,
  className,
  testId,
  buttonRef,
}: {
  label: string;
  /** The explorer's title. */
  title: string;
  confirmLabel: string;
  /** Why the caller may not add one (the button greyed), else absent. */
  refused?: string;
  startPath?: string;
  onAdd: (path: string) => void | Promise<void>;
  onError: (message: string | null) => void;
  className?: string;
  testId?: string;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  const [exploring, setExploring] = useState(false);
  async function add(path: string) {
    try {
      const check = await validateRepo(path);
      if (!check.valid) throw new Error(check.error ?? `${path} is not a git repository`);
      await onAdd(path);
      onError(null);
    } catch (e) {
      onError(e instanceof Error ? e.message : String(e));
    }
  }
  return (
    <span className={className}>
      <Button ref={buttonRef} size="sm" icon={HardDrive} onClick={() => setExploring(true)} disabledReason={refused} data-testid={testId}>
        {label}
      </Button>
      {exploring && (
        <FsExplorerModal
          title={title}
          confirmLabel={confirmLabel}
          startPath={startPath}
          onPick={(path) => void add(path)}
          onClose={() => setExploring(false)}
        />
      )}
    </span>
  );
}
