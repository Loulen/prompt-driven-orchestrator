import { CircleCheck } from "lucide-react";

/** The Capabilities an extension declares (its Pouvoirs déclarés), one per line. */
export default function CapabilitiesList({ capabilities }: { capabilities: string[] }) {
  if (capabilities.length === 0) return <p className="mk-note">It declares no capability.</p>;
  return (
    <ul className="mk-caps" data-testid="marketplace-capabilities">
      {capabilities.map((capability) => (
        <li key={capability}>
          <CircleCheck size={14} aria-hidden />
          {capability}
        </li>
      ))}
    </ul>
  );
}
