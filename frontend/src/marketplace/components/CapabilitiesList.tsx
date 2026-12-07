import { CircleCheck, CircleHelp, ShieldAlert, ShieldHalf } from "lucide-react";
import type { PowerLine } from "../../shared/generated/PowerLine";
import type { Powers } from "../../shared/generated/Powers";
import { Banner } from "../../shared/ui/kit";

/**
 * What an extension will do in PDO (its Pouvoirs déclarés), as the core wrote
 * it from what the extension declares: « Rights and identity » first and
 * framed, then what it does, then what it adds, each line with its origin;
 * under them, always, the warning that it runs unconfined. The same block in
 * the Capabilities tab, the install window and Settings › Extensions.
 */
export default function CapabilitiesList({ powers }: { powers: Powers }) {
  const rights = powers.lines.filter((line) => line.group === "rights");
  const others = powers.lines.filter((line) => line.group !== "rights");
  return (
    <div className="mk-powers" data-testid="marketplace-capabilities">
      {rights.length > 0 && (
        <section className="mk-rights" aria-label="Rights and identity" data-testid="marketplace-rights">
          <h3 className="mk-rights__title">
            <ShieldHalf size={14} aria-hidden />
            Rights and identity
          </h3>
          <PowerLines lines={rights} />
        </section>
      )}
      {others.length > 0 && <PowerLines lines={others} />}
      <Banner tone="awaiting" icon={ShieldAlert} wrap title={powers.warning.title} text={powers.warning.text} />
    </div>
  );
}

function PowerLines({ lines }: { lines: PowerLine[] }) {
  return (
    <ul className="mk-caps">
      {lines.map((line) => {
        const Icon = line.unknown ? CircleHelp : CircleCheck;
        return (
          <li key={`${line.group}:${line.origin}`} data-unknown={line.unknown ? "true" : undefined}>
            <Icon size={14} aria-hidden />
            <span className="mk-caps__label">{line.label}</span>
            <span className="mk-caps__origin">{line.origin}</span>
          </li>
        );
      })}
    </ul>
  );
}
