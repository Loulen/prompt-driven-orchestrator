import { useMemo, useState, type ReactNode } from "react";
import { ChartLine, FileText, ListChecks, Maximize2, Network, Table2, type LucideIcon } from "lucide-react";
import { Button, IconButton } from "../../../shared/ui/kit";
import { useNarrowScreen } from "../../../hooks/usePanelCollapse";
import { ComponentFrameContext } from "./injected/frame";
import type { InjectedKind } from "./injected/catalog";

const KIND_ICON: Record<InjectedKind, LucideIcon> = {
  Table: Table2,
  Chart: ChartLine,
  Form: ListChecks,
  Architecture: Network,
};

/** The icon of a component's kind; a plain artifact's without one. */
export function KindIcon({ kind, className }: { kind?: InjectedKind; className?: string }) {
  const Icon = kind ? KIND_ICON[kind] : FileText;
  return <Icon size={14} strokeWidth={1.5} className={className} aria-hidden />;
}

/**
 * The single frame of a thing posed in the Mode Chat's thread (design
 * CORE-482): a component, or the preview of a live artifact. Its header holds
 * the icon of the kind, the caption, the file and its « live » mark with the
 * time of the write, the component's own tools, then Expand. The thing inside
 * draws no frame of its own.
 *
 * At a phone's width (CORE-484) the header keeps one line: the file and the
 * time go to the caption's tooltip, Expand is an icon, and the diagram's
 * tools are left to the enlarged panel (`toolsInExpand`).
 */
export default function ComponentFrame({
  kind,
  title,
  file,
  live = false,
  time,
  onExpand,
  cut = false,
  testId,
  dataLive,
  children,
}: {
  /** The component's kind; absent: a plain artifact. */
  kind?: InjectedKind;
  title: string;
  /** The file it is written in (`live/costs.md`). */
  file?: string;
  live?: boolean;
  /** When it was written (« 12:47 »). */
  time?: string | null;
  onExpand?: () => void;
  /** Cut the body to a preview (a plain artifact), Expand reaching the rest. */
  cut?: boolean;
  testId: string;
  dataLive?: string;
  children?: ReactNode;
}) {
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const narrow = useNarrowScreen();
  const toolsInExpand = narrow && !!onExpand;
  const slot = useMemo(() => ({ tools, toolsInExpand }), [tools, toolsInExpand]);
  const tip = narrow ? [title, file, time].filter(Boolean).join(" · ") : undefined;
  return (
    <section
      className="chat-art"
      data-kind={kind}
      data-testid={testId}
      data-live={dataLive}
      aria-label={title}
    >
      <header className="chat-art__head">
        <KindIcon kind={kind} className="chat-art__icon" />
        <span className="chat-art__name" title={tip} data-testid="chat-frame-title">
          {title}
        </span>
        {file && !narrow && <code className="chat-art__file">{file}</code>}
        {live && (
          <span className="chat-art__live" data-testid="chat-live-mark">
            live
          </span>
        )}
        <span className="chat-art__sp" />
        {time && !narrow && <span className="chat-art__time">{time}</span>}
        <span ref={setTools} className="chat-art__tools" data-testid="chat-frame-tools" />
        {onExpand &&
          (narrow ? (
            <IconButton icon={Maximize2} label="Expand" onClick={onExpand} data-testid="chat-live-expand" />
          ) : (
            <Button size="sm" icon={Maximize2} onClick={onExpand} data-testid="chat-live-expand">
              Expand
            </Button>
          ))}
      </header>
      {children && (
        <div className="chat-art__body" data-cut={cut ? "" : undefined}>
          {/* Framing one component, the header speaks for it; else what is inside keeps its captions. */}
          {kind ? <ComponentFrameContext.Provider value={slot}>{children}</ComponentFrameContext.Provider> : children}
        </div>
      )}
    </section>
  );
}
