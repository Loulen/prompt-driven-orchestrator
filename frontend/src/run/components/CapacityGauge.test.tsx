// The Capacité gauge of the status bar (CONTEXT.md « Jauge de capacité »): the
// Runs that hold a place on the places a provider of Runners gives, its lost
// Runners, its waiting Runs, amber once full, the detail on hover, the link.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import CapacityGauge from "./CapacityGauge";
import StatusBar from "../../app/StatusBar";
import type { RunnerCapacity } from "../../shared/generated/RunnerCapacity";
import { useExtensionsStore, type LoadedExtension } from "../../shared/extensions/store";
import { destinationOf, lineCount } from "./capacityText";

function capacity(overrides: Partial<RunnerCapacity> = {}): RunnerCapacity {
  return {
    busy: 7,
    places: 23,
    waiting: 0,
    lost: 0,
    link: null,
    waiting_note: null,
    runners: [
      { name: "east-1", state: "Connected", tone: "done", busy: 2, places: 10 },
      { name: "east-2", state: "Connected", tone: "done", busy: 1, places: 10 },
      { name: "Embedded", state: "Takes Runs", tone: "done", busy: 3, places: 3 },
      { name: "east-3", state: "Lost", tone: "failed", busy: 1, places: null },
    ],
    ...overrides,
  };
}

/** An extension whose `settings/page` is labelled `label`. */
function withSettingsPage(id: string, label: string): LoadedExtension {
  return {
    entry: {
      id,
      ui: { contributions: [{ id: "page", location: "settings/page", label }] },
    },
    status: "ready",
    module: {},
  } as unknown as LoadedExtension;
}

const gauge = () => screen.getByTestId("capacity-gauge");

function hover(el: HTMLElement) {
  fireEvent.pointerEnter(el);
  fireEvent.pointerMove(el);
  act(() => {
    vi.advanceTimersByTime(400);
  });
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  useExtensionsStore.setState({ extensions: [] });
});

describe("the Capacité gauge", () => {
  it("shows the Runs on the places, grey while places are free", () => {
    render(<CapacityGauge capacity={capacity({ busy: 5 })} live={2} cap={3} />);
    expect(gauge()).toHaveTextContent(/^5\/23$/);
    expect(gauge()).toHaveAttribute("data-full", "false");
    expect(screen.queryByTestId("capacity-lost")).toBeNull();
    expect(screen.queryByTestId("capacity-waiting-count")).toBeNull();
  });

  it("turns amber only once full, not a place before", () => {
    const { rerender } = render(<CapacityGauge capacity={capacity({ busy: 22 })} live={0} cap={3} />);
    expect(gauge()).toHaveAttribute("data-full", "false");
    rerender(<CapacityGauge capacity={capacity({ busy: 23 })} live={0} cap={3} />);
    expect(gauge()).toHaveAttribute("data-full", "true");
  });

  it("stays amber past the places, while a Runner drains", () => {
    render(<CapacityGauge capacity={capacity({ busy: 12, places: 10 })} live={1} cap={3} />);
    expect(gauge()).toHaveTextContent(/^12\/10$/);
    expect(gauge()).toHaveAttribute("data-full", "true");
  });

  it("says its lost Runners in red and its waiting Runs in amber", () => {
    render(<CapacityGauge capacity={capacity({ lost: 1, waiting: 2 })} live={3} cap={3} />);
    expect(gauge()).toHaveTextContent(/^7\/23\s*· 1 lost\s*· 2 waiting$/);
    expect(screen.getByTestId("capacity-lost")).toHaveClass("sh-sb__cap-lost");
    expect(screen.getByTestId("capacity-waiting-count")).toHaveClass("sh-sb__cap-wait");
  });

  it("names everything in its accessible label, without a live region", () => {
    const { rerender } = render(<CapacityGauge capacity={capacity({ lost: 1, waiting: 2 })} live={3} cap={3} />);
    expect(gauge()).toHaveAttribute("aria-label", "Capacity: 7 of 23 places taken, 1 Runner lost, 2 Runs waiting");
    expect(gauge()).not.toHaveAttribute("aria-live");
    rerender(<CapacityGauge capacity={capacity({ lost: 2, waiting: 1 })} live={3} cap={3} />);
    expect(gauge()).toHaveAttribute("aria-label", "Capacity: 7 of 23 places taken, 2 Runners lost, 1 Run waiting");
    rerender(<CapacityGauge capacity={capacity()} live={3} cap={3} />);
    expect(gauge()).toHaveAttribute("aria-label", "Capacity: 7 of 23 places taken");
  });

  it("details each Runner, the waiting Runs and the daemon's machine on hover", () => {
    render(
      <CapacityGauge
        capacity={capacity({ lost: 1, waiting: 2, waiting_note: "only the embedded Runner can carry them" })}
        live={3}
        cap={3}
      />,
    );
    hover(gauge());
    const detail = screen.getByTestId("capacity-detail");
    expect(detail).toHaveTextContent("Capacity7/23 Runs");
    const rows = within(detail).getAllByTestId("capacity-runner");
    expect(rows.map((r) => r.textContent)).toEqual([
      "east-1Connected2/10",
      "east-2Connected1/10",
      "EmbeddedTakes Runs3/3",
      "east-3Lost1/—",
    ]);
    expect(rows[3]).toHaveAttribute("data-tone", "failed");
    expect(screen.getByTestId("capacity-waiting")).toHaveTextContent(
      "2 Runs waiting for a place (only the embedded Runner can carry them)",
    );
    expect(screen.getByTestId("capacity-machine")).toHaveTextContent("Daemon machine: 3/3 sessions");
  });

  it("opens its detail on keyboard focus too", () => {
    render(<CapacityGauge capacity={capacity()} live={0} cap={3} />);
    fireEvent.focus(gauge());
    act(() => {
      vi.advanceTimersByTime(400);
    });
    expect(screen.getByTestId("capacity-detail")).toBeInTheDocument();
    expect(screen.queryByTestId("capacity-waiting")).toBeNull();
  });

  it("is a link to where the provider says, named at the foot of its detail", () => {
    useExtensionsStore.setState({ extensions: [withSettingsPage("acme", "Runners")] });
    render(<CapacityGauge capacity={capacity({ link: "#/ext/acme/settings/page" })} live={0} cap={3} />);
    expect(gauge().tagName).toBe("A");
    expect(gauge()).toHaveAttribute("href", "#/ext/acme/settings/page");
    hover(gauge());
    expect(screen.getByTestId("capacity-detail")).toHaveTextContent("Click: Settings › Runners");
    fireEvent.click(gauge());
    expect(window.location.hash).toBe("#/ext/acme/settings/page");
  });

  it("opens a link outside the app in a new tab, unnamed", () => {
    render(<CapacityGauge capacity={capacity({ link: "https://example.org/runners" })} live={0} cap={3} />);
    expect(gauge()).toHaveAttribute("target", "_blank");
    expect(gauge()).toHaveAttribute("rel", "noopener noreferrer");
    hover(gauge());
    expect(screen.getByTestId("capacity-detail")).toHaveTextContent("Click: open the link");
  });

  it("without a link, is no link and names no click", () => {
    render(<CapacityGauge capacity={capacity()} live={0} cap={3} />);
    expect(gauge().tagName).toBe("SPAN");
    hover(gauge());
    expect(screen.getByTestId("capacity-detail")).not.toHaveTextContent("Click");
  });
});

describe("the words of the gauge", () => {
  it("counts a Runner without places as busy/—, or — when it holds nothing", () => {
    expect(lineCount({ name: "a", state: "Draining", tone: "running", busy: 2, places: null })).toBe("2/—");
    expect(lineCount({ name: "e", state: "Takes no Run", tone: "skipped", busy: 0, places: null })).toBe("—");
    expect(lineCount({ name: "b", state: "Connected", tone: "done", busy: 0, places: 10 })).toBe("0/10");
  });

  it("names a page of an extension, a link elsewhere stays unnamed", () => {
    const extensions = [withSettingsPage("acme", "Runners")];
    expect(destinationOf("#/ext/acme/settings/page/x", extensions)).toEqual({ kind: "settings", page: "Runners" });
    expect(destinationOf("#/ext/other/settings/page", extensions)).toEqual({ kind: "link" });
    expect(destinationOf("https://example.org", extensions)).toEqual({ kind: "link" });
  });
});

describe("the status bar's gauge", () => {
  const bar = (sessions: Parameters<typeof StatusBar>[0]["sessions"]) =>
    render(<StatusBar status="connected" sessions={sessions} update={null} onOpenVersion={() => {}} />);

  it("shows the sessions without a provider of Runners", () => {
    bar({ live: 1, cap: 20 });
    expect(screen.getByTestId("session-counter")).toHaveTextContent("1/20");
    expect(screen.queryByTestId("capacity-gauge")).toBeNull();
  });

  it("shows the Capacité in their place when a provider gives it", () => {
    bar({ live: 1, cap: 20, capacity: capacity({ busy: 2, places: 5 }) });
    expect(screen.getByTestId("capacity-gauge")).toHaveTextContent("2/5");
    expect(screen.queryByTestId("session-counter")).toBeNull();
  });
});
