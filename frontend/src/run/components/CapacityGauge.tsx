import type { MouseEvent } from "react";
import { Server } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { RunnerCapacity } from "../../shared/generated/RunnerCapacity";
import { followDeepLink, isDeepLink, isPipelineLink, isRunLink } from "../../shared/extensions/deepLink";
import { useExtensionsStore } from "../../shared/extensions/store";
import { TooltipLayer } from "../../shared/ui/kit/tip";
import { destinationOf, isFull, lineCount, type Destination } from "./capacityText";

interface Props {
  /** What the provider of Runners says of their Capacité. */
  capacity: RunnerCapacity;
  /** Live sessions on the daemon's machine. */
  live: number;
  /** The session cap of the daemon's machine. */
  cap: number;
}

/** Whether the app follows `href` itself (a deep link) instead of the browser. */
function inApp(href: string): boolean {
  return isDeepLink(href) || isRunLink(href) || isPipelineLink(href);
}

/** The foot of the tooltip: where a click goes. */
function useClickHint(destination: Destination | null): string | null {
  const { t } = useTranslation("app");
  if (!destination) return null;
  if (destination.kind === "settings") return t("capacity.click.settings", { page: destination.page });
  if (destination.kind === "page") return t("capacity.click.page", { page: destination.page });
  return t("capacity.click.link");
}

/** The detail of the gauge: each Runner, the Runs waiting, the daemon's machine, the click. */
function CapacityDetail({ capacity, live, cap, hint }: Props & { hint: string | null }) {
  const { t } = useTranslation("app");
  return (
    <span className="sh-sb__ops sh-sb__cap-pop" data-testid="capacity-detail">
      <span className="d-pop__group sh-sb__cap-head">
        <span>{t("capacity.title")}</span>
        <span className="d-pop__hint">{t("capacity.runs", { busy: capacity.busy, places: capacity.places })}</span>
      </span>
      {capacity.runners.map((line, i) => (
        <span key={`${line.name}-${i}`} className="d-pop__row" data-testid="capacity-runner" data-tone={line.tone}>
          <span className="d-pop__mark">
            <span className="d-pop__dot" aria-hidden />
          </span>
          <span className="d-pop__label">{line.name}</span>
          <span className="sh-sb__cap-state">{line.state}</span>
          <span className="d-pop__hint">{lineCount(line)}</span>
        </span>
      ))}
      {capacity.waiting > 0 && (
        <span className="sh-sb__cap-line sh-sb__cap-waiting" data-testid="capacity-waiting">
          {capacity.waiting_note
            ? t("capacity.waitingWithNote", { count: capacity.waiting, note: capacity.waiting_note })
            : t("capacity.waitingLine", { count: capacity.waiting })}
        </span>
      )}
      <span className="sh-sb__cap-line" data-testid="capacity-machine">
        {t("capacity.machine", { live, cap })}
      </span>
      {hint && <span className="sh-sb__cap-foot">{hint}</span>}
    </span>
  );
}

/**
 * The Capacité gauge of the status bar (CONTEXT.md « Jauge de capacité »),
 * in the place of the sessions counter when a provider of Runners gives it:
 * the Runs that hold a place on the places, `· N lost` in red, `· N waiting`
 * in amber, the whole item amber once full (past it included). Hover or focus
 * details it; a click goes where the provider says. No live region: it changes
 * too often to be announced each time.
 */
export default function CapacityGauge({ capacity, live, cap }: Props) {
  const { t } = useTranslation("app");
  const extensions = useExtensionsStore((s) => s.extensions);
  const link = capacity.link ?? null;
  const hint = useClickHint(link ? destinationOf(link, extensions) : null);
  const full = isFull(capacity);
  const parts = [t("capacity.aria.taken", { busy: capacity.busy, places: capacity.places })];
  if (capacity.lost > 0) parts.push(t("capacity.aria.lost", { count: capacity.lost }));
  if (capacity.waiting > 0) parts.push(t("capacity.aria.waiting", { count: capacity.waiting }));
  const label = parts.join(", ");

  const content = (
    <>
      <Server size={13} strokeWidth={1.5} aria-hidden />
      <span className="sh-sb__num">
        {capacity.busy}/{capacity.places}
      </span>
      {capacity.lost > 0 && (
        <span className="sh-sb__cap-lost" data-testid="capacity-lost">
          · {t("capacity.lost", { count: capacity.lost })}
        </span>
      )}
      {capacity.waiting > 0 && (
        <span className="sh-sb__cap-wait" data-testid="capacity-waiting-count">
          · {t("capacity.waiting", { count: capacity.waiting })}
        </span>
      )}
    </>
  );
  const common = {
    className: "sh-sb__item sh-sb__cap",
    "data-testid": "capacity-gauge",
    "data-full": full,
    "aria-label": label,
  };
  const onClick = (event: MouseEvent<HTMLAnchorElement>) => {
    if (!link || !inApp(link)) return;
    if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    followDeepLink(link);
  };
  const item = link ? (
    <a {...common} href={link} onClick={onClick} {...(inApp(link) ? {} : { target: "_blank", rel: "noopener noreferrer" })}>
      {content}
    </a>
  ) : (
    <span {...common} tabIndex={0}>
      {content}
    </span>
  );

  return (
    <TooltipLayer
      side="top"
      bubbleClassName="d-pop sh-sb__pop"
      content={<CapacityDetail capacity={capacity} live={live} cap={cap} hint={hint} />}
    >
      {item}
    </TooltipLayer>
  );
}
