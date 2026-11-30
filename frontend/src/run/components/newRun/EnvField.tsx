import { ChevronDown, ChevronRight } from "lucide-react";
import FormRow from "../../../shared/ui/FormRow";
import EnvVarsEditor from "../../../workspace/components/envVars/EnvVarsEditor";
import { envSummary } from "../../../workspace/model/envVars";
import type { RunEnv } from "../../store/newRun/useRunEnv";

/**
 * New Run's « Env » row (CORE-382): collapsed, one line counting what the Run inherits
 * (instance, Projet) and what it sets; open, the editor of the Run layer, the inherited
 * variables dashed with a `+` that redefines one for this Run.
 */
export default function EnvField({ env }: { env: RunEnv }) {
  const { rows, setRows, expanded, setExpanded, inherited, valid } = env;
  const Chevron = expanded ? ChevronDown : ChevronRight;
  return (
    <FormRow label="Env" title="Environment variables of this Run's sessions, on top of the instance and project layers" top>
      <div className="env-ed__host" data-testid="run-env-field">
        <button
          type="button"
          className="ln-prov__toggle env-ed__toggle"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
          data-testid="run-env-toggle"
        >
          <Chevron size={12} strokeWidth={1.5} aria-hidden className="ln-faint" />
          <span className="ln-faint" data-testid="run-env-summary">
            {envSummary(inherited, rows, "Run")}
          </span>
          {!valid && <span className="ln-err">· a name to fix</span>}
        </button>
        {expanded && <EnvVarsEditor rows={rows} onChange={setRows} layer="run" inherited={inherited} testId="run-env" />}
      </div>
    </FormRow>
  );
}
