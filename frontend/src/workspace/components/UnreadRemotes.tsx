import { CloudOff } from "lucide-react";
import type { UnreadRemote } from "../../shared/generated/UnreadRemote";
import { TextTooltip } from "../../shared/ui/kit";

/**
 * Under the source branch: each remote of the repository the fetch could not
 * read, by its name and host, git's words on hover. The one the chosen branch
 * comes from (`needed`) says what it stops.
 */
export function UnreadRemotes({
  unread,
  needed,
  testIdPrefix,
}: {
  unread: UnreadRemote[];
  needed: UnreadRemote | undefined;
  testIdPrefix: string;
}) {
  if (unread.length === 0) return null;
  return (
    <ul className="flex flex-col gap-0.5" data-testid={`${testIdPrefix}-unread-remotes`}>
      {unread.map((r) => {
        const stops = r.remote === needed?.remote;
        return (
          <li key={r.remote} className={`text-xs ${stops ? "text-st-failed" : "text-text-3"}`}>
            <TextTooltip text={`${r.url}\n${r.message}`}>
              <span className="inline-flex min-w-0 items-start gap-1.5">
                <CloudOff size={12} strokeWidth={1.5} className="mt-0.5 shrink-0" aria-hidden />
                <span>
                  Remote <span className="font-mono">{r.remote}</span> ({r.host}) was not read
                  {stops && ": a Run from this branch is refused"}
                </span>
              </span>
            </TextTooltip>
          </li>
        );
      })}
    </ul>
  );
}
