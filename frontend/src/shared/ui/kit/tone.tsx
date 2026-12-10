/**
 * Status is colour and shape, never colour alone: each of the six status tones
 * of the palette has its glyph, in the centre of a gear (`StatusGear`, CORE-318).
 * `StatusIcon` draws a Run's or a node's status the way the core does. With
 * « Gear status icons » off (CORE-459, `gearStatusIcons.ts`), the glyphs of
 * before come back: a lucide icon, running a spinner.
 */
import {
  Archive,
  Circle,
  CircleArrowRight,
  CircleCheck,
  CircleDot,
  CircleEllipsis,
  CircleHelp,
  CirclePause,
  CircleSlash,
  CircleStop,
  CircleX,
  Clock,
  Hourglass,
  LoaderCircle,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { TONE_VAR, toneColor, type StatusShape, type StatusTone, type Tone } from "./tones";
import type { NodeStatus } from "../../generated/NodeStatus";
import type { RunStatus } from "../../generated/RunStatus";
import { NODE_STATUS, RUN_STATUS } from "./statusMeta";
import { StatusGear } from "./statusGear";
import { statusStroke, type StatusGlyph } from "./statusGlyph";
import { useGearStatusIcons } from "./gearStatusIcons";

/** The glyph a status tone wears in its gear, when no Run's or node's status names one. */
const TONE_GLYPH: Record<StatusTone, StatusGlyph> = {
  running: "hub",
  awaiting: "question",
  done: "check",
  blocked: "stop",
  failed: "cross",
  skipped: "arrow",
};

/** A tone's symbol in a message (Banner, Chip): no status, so no gear. */
const TONE_SYMBOL: Record<Tone, LucideIcon> = {
  neutral: Circle,
  running: LoaderCircle,
  awaiting: CircleHelp,
  done: CircleCheck,
  blocked: TriangleAlert,
  failed: CircleX,
  skipped: CircleArrowRight,
};

/** A status glyph's icon of before CORE-318, when the Status icons are no gears. */
const GLYPH_ICON: Record<StatusGlyph, LucideIcon> = {
  hub: LoaderCircle,
  none: Circle,
  check: CircleCheck,
  question: CircleHelp,
  cross: CircleX,
  pause: CirclePause,
  stop: CircleStop,
  arrow: CircleArrowRight,
  slash: CircleSlash,
  hourglass: Hourglass,
  clock: Clock,
  archive: Archive,
};

/**
 * A Status icon as it was before CORE-318: the lucide icon in the tone's colour,
 * the spinner turning (`d-status-spinner`, still under reduced-motion).
 * `label` names it (`role="img"`), or it is decorative.
 */
function StatusLucideIcon({
  icon: Icon,
  size,
  color,
  label,
}: {
  icon: LucideIcon;
  size: number;
  color: string;
  label?: string;
}) {
  return (
    <Icon
      size={size}
      strokeWidth={statusStroke(size)}
      color={color}
      className={Icon === LoaderCircle ? "d-status-spinner" : undefined}
      style={{ flex: "none" }}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
    >
      {label && <title>{label}</title>}
    </Icon>
  );
}

/** The fixed shapes of a status that is no Run's: none of them spins. */
const SHAPE_ICON: Record<StatusShape, LucideIcon> = {
  todo: Circle,
  doing: CircleDot,
  review: CircleEllipsis,
  done: CircleCheck,
};

/**
 * A message's tone symbol (Banner, Chip, a node's banner): a lucide icon in the
 * tone's colour, spinning (`d-spin`) while running. A message is no Status icon
 * (CORE-318): it keeps its symbol. Decorative.
 */
export function ToneSymbol({ tone, size = 12 }: { tone: Tone; size?: number }) {
  const Icon = TONE_SYMBOL[tone];
  return (
    <Icon
      size={size}
      strokeWidth={statusStroke(size)}
      color={toneColor(tone)}
      className={tone === "running" ? "d-spin" : undefined}
      aria-hidden
      style={{ flex: "none" }}
    />
  );
}

/**
 * A status tone's gear in its colour (neutral: a plain circle); it turns while
 * running. Its icon of before when the Status icons are no gears. Decorative.
 */
export function ToneIcon({ tone, size = 12 }: { tone: Tone; size?: number }) {
  const gear = useGearStatusIcons();
  if (!gear && tone !== "neutral") return <StatusLucideIcon icon={TONE_SYMBOL[tone]} size={size} color={toneColor(tone)} />;
  if (tone === "neutral") {
    return (
      <Circle size={size} strokeWidth={statusStroke(size)} color={toneColor(tone)} aria-hidden style={{ flex: "none" }} />
    );
  }
  return <StatusGear glyph={TONE_GLYPH[tone]} size={size} color={TONE_VAR[tone]} />;
}

export type StatusIconProps = {
  /** 12 (`sm`, in dense rows and chips), 14 (`md`), or px. */
  size?: "sm" | "md" | number;
  /** The tooltip and accessible name; the status's word by default. */
  title?: string;
} & (
  | { kind: "run"; status: RunStatus | "stalled" }
  | { kind: "node"; status: NodeStatus }
  | {
      kind: "tone";
      status: StatusTone;
      label: string;
      /** A fixed shape instead of the tone's icon (API 0.20), in the tone's colour. */
      shape?: StatusShape | null;
    }
);

/**
 * A status as the core draws it: its gear in its tone, the status's glyph in the
 * centre, named; its icon of before when the Status icons are no gears
 * (CORE-459). A tone's fixed `shape` keeps its circle (API 0.20).
 */
export function StatusIcon(props: StatusIconProps) {
  const gear = useGearStatusIcons();
  const size = props.size === "sm" ? 12 : typeof props.size === "number" ? props.size : 14;
  if (props.kind === "tone" && props.shape) {
    const Icon = SHAPE_ICON[props.shape];
    const label = props.title ?? props.label;
    return (
      <Icon
        size={size}
        strokeWidth={statusStroke(size)}
        color={TONE_VAR[props.status]}
        style={{ flex: "none" }}
        role="img"
        aria-label={label}
      >
        <title>{label}</title>
      </Icon>
    );
  }
  const m =
    props.kind === "run"
      ? RUN_STATUS[props.status]
      : props.kind === "node"
        ? NODE_STATUS[props.status]
        : { label: props.label, tone: props.status, glyph: TONE_GLYPH[props.status] };
  const label = props.title ?? m.label;
  if (!gear) {
    // A tone was drawn with its message's symbol before (blocked: a warning).
    const icon = props.kind === "tone" ? TONE_SYMBOL[props.status] : GLYPH_ICON[m.glyph];
    return <StatusLucideIcon icon={icon} size={size} color={TONE_VAR[m.tone]} label={label} />;
  }
  return <StatusGear glyph={m.glyph} size={size} color={TONE_VAR[m.tone]} label={label} />;
}
