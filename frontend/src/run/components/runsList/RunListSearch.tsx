import { useEffect, useRef } from "react";
import { Search, X } from "lucide-react";
import { IconButton } from "../../../shared/ui/kit";
import { flattenAll } from "../../model/runTree";
import { runMatchesSearch } from "../../model/runListSearch";
import type { RunsPaneState } from "../../store/runsList/useRunsPane";

/* CORE-377 — the Recherche de Runs (CONTEXT.md): a loupe in the Runs header
   unfolds a field under it. The query, fuzzy, narrows the list with the
   filter (AND), the archived Runs included (the daemon searches them). Escape
   empties and folds it; it is never kept. */

/** Whether a key press lands in something the reader types in. */
function typing(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

/** The header's loupe: unfolds the field, `/` too; ruby while the field shows. */
export function RunSearchLoupe({ pane }: { pane: RunsPaneState }) {
  const { searchOpen, setSearchOpen, closeSearch } = pane;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
      e.preventDefault();
      setSearchOpen(true);
      // Already open: the field takes the focus back.
      document.querySelector<HTMLInputElement>("[data-testid='run-search-input']")?.focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setSearchOpen]);
  return (
    <IconButton
      icon={Search}
      label="Search runs"
      kbd="/"
      pressed={searchOpen}
      className="sh-rs-loupe"
      data-on={searchOpen || undefined}
      data-testid="run-search-loupe"
      onClick={() => (searchOpen ? closeSearch() : setSearchOpen(true))}
    />
  );
}

/** The field the loupe unfolds: the query, how many Runs it finds, the cross. */
export function RunSearchField({ pane }: { pane: RunsPaneState }) {
  const { search, setSearch, closeSearch, activeTree, searching, archivedCount } = pane;
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);
  // The Runs it finds: the listed ones (not the parents kept as a path to
  // them), and the archived ones the daemon found.
  const found = flattenAll(activeTree).filter((r) => runMatchesSearch(r, search)).length + archivedCount;
  return (
    <div className="sh-rs" data-testid="run-search">
      <Search size={13} strokeWidth={1.5} aria-hidden className="sh-rs__ic" />
      <input
        ref={input}
        className="sh-rs__input"
        value={search}
        placeholder="Search runs"
        aria-label="Search runs"
        spellCheck={false}
        data-testid="run-search-input"
        onChange={(e) => setSearch(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            closeSearch();
          }
        }}
      />
      {searching && (
        <span className="d-meta sh-rs__count" data-testid="run-search-count">
          {found === 1 ? "1 run" : `${found} runs`}
        </span>
      )}
      <IconButton icon={X} size="sm" label="Clear search" data-testid="run-search-clear" onClick={closeSearch} />
    </div>
  );
}
