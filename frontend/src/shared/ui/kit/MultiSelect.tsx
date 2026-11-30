/**
 * The several-values variant of `Select` (CORE-377): the same bordered
 * trigger, which sums the choice up (« All », the one value, « 2 pipelines »),
 * over a list of boxes. « Only » on a row's hover keeps that value alone; the
 * foot counts the values and « All » clears them. Beyond 6 values, a search
 * box filters the list.
 */
import * as React from "react";
import { ChevronDown, Search } from "lucide-react";
import { AnchoredPanel } from "./layer";
import { cx } from "./util";
import type { SelectOption } from "./Select";

export interface MultiSelectProps<V extends string = string> {
  values: V[];
  onChange: (values: V[]) => void;
  options: SelectOption<V>[];
  /** Accessible name; the search box's placeholder. */
  label: string;
  /** The plural of what is picked, for the summary (« 2 pipelines »). */
  plural: string;
  /** The summary without a value (default « All »). */
  all?: string;
  size?: "md" | "sm";
  /** A search box over the list; by default beyond {@link SEARCH_FROM} options. */
  search?: boolean;
  align?: "start" | "end";
  className?: string;
}

/** The number of options from which the list has a search box. */
const SEARCH_FROM = 7;

const norm = (s: string) => s.toLowerCase();

/** The trigger's text: « All », the one value's label, or « N <plural> ». */
function multiSummary(values: string[], options: SelectOption[], plural: string, all = "All"): string {
  if (values.length === 0) return all;
  if (values.length === 1) return options.find((o) => o.value === values[0])?.label ?? values[0];
  return `${values.length} ${plural}`;
}

/**
 * Several values out of a list. ArrowDown / ArrowUp move, Space or Enter
 * toggles, Escape closes; with a search box, typing filters.
 */
export function MultiSelect<V extends string>({
  values,
  onChange,
  options,
  label,
  plural,
  all = "All",
  size = "md",
  search,
  align,
  className,
}: MultiSelectProps<V>) {
  const [open, setOpen] = React.useState(false);
  const [q, setQ] = React.useState("");
  const [hi, setHi] = React.useState(0);
  const btn = React.useRef<HTMLButtonElement>(null);
  const uid = React.useId();
  const withSearch = search ?? options.length >= SEARCH_FROM;
  const needle = norm(q.trim());
  const shown = needle ? options.filter((o) => norm(o.label).includes(needle)) : options;
  const picked = new Set<string>(values);
  const summary = multiSummary(values, options, plural, all);

  const toggle = (o: SelectOption<V> | undefined) => {
    if (!o || o.disabled) return;
    onChange(picked.has(o.value) ? values.filter((v) => v !== o.value) : [...values, o.value]);
  };
  const close = () => {
    setOpen(false);
    setQ("");
  };
  const onKey = (e: React.KeyboardEvent, fromSearch: boolean) => {
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) {
        e.preventDefault();
        setHi(0);
        setOpen(true);
      }
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = shown.length;
      if (n > 0) setHi((h) => (h + (e.key === "ArrowDown" ? 1 : n - 1)) % n);
    } else if (e.key === "Enter" || (e.key === " " && !fromSearch)) {
      e.preventDefault();
      toggle(shown[hi]);
    } else if (e.key === "Tab") {
      close();
    }
  };

  return (
    <>
      <button
        ref={btn}
        type="button"
        title={values.length > 1 ? values.map((v) => options.find((o) => o.value === v)?.label ?? v).join(", ") : summary}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        className={cx("d-sel", size === "sm" && "d-sel--sm", className)}
        data-active={values.length > 0 || undefined}
        onClick={() => (open ? close() : (setHi(0), setOpen(true)))}
        onKeyDown={(e) => onKey(e, false)}
      >
        <span className={cx("d-sel__val", values.length === 0 && "d-sel__val--ph")}>{summary}</span>
        <ChevronDown className="d-sel__chev" size={size === "sm" ? 11 : 12} strokeWidth={1.5} aria-hidden />
      </button>
      <AnchoredPanel anchor={btn} open={open} onClose={close} align={align}>
        {withSearch && (
          <label className="d-pop__search">
            <Search size={13} strokeWidth={1.5} aria-hidden />
            <input
              autoFocus
              value={q}
              placeholder={label}
              aria-label={label}
              spellCheck={false}
              onChange={(e) => {
                setQ(e.target.value);
                setHi(0);
              }}
              onKeyDown={(e) => onKey(e, true)}
            />
          </label>
        )}
        <div
          id={`${uid}-list`}
          role="listbox"
          aria-multiselectable
          aria-label={label}
          className="d-pop__list"
          tabIndex={withSearch ? undefined : 0}
          onKeyDown={(e) => onKey(e, false)}
        >
          {shown.map((o, i) => {
            const g = o.group ?? "";
            const pg = i > 0 ? (shown[i - 1].group ?? "") : null;
            const head = g !== pg && g ? <div className="d-caps d-pop__group">{g}</div> : null;
            const Ic = o.icon;
            return (
              <React.Fragment key={o.value}>
                {head}
                <div
                  role="option"
                  aria-selected={picked.has(o.value)}
                  aria-disabled={o.disabled || undefined}
                  className="d-pop__row d-msel__row"
                  data-hi={i === hi || undefined}
                  title={o.title ?? o.label}
                  onPointerMove={() => hi !== i && setHi(i)}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => toggle(o)}
                >
                  <input
                    type="checkbox"
                    className="d-msel__box"
                    checked={picked.has(o.value)}
                    tabIndex={-1}
                    aria-hidden
                    readOnly
                  />
                  {Ic && <Ic className="d-pop__ic" size={13} strokeWidth={1.5} aria-hidden />}
                  <span className="d-pop__label">{o.label}</span>
                  {o.hint && <span className="d-pop__hint">{o.hint}</span>}
                  <button
                    type="button"
                    className="d-msel__only"
                    tabIndex={-1}
                    // A pointer shortcut: the row stays named by its label alone.
                    aria-hidden
                    title={`Only ${o.label}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onChange([o.value]);
                    }}
                  >
                    Only
                  </button>
                </div>
              </React.Fragment>
            );
          })}
          {shown.length === 0 && <div className="d-pop__empty">No match</div>}
        </div>
        <div className="d-msel__foot">
          <span className="d-meta" data-testid="multi-select-count">
            {values.length} selected
          </span>
          <button type="button" className="d-msel__all" disabled={values.length === 0} onClick={() => onChange([])}>
            {all}
          </button>
        </div>
      </AnchoredPanel>
    </>
  );
}
