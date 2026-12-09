import { Hourglass, LoaderCircle, Moon } from "lucide-react";
import type { RunState } from "../../shared/generated/RunState";
import { setAsideCanvasLine } from "../model/setAside";

const ICONS = { moon: Moon, hourglass: Hourglass, spinner: LoaderCircle } as const;

/**
 * A Run set aside (ADR-0133), as a line above its canvas: since when and how
 * many nodes await you; its Reprise under way; or its wait for a Runner, its
 * place in line.
 */
export function SetAsideLine({ run }: { run: RunState | null }) {
  const nodeCount = Object.values(run?.nodes ?? {}).filter((node) => node.set_aside === true).length;
  const line = setAsideCanvasLine(run?.set_aside, nodeCount);
  if (!line) return null;
  const Icon = ICONS[line.icon];
  return (
    <div
      className="cv-line"
      data-st={line.tone}
      data-phase={run?.set_aside?.phase}
      data-testid="run-set-aside-line"
      role="status"
      title={line.title}
    >
      <Icon size={13} strokeWidth={1.5} className={line.icon === "spinner" ? "d-spin" : undefined} aria-hidden />
      <span className="cv-line__msg">{line.text}</span>
    </div>
  );
}
