import { Info } from "lucide-react";
import type { ResolvedVar } from "../../shared/generated/ResolvedVar";
import { Section } from "../../shared/ui/kit";
import { SECRET_MASK } from "../../workspace/model/envVars";

export const NODE_ENV_NOTE =
  "Values at this node's launch, tokens resolved ({run_dir}/target). Declared in the pipeline's env key for the node layer; a later change applies to sessions launched after it.";

/**
 * The Config tab's « Environment » (CORE-382): the declared variables the node's session
 * received at spawn, tokens resolved, each with the layer that won; a secret masked.
 */
export default function NodeEnvSection({ vars }: { vars: ResolvedVar[] }) {
  return (
    <Section title="Environment" count={vars.length}>
      {vars.length === 0 ? (
        <span className="ei-meta" data-testid="node-config-env-empty">
          No declared variable
        </span>
      ) : (
        <div className="ei-env" role="table" aria-label="Environment at spawn" data-testid="node-config-env">
          <div className="ei-env__row ei-env__row--head" role="row">
            <span role="columnheader">Name</span>
            <span role="columnheader">At spawn</span>
            <span role="columnheader">Layer</span>
          </div>
          {vars.map((v) => {
            const value = v.secret ? SECRET_MASK : (v.value ?? "");
            return (
              <div key={v.name} className="ei-env__row" role="row" data-testid={`node-config-env-${v.name}`}>
                <span role="cell" className="ei-trunc d-mono" title={v.name}>
                  {v.name}
                </span>
                <span role="cell" className="ei-env__value d-mono" title={v.secret ? "Secret: never read back" : value}>
                  {value}
                </span>
                <span role="cell" className="ei-env__layer">
                  {v.secret ? `${v.layer} · secret` : v.layer}
                </span>
              </div>
            );
          })}
        </div>
      )}
      <div className="ei-note ei-note--info" data-testid="node-config-env-note">
        <Info size={12} strokeWidth={1.5} aria-hidden />
        <span>{NODE_ENV_NOTE}</span>
      </div>
    </Section>
  );
}
