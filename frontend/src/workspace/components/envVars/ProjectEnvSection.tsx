import FormRow, { FormSection } from "../../../shared/ui/FormRow";
import type { EnvRow, InheritedVar } from "../../model/envVars";
import EnvVarsEditor from "./EnvVarsEditor";

/**
 * The Project modal's « Environment » (CORE-382): the Projet layer of the declared
 * variables over the instance's, which it inherits (dashed, a `+` redefines a name here).
 * Written with the modal's Save.
 */
export default function ProjectEnvSection({
  rows,
  onChange,
  inherited,
  error,
  disabled = false,
}: {
  rows: EnvRow[];
  onChange: (rows: EnvRow[]) => void;
  inherited: InheritedVar[];
  /** The daemon's refusal of the last write (a `400` naming the variable). */
  error: string | null;
  /** The layer has not loaded (or failed to): nothing to edit, nothing written. */
  disabled?: boolean;
}) {
  return (
    <FormSection label="Environment" testId="project-env-section">
      <FormRow label="Variables" title="Put in the environment of every session of this project's Runs" top>
        <div className="env-ed__host">
          <EnvVarsEditor rows={rows} onChange={onChange} layer="project" inherited={inherited} disabled={disabled} testId="project-env" />
          {error && (
            <span className="ln-err" role="alert" data-testid="project-env-error">
              {error}
            </span>
          )}
        </div>
      </FormRow>
    </FormSection>
  );
}
