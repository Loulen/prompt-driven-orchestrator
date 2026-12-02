import { useEffect, useMemo, useRef, useState } from "react";
import { Check, ChevronDown, ChevronRight, Search, Workflow } from "lucide-react";
import type { PipelineListEntry } from "../../../shared/generated/PipelineListEntry";
import type { Project } from "../../../workspace/model/project";
import { validationOf, type PipelineSections } from "../../../pipeline/model/pipelineValidation";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
} from "../../../shared/ui/dropdown-menu";
import { highlightSegments } from "../../../workspace/model/branchSelect";
import * as newRunForm from "../../model/newRunForm";

/**
 * The Pipeline field of the launch form (#822) — the app's own dropdown, the one the
 * harness and model pickers already use, in place of the native `<select>`.
 *
 * The reason is not cosmetic: a native `<option>` cannot carry a stable selector, so a
 * tour's Projecteur could never aim at ONE pipeline (ADR-0071, conséquence 2). Every row
 * here carries `pipeline-select-option-<id>`, which is the prerequisite the First run
 * tour is waiting on. The closed trigger is the kit's dropdown (`overlays.pipelinePicker`
 * = compact combobox): the pipeline's name, its node count at the end; the selected row
 * wears the kit's check.
 *
 * What is NEW in the family is the filter field at the head of the popup. It is always
 * there rather than appearing past N pipelines: the tour aims at this menu, and a
 * geometry that depends on how many pipelines you happen to have makes that step
 * unpredictable. The fragment never survives a close — a filter left standing is the
 * classic "half my pipelines are gone" trap.
 *
 * Keyboard: the field takes focus on open (it is the popup's only tabbable child, which
 * is what Base UI's initial focus lands on), `↓` walks into the list, `↑` from the first
 * row comes back, `Enter` takes the first remaining row, `Esc` empties the fragment and
 * only then closes. Typing from the list returns to the field rather than driving Base
 * UI's typeahead, so there is one filtering gesture and not two competing ones.
 *
 * Sections (CONTEXT.md « Pipeline validé »): the Pipelines of the repository's Projet
 * first (a global one listed first for it included), then the global ones; the test Pipelines are folded behind « Show test
 * pipelines ». A Pipeline validated for other Projets only is in no section.
 */
export default function PipelineSelect({
  pipelines,
  sections,
  project,
  value,
  onChange,
  disabled,
  placeholder,
  takeFocus = false,
}: {
  pipelines: PipelineListEntry[];
  /** The menu's sections for the chosen repository (see `pipelineSections`). */
  sections: PipelineSections;
  /** The Projet that owns the chosen repository, or null — no first section then. */
  project: Project | null;
  value: string;
  onChange: (id: string) => void;
  disabled: boolean;
  /** What the trigger reads when there is nothing to pick — it states WHY. */
  placeholder: string;
  /**
   * Take the focus once the trigger can hold it (New Run opened prefilled:
   * the first required field left empty), once per `takeFocus` spell.
   */
  takeFocus?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  // The test Pipelines are folded away by default. Reopening on a held test
  // Pipeline unfolds them, so the selected row is never hidden from its own menu.
  const [showTests, setShowTests] = useState(false);
  const filterRef = useRef<HTMLInputElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const focused = useRef(false);
  // The focus given on a prefilled open comes from no keyboard, so `:focus-visible`
  // stays false: this marks the trigger until it loses it, so the field waiting for
  // the operator shows its ring all the same.
  const [awaiting, setAwaiting] = useState(false);
  const selected = pipelines.find((p) => p.id === value);

  useEffect(() => {
    if (!takeFocus) {
      focused.current = false;
      return;
    }
    if (focused.current || disabled || !triggerRef.current) return;
    focused.current = true;
    triggerRef.current.focus({ preventScroll: true });
    setAwaiting(document.activeElement === triggerRef.current);
  }, [takeFocus, disabled]);

  // The sections, each narrowed by the fragment. The test section only counts once
  // unfolded; `visible` is the flat order the keyboard walks and Enter takes from.
  const shown = useMemo(
    () => ({
      project: newRunForm.filterPipelines(sections.project, query),
      global: newRunForm.filterPipelines(sections.global, query),
      test: newRunForm.filterPipelines(sections.test, query),
    }),
    [sections, query],
  );
  const visible = useMemo(
    () => [...shown.project, ...shown.global, ...(showTests ? shown.test : [])],
    [shown, showTests],
  );

  // Derived, never a stored "should I still be open?": a repo change empties the list
  // and reselects from scratch, and a menu left hanging over that would be offering a
  // list that no longer exists. Disabling the trigger closes the popup by construction.
  const menuOpen = open && !disabled;

  const choose = (id: string) => {
    onChange(id);
    setOpen(false);
  };

  const onFilterKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    // Base UI's list navigation lives on the popup and reads these from wherever the
    // focus is, so letting them bubble is what walks into the rows.
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Home" || e.key === "End") {
      return;
    }
    if (e.key === "Enter") {
      // The fragment narrowed to what you meant: take it without a second gesture.
      e.preventDefault();
      e.stopPropagation();
      const first = visible[0];
      if (first) choose(first.id);
      return;
    }
    if (e.key === "Escape" && query) {
      // Empty the lens first. A menu that vanished on the Escape meant for the
      // fragment would take the half-made choice with it.
      e.preventDefault();
      e.stopPropagation();
      setQuery("");
      return;
    }
    if (e.key === "Escape") return; // Nothing to clear — let the menu close.
    // Everything else is TEXT. Base UI's typeahead sits on the popup and swallows
    // printable keys (`stopEvent`), so an un-stopped keystroke would never reach the
    // input it was typed into.
    e.stopPropagation();
  };

  const onOptionKeyDown = (e: React.KeyboardEvent<HTMLDivElement>, index: number) => {
    if (e.key === "ArrowUp" && index === 0) {
      // The field is above the first row on screen; `↑` should go there, not wrap to
      // the bottom of the list.
      e.preventDefault();
      e.stopPropagation();
      filterRef.current?.focus();
      return;
    }
    // One filtering gesture, not two: a letter typed on a row goes to the field
    // instead of driving the typeahead, which would highlight a row the visible
    // fragment does not explain.
    if (e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      setQuery((q) => q + e.key);
      filterRef.current?.focus();
    }
  };

  const renderRow = (pipeline: PipelineListEntry) => {
    const index = visible.indexOf(pipeline);
    const isSelected = pipeline.id === value;
    return (
      <DropdownMenuItem
        key={pipeline.id}
        // The id is a YAML file stem, so it may hold characters a CSS selector
        // would need escaped. `data-testid` is matched as a whole attribute
        // value by both Testing Library and Playwright, so it takes the id raw;
        // `data-pipeline-id` repeats it for anything that must build a query.
        data-testid={`pipeline-select-option-${pipeline.id}`}
        data-pipeline-id={pipeline.id}
        aria-selected={isSelected}
        className="ln-pp__row"
        title={pipeline.path}
        onClick={() => choose(pipeline.id)}
        onKeyDown={(e) => onOptionKeyDown(e, index)}
      >
        <span className="d-pop__mark">
          {/* `size-[13px]`: the menu row sizes every svg without a `size-*` class. */}
          {isSelected && <Check size={12} strokeWidth={2} className="size-[13px]" aria-hidden />}
        </span>
        <span className="ln-pp__name">
          {highlightSegments(pipeline.name, query).map((seg, s) => (
            <span key={s} className={seg.match ? "ln-pp__hit" : undefined}>
              {seg.text}
            </span>
          ))}
        </span>
        <span className="ln-pp__n" title={`${pipeline.node_count} nodes`} aria-label={`${pipeline.node_count} nodes`}>
          {pipeline.node_count}n
        </span>
      </DropdownMenuItem>
    );
  };

  const renderSection = (
    key: "project" | "global" | "test",
    label: string,
    rows: PipelineListEntry[],
    empty: string,
  ) => (
    <DropdownMenuGroup data-testid={`pipeline-select-section-${key}`}>
      <DropdownMenuLabel className="d-caps ln-pp__group">{label}</DropdownMenuLabel>
      {rows.length > 0 ? (
        rows.map(renderRow)
      ) : (
        <div data-testid={`pipeline-select-section-${key}-empty`} className="d-pop__empty ln-pp__empty">
          {query ? "No match" : empty}
        </div>
      )}
    </DropdownMenuGroup>
  );

  return (
    <DropdownMenu
      open={menuOpen}
      onOpenChange={(next) => {
        setOpen(next);
        // Reset on the way IN, not on the way out: however the last close happened
        // (Escape, click away, a repo change), reopening shows the full list.
        if (next) {
          setQuery("");
          setShowTests(selected != null && validationOf(selected).kind === "none");
        }
      }}
    >
      <DropdownMenuTrigger
        ref={triggerRef}
        id="pipeline-select"
        data-testid="pipeline-select"
        // #824: the selected id on the trigger, the way each option already
        // carries its own. The visible label is the pipeline's display name; an
        // observer that had to match on it would be matching on a string the
        // pipeline is free to change.
        data-pipeline-id={value || undefined}
        data-awaiting={awaiting || undefined}
        // The dialog gives its opening focus after this field's own effect ran:
        // reopened with the Pipelines already in, the trigger is enabled from the
        // first render, and the dialog would hand that focus to the Name.
        data-autofocus={takeFocus ? "" : undefined}
        onBlur={() => setAwaiting(false)}
        disabled={disabled}
        title={selected ? `${selected.name} · ${selected.path}` : placeholder}
        className="d-sel ln-pp__field"
      >
        <Workflow className="d-sel__lead" size={13} strokeWidth={1.5} aria-hidden />
        <span className={selected ? "d-sel__val ln-pp__val" : "d-sel__val d-sel__val--ph"}>
          {selected ? selected.name : placeholder}
        </span>
        {selected && (
          <span className="ln-sel__count" aria-label={`${selected.node_count} nodes`}>
            {selected.node_count}n
          </span>
        )}
        <ChevronDown className="d-sel__chev" size={12} strokeWidth={1.5} aria-hidden />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        data-testid="pipeline-select-menu"
        className="ln-pp__pop"
        side="bottom"
        align="start"
      >
        <label className="d-pop__search ln-pp__search">
          <Search size={13} strokeWidth={1.5} aria-hidden />
          <input
            ref={filterRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={onFilterKeyDown}
            placeholder="Pipelines"
            aria-label="Filter pipelines"
            spellCheck={false}
            data-testid="pipeline-select-filter"
          />
          {query && <kbd className="d-kbd">Esc</kbd>}
        </label>

        {query && visible.length === 0 ? (
          // Mute, and the current selection is untouched: the fragment is a lens, not
          // an action.
          <div data-testid="pipeline-select-empty" className="d-pop__empty">
            No pipeline matches “{query}”
          </div>
        ) : (
          <>
            {project &&
              renderSection(
                "project",
                `Project pipelines · ${project.name}`,
                shown.project,
                "No pipeline",
              )}
            {renderSection(
              "global",
              "Global pipelines",
              shown.global,
              "No pipeline",
            )}
          </>
        )}

        {sections.test.length > 0 && (
          <>
            <div className="d-pop__sep" />
            <DropdownMenuItem
              data-testid="pipeline-select-show-tests"
              aria-expanded={showTests}
              // Folding is not a choice: the menu stays open.
              closeOnClick={false}
              onClick={() => setShowTests((v) => !v)}
              className="ln-pp__fold"
            >
              <span className="d-pop__mark">
                {showTests ? <ChevronDown size={12} strokeWidth={1.5} /> : <ChevronRight size={12} strokeWidth={1.5} />}
              </span>
              <span className="ln-pp__name">{showTests ? "Hide test pipelines" : "Show test pipelines"}</span>
              <span className="ln-pp__n">{sections.test.length}</span>
            </DropdownMenuItem>
            {showTests &&
              renderSection("test", "Test pipelines · not validated", shown.test, "No test pipeline")}
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
