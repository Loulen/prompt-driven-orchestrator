import { useState } from "react";
import { Plus } from "lucide-react";
import { useRefusal } from "../../../shared/authorization/useRefusals";
import { IconButton, toast } from "../../../shared/ui/kit";
import { sourceLabel } from "../../../marketplace/model/source";
import { useSourcesStore } from "../../../marketplace/store/sourcesStore";
import Section from "../settingsSurface/Section";
import AddSourceModal from "./AddSourceModal";
import SourcesPanel from "./SourcesPanel";

/** Settings › Extensions › Sources: where an Administrator adds, reads, secures and removes Sources. */
export default function SourcesSection({ active }: { active: boolean }) {
  const [adding, setAdding] = useState(false);
  const refusal = useRefusal({ resource: "extension_source", verb: "create" }, active);
  const changed = useSourcesStore((s) => s.changed);
  return (
    <Section section={{ id: "sources", label: "Sources", ownPersistence: true }}
      tools={<IconButton icon={Plus} label="Add a Source…" size="sm" disabledReason={refusal} onClick={() => setAdding(true)} />}
    >
      <SourcesPanel active={active} onAdd={() => setAdding(true)} />
      {adding && (
        <AddSourceModal
          onClose={() => setAdding(false)}
          onAdded={(source) => {
            toast(source.error ? `${sourceLabel(source.repo)} added, but it could not be read.` : `${sourceLabel(source.repo)} added.`, source.error ? "error" : "success");
            void changed();
          }}
        />
      )}
    </Section>
  );
}
