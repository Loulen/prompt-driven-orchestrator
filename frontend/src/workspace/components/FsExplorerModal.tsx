import { useCallback, useEffect, useRef, useState } from "react";
// `File` is aliased: the bare name would shadow the DOM `File` global in this module.
import { ArrowUp, File as FileIcon, Folder, FolderGit2, Link2 } from "lucide-react";
import { browseFs } from "../api/browse";
import type { BrowseEntry } from "../../shared/generated/BrowseEntry";
import type { BrowseOptions } from "../api/browse";
import { useDialogFocus } from "../store/useDialogFocus";
import { registerTransientOverlay } from "../../lib/overlays";
import { Button, IconButton } from "../../shared/ui/kit";
import { cx } from "../../shared/ui/kit/util";
import { useModalFrame } from "../../shared/ui/kit/modalFrame";
import { escapeForALayer } from "../../shared/ui/escapeForALayer";
import MidPath from "../../shared/ui/MidPath";
import { useBackdropDismiss } from "../../shared/ui/kit/backdropDismiss";

interface Props {
  /**
   * What the user picks. `"dir"` (the default) is today's behaviour exactly:
   * directories-only listing, and the pick is the folder you are standing in.
   * `"file"` lists regular files alongside the navigable directories and the pick is
   * a selected file. A TS union, not an enum (`erasableSyntaxOnly` is on).
   *
   * Note the singular: the value names what is *chosen*, not what is *listed* — in
   * file mode directories stay listed, since you have to traverse them.
   */
  mode?: "dir" | "file";
  /** Show dot-entries. A FIXED consumer decision, not a user toggle. */
  showHidden?: boolean;
  /** Directory to open at; omitted → the daemon's default chain. */
  startPath?: string;
  /** Optional title. Omitted → no title row, which keeps RepoCombobox pixel-identical. */
  title?: string;
  /** Confirm-button label. Omitted → "Select this folder" / "Select this file". */
  confirmLabel?: string;
  /**
   * Called with the chosen absolute path. Invoked SYNCHRONOUSLY from the click
   * handler (`RepoCombobox.test.tsx` asserts `onChange` with no `waitFor`), then
   * `onClose`.
   */
  onPick: (path: string) => void;
  /**
   * File mode only (#671): several files at once. Rows toggle a selection
   * (⇧-click extends a range), the confirm button reads "Add N files" and
   * `onPickMany` receives the absolute paths in listing order. `onPick` is
   * then never called.
   */
  multiple?: boolean;
  onPickMany?: (paths: string[]) => void;
  /**
   * The backdrop's stacking class. Default `z-[60]`: above the `z-50` of every
   * parent modal. The paste popup is itself at `z-[60]` and opens this explorer
   * on top of it (#671 Browse…), so it passes `z-[70]`.
   */
  zIndexClass?: string;
  onClose: () => void;
  /**
   * Testid namespace: `${testIdPrefix}-{backdrop,up,path,error,entry,git-dot,symlink,select}`.
   * New consumers leave the default.
   */
  testIdPrefix?: string;
  /**
   * Escape hatch for the CONTAINER testid alone. It exists only because #131 shipped
   * an irregular `repo-browser-modal` (`browser`, not `browse`) that is pinned by both
   * `RepoCombobox.test.tsx` and `e2e/repo-explorer-pick.spec.ts`.
   */
  modalTestId?: string;
}

/**
 * The generic filesystem explorer (#131, extracted from `RepoCombobox` in #431).
 *
 * A self-contained nested modal over `GET /fs/browse`: own full-screen backdrop at
 * `z-[60]` (above the `z-50` of every parent modal), own Escape handler that closes
 * this layer alone. Two consumers today — the New-Run repo picker (`mode="dir"`,
 * unchanged to the pixel) and the settings Dockerfile picker (`mode="file"`,
 * `showHidden`).
 *
 * Accessible dialog (#437): `role="dialog"` + `aria-modal`, a name via
 * `aria-labelledby` (the title row) or an `aria-label` derived from `mode`, a
 * Tab/Shift+Tab focus trap, initial focus on the card, and focus restored to the
 * opener on close. First focus trap in the app; if a PARENT modal ever gains its
 * own trap, the two `document` Tab listeners must be coordinated so only the
 * topmost is active (mark the background `inert`, or a shared trap stack).
 */
export default function FsExplorerModal({
  mode = "dir",
  showHidden = false,
  startPath,
  title,
  confirmLabel,
  onPick,
  multiple = false,
  onPickMany,
  zIndexClass = "z-[60]",
  onClose,
  testIdPrefix = "fs-browse",
  modalTestId,
}: Props) {
  const [currentDir, setCurrentDir] = useState("");
  const [parent, setParent] = useState<string | null>(null);
  const [entries, setEntries] = useState<BrowseEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  /** File mode only: the selected file, `null` until one is clicked. */
  const [picked, setPicked] = useState<string | null>(null);
  /** Multi-pick (#671): selected absolute paths, across directories. */
  const [pickedMany, setPickedMany] = useState<string[]>([]);
  /** Anchor of a ⇧-click range, an index into `entries`. */
  const lastToggled = useRef<number | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);

  // Navigate to `path` (omit → backend default root). Always lands on a 200 shape: an
  // in-body `error` (e.g. permission denied) is surfaced inline while the breadcrumb is
  // kept, so the user is never stranded on a blank pane.
  const navigateTo = useCallback(
    async (path?: string) => {
      setLoading(true);
      setError(null);
      try {
        // LOAD-BEARING ARITY: never `browseFs(path, {})` nor `browseFs(path, undefined)`
        // in default mode — either would be a recorded SECOND argument and the frozen
        // assertions in `RepoCombobox.test.tsx` (which pin one-argument calls) would break.
        const extra: BrowseOptions | undefined =
          mode === "file" || showHidden
            ? { files: mode === "file", hidden: showHidden }
            : undefined;
        const data = extra ? await browseFs(path, extra) : await browseFs(path);
        setCurrentDir(data.path);
        setParent(data.parent);
        setEntries(data.entries);
        setTruncated(data.truncated);
        setError(data.error);
        // Leaving a directory drops a stale selection from the one we left.
        setPicked(null);
      } catch (e) {
        setError(e instanceof Error ? e.message : "Failed to browse");
      } finally {
        setLoading(false);
      }
    },
    [mode, showHidden],
  );

  // Initial fetch on mount — the modal is mounted only when opened, so mounting IS
  // "the user opened the explorer". StrictMode double-invokes this in dev → two
  // identical `GET /fs/browse`. Harmless (an idempotent read); do NOT add a `useRef`
  // guard, it would break legitimate re-opens.
  //
  // `navigateTo` flips `loading` synchronously (that IS the "Loading…" pane), which is
  // exactly what `set-state-in-effect` warns about; same trade-off, same disable, as
  // `NewRunModal`/`TriggerDetailPanel`. `[]` deps on purpose: `startPath` is an open-at
  // value read once, and re-fetching when it changes mid-open would fight the user's
  // own navigation.
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- see note above.
    void navigateTo(startPath);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Escape closes THIS layer alone: caught on the way down and stopped there,
  // before the dialog it sits in (New Run) or a list of its parent sees it.
  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape" && !escapeForALayer(e)) {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    }
    document.addEventListener("keydown", handleKeyDown, true);
    return () => document.removeEventListener("keydown", handleKeyDown, true);
  }, [onClose]);

  // Initial focus, its restitution, and the Tab trap (#437).
  useDialogFocus(dialogRef);
  // The cadre de modale (CORE-419): a reading modal, no close control of its own.
  const frame = useModalFrame(dialogRef, { size: "l", frameKey: "fs-explorer", separator: false });

  // A picker someone else may need folded: a guided tour moving on to the
  // Pipeline field must not leave it there, its Cancel under the dim (FP of
  // CORE-227).
  useEffect(() => registerTransientOverlay(onClose, () => dialogRef.current), [onClose]);

  const handleRow = (entry: BrowseEntry, event?: React.MouseEvent) => {
    // Dir mode: the listing is directories-only by contract, so a row is ALWAYS a
    // navigation and `is_dir` is never consulted — which keeps the frozen
    // `RepoCombobox` tests independent of a field their fixtures predate.
    if (mode === "dir" || entry.is_dir) {
      void navigateTo(entry.path);
      return;
    }
    if (!multiple) {
      setPicked(entry.path);
      return;
    }
    const index = entries.findIndex((row) => row.path === entry.path);
    const anchor = lastToggled.current;
    if (event?.shiftKey && anchor !== null && anchor !== index) {
      const [from, to] = anchor < index ? [anchor, index] : [index, anchor];
      const range = entries.slice(from, to + 1).filter((row) => !row.is_dir).map((row) => row.path);
      setPickedMany((prev) => [...prev, ...range.filter((path) => !prev.includes(path))]);
    } else {
      setPickedMany((prev) =>
        prev.includes(entry.path) ? prev.filter((path) => path !== entry.path) : [...prev, entry.path],
      );
    }
    lastToggled.current = index;
  };

  // Dir mode picks the folder you are standing in (git-dotted or not — ADR-0001: any
  // folder is pickable, the authoritative check gates it downstream). File mode is
  // select-then-confirm: one path to `onPick`, and a misclick can never silently write
  // a persisted setting and close the box.
  const multi = mode === "file" && multiple;
  const confirmTarget = multi ? (pickedMany.length > 0 ? pickedMany[0] : null) : mode === "file" ? picked : currentDir;
  const confirm = () => {
    if (!confirmTarget) return;
    if (multi) onPickMany?.(pickedMany);
    else onPick(confirmTarget);
    onClose();
  };

  const modalId = modalTestId ?? `${testIdPrefix}-modal`;
  const emptyLabel = mode === "file" ? "Nothing here" : "No subfolders here";

  const backdrop = useBackdropDismiss(onClose, true, { stopPropagation: true });
  return (
    <div
      className={`fixed inset-0 ${zIndexClass} flex items-center justify-center bg-scrim`}
      data-testid={`${testIdPrefix}-backdrop`}
      {...backdrop}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-labelledby={title ? `${modalId}-title` : undefined}
        aria-label={title ? undefined : mode === "file" ? "Choose a file" : "Choose a folder"}
        {...frame.rootProps}
        className={cx("d-dlg d-dlg--l ln-fs", frame.rootProps.className)}
        data-testid={modalId}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="d-frame">
          {/* The title bar: the up arrow and the folder you stand in, cut in its
              middle so the folder's own name stays whole. */}
          <header className="d-frame__head ln-fs__head" {...frame.headProps}>
            {title && (
              <h2 id={`${modalId}-title`} className="d-frame__title ln-fs__title">
                {title}
              </h2>
            )}
            <IconButton
              icon={ArrowUp}
              label="Up one level"
              onClick={() => parent && void navigateTo(parent)}
              disabled={parent == null}
              data-testid={`${testIdPrefix}-up`}
            />
            <span className="ln-fs__path" title={currentDir} data-testid={`${testIdPrefix}-path`}>
              {currentDir ? <MidPath path={currentDir} title={false} /> : "…"}
            </span>
            {frame.controls}
          </header>

          {/* Body: entry list */}
          <div className="d-frame__body ln-fs__body" style={frame.bodyStyle}>
            {error && (
              <div className="ln-err ln-fs__msg" data-testid={`${testIdPrefix}-error`}>
                {error}
              </div>
            )}
            {truncated && (
              <div className="ln-faint ln-fs__msg">
                {/* FROZEN COPY: `RepoCombobox.test.tsx` asserts /Showing first 1000/. */}
                Showing first 1000 {mode === "file" ? "entries" : "folders"}
              </div>
            )}
            {loading && entries.length === 0 && <div className="ln-faint ln-fs__msg">Loading…</div>}
            {!loading && !error && entries.length === 0 && <div className="ln-faint ln-fs__msg">{emptyLabel}</div>}
            <ul className="ln-fs__list">
              {entries.map((entry) => {
                const on = picked === entry.path || pickedMany.includes(entry.path);
                return (
                  <li key={entry.path}>
                    <button
                      type="button"
                      onClick={(event) => handleRow(entry, event)}
                      aria-pressed={multi && !entry.is_dir ? pickedMany.includes(entry.path) : undefined}
                      className="ln-fs__row"
                      data-on={on || undefined}
                      data-testid={`${testIdPrefix}-entry`}
                      // #824: which entry this row is. Every row shares one testid,
                      // so nothing outside could aim at a named folder — and a guided
                      // tour that says "click pdo-tutorial" has to be able to ring
                      // that row rather than whichever one happens to be first.
                      data-entry-name={entry.name}
                      title={entry.name}
                    >
                      {multi && !entry.is_dir && (
                        <input type="checkbox" tabIndex={-1} aria-hidden readOnly checked={pickedMany.includes(entry.path)} />
                      )}
                      {entry.is_git_repo ? (
                        <FolderGit2 size={14} strokeWidth={1.5} className="ln-fs__git" data-testid={`${testIdPrefix}-git-dot`} />
                      ) : entry.is_dir || mode === "dir" ? (
                        <Folder size={14} strokeWidth={1.5} className="ln-faint" />
                      ) : (
                        <FileIcon size={14} strokeWidth={1.5} className="ln-faint" />
                      )}
                      <span className="ln-fs__name">{entry.name}</span>
                      {entry.is_symlink && (
                        <Link2 size={12} strokeWidth={1.5} className="ln-faint" aria-label="symlink" data-testid={`${testIdPrefix}-symlink`} />
                      )}
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>

          <footer className="d-frame__foot">
            <span className="d-frame__note">
              {multi && (
                <span title="Click toggles, ⇧-click ranges" data-testid={`${testIdPrefix}-count`}>
                  {pickedMany.length} selected
                </span>
              )}
            </span>
            <div className="d-frame__actions">
              <Button onClick={onClose}>Cancel</Button>
              <Button tone="primary" onClick={confirm} disabled={!confirmTarget} data-testid={`${testIdPrefix}-select`}>
                {confirmLabel ??
                  (multi
                    ? `Add ${pickedMany.length} file${pickedMany.length === 1 ? "" : "s"}`
                    : mode === "file"
                      ? "Select this file"
                      : "Select this folder")}
              </Button>
            </div>
          </footer>
        </div>
        {frame.handles}
      </div>
    </div>
  );
}
