import { useState } from "react";
import Markdown from "react-markdown";
import { ChevronDown, ChevronRight } from "lucide-react";
import { brandName } from "../../../../shared/ui/brand/brand";
import { MARKDOWN_COMPONENTS, REMARK_PLUGINS } from "../../../../shared/markdown/plugins";

/** The prompt PDO gave the agent, folded on a dotted line at the head of the thread. */
export default function BriefRow({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const Chevron = open ? ChevronDown : ChevronRight;
  return (
    <div className="ri-cv__brief" data-testid="conversation-brief">
      <button type="button" className="ri-cv__briefline" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <Chevron size={13} strokeWidth={1.5} aria-hidden />
        <span>Instructions {brandName()} gave the agent</span>
      </button>
      {open && (
        <div className="artifact-markdown ri-cv__md ri-cv__briefbody" data-testid="conversation-brief-body">
          <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
            {text}
          </Markdown>
        </div>
      )}
    </div>
  );
}
