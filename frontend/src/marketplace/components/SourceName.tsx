import { FolderGit2, Globe } from "lucide-react";
import { isAddress, sourceLabel } from "../model/source";

/**
 * A Source as the screens name it: an address without its `https://`, with the
 * globe; a repository as `owner/name`. `icon="always"` gives a repository its
 * folder icon too (the table of Sources); otherwise only an address has one.
 */
export default function SourceName({ source, icon = "address" }: { source: string; icon?: "address" | "always" }) {
  const address = isAddress(source);
  const Icon = address ? Globe : FolderGit2;
  return (
    <>
      {(address || icon === "always") && <Icon size={14} aria-hidden data-testid={address ? "source-globe" : undefined} />}
      <span className="set-ellipsis">{sourceLabel(source)}</span>
    </>
  );
}
