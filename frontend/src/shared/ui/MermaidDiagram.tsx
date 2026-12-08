import { useMermaidSvg } from "./useMermaidSvg";

/** The raw source, shown when a diagram does not render (ADR-0013, surface-don't-mask). */
export function MermaidFallback({ source }: { source: string }) {
  return (
    <pre data-testid="mermaid-error">
      <code>{source}</code>
    </pre>
  );
}

export default function MermaidDiagram({ source }: { source: string }) {
  const rendered = useMermaidSvg(source);
  if (rendered.status === "failed") return <MermaidFallback source={source} />;
  if (rendered.status === "pending") return <div className="mermaid-block" aria-busy="true" />;
  return (
    <div
      className="mermaid-block"
      data-testid="mermaid-diagram"
      dangerouslySetInnerHTML={{ __html: rendered.svg }}
    />
  );
}
