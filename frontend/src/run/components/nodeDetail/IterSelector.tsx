import { ChevronDown } from "lucide-react";
import type { IterationInfo } from "../../../shared/generated/IterationInfo";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
} from "../../../shared/ui/dropdown-menu";
import { useNodeDurationMode } from "../../store/nodeDurationModeStore";
import { IterOptionDuration } from "./IterationDuration";
import { StatusIcon } from "../../../shared/ui/kit";
import IterMark from "../IterMark";
import { lastIter } from "../../model/chatPath";

export default function IterSelector({
  iterations,
  selectedIter,
  onSelect,
}: {
  iterations: IterationInfo[];
  selectedIter: number;
  onSelect: (iter: number) => void;
}) {
  // Each iteration's duration reads in the Mode de durée on screen.
  const durationMode = useNodeDurationMode((st) => st.mode);
  // The latest iteration first: it is the one the user usually looks for.
  const latestFirst = [...iterations].sort((a, b) => b.iter - a.iter);
  // The last lap it ran, not how many it ran: a loop member skips the laps its
  // gate did not reach (CORE-512), and « 3/2 » would read as an impossible lap.
  const total = lastIter(iterations);
  return (
    <DropdownMenu>
      <DropdownMenuTrigger className="ri-iter" aria-label={`Iteration ${selectedIter} of ${total}`} title="Iteration">
        <IterMark iter={selectedIter} of={total} title={null} />
        <ChevronDown size={11} strokeWidth={1.5} aria-hidden />
      </DropdownMenuTrigger>
      <DropdownMenuContent className="ri-iter-menu" side="bottom" align="end">
        {latestFirst.map((it) => (
          <DropdownMenuItem
            key={it.iter}
            className="ri-iter-menu__item"
            data-on={it.iter === selectedIter || undefined}
            onClick={() => onSelect(it.iter)}
            data-testid={`iter-option-${it.iter}`}
          >
            <StatusIcon kind="node" status={it.status} size="sm" />
            <IterMark iter={it.iter} of={total} title={null} />
            <span className="ri-iter-menu__dur">
              <IterOptionDuration timing={it} mode={durationMode} />
            </span>
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
