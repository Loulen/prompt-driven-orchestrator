/**
 * Status is colour and shape, never colour alone: each of the six status tones
 * of the palette has its glyph, in the centre of a gear (`StatusGear`, CORE-318).
 * `StatusIcon` draws a Run's or a node's status the way the core does.
 */
import {
  Circle,
  CircleArrowRight,
  CircleCheck,
  CircleDot,
  CircleEllipsis,
  CircleHelp,
  CircleX,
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

/** A status tone's gear in its colour (neutral: a plain circle); it turns while running. Decorative. */
export function ToneIcon({ tone, size = 12 }: { tone: Tone; size?: number }) {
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
 * centre, named. A tone's fixed `shape` keeps its circle (API 0.20).
 */
export function StatusIcon(props: StatusIconProps) {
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
  return <StatusGear glyph={m.glyph} size={size} color={TONE_VAR[m.tone]} label={props.title ?? m.label} />;
}
