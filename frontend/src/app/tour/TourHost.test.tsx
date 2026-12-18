/**
 * A tour end to end in jsdom (#823): Escape quits, a menu keeps its own Escape,
 * the end card writes the "done" key and the failure card names what was missing.
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect, useRef, useState } from "react";
import TourHost from "./TourHost";
import { useTour } from "../../hooks/useTour";
import { loadTourOffered, loadToursDone } from "../../lib/tourMemory";
import { registerTransientOverlay } from "../../lib/overlays";
import { registerCanvasReveal } from "../../lib/canvasReveal";
import { FIRST_PIPELINE_TOUR, OVERVIEW_TOUR } from "../../lib/tours";
import type { TourDef } from "../../lib/tourDef";
import type { TourRunEntry } from "../../hooks/tour/tourObservation";
import { firstRunName } from "../../lib/tours/firstRunPreparation";

/** Two steps, so the first can complete without ending the tour. */
const TOUR: TourDef = {
  id: "first-pipeline",
  title: "First pipeline",
  blurb: "",
  minutes: 1,
  recapIntro: "You built `tutorial-implement-test`.",
  recap: [{ label: "implementer", text: "does the work" }],
  steps: [
    {
      id: "one",
      title: "Click the thing",
      body: "The first step.",
      target: () => ["#target"],
      waitingFor: "the thing",
      done: (o) => o.present("#opened"),
    },
    {
      id: "two",
      title: "Read this",
      body: "The last step.",
      target: () => ["#gone"],
      waitingFor: "the Prompt field of the selected node",
      failureHint: "The pane was closed.",
    },
  ],
};

/** The next leg of a Full tour, for the handover (#825). One acknowledge step. */
const NEXT_TOUR: TourDef = {
  id: "first-run",
  title: "First run",
  blurb: "",
  minutes: 1,
  recapIntro: "You ran a Run.",
  recap: [],
  steps: [
    {
      id: "only",
      title: "Click the thing",
      body: "The only step.",
      target: () => ["#target"],
      waitingFor: "the thing",
    },
  ],
};

/**
 * Something built like the markdown artifact viewer: a full-screen backdrop that
 * blocks the app, and knows how to close itself when asked (#825). The real one
 * is what *First run* leaves open on its last step.
 */
function FakeOverlay({ onClose }: { onClose: () => void }) {
  useEffect(() => registerTransientOverlay(onClose), [onClose]);
  return <div data-testid="fake-overlay" className="fixed inset-0" />;
}

function Harness({ showWelcome = false, tour = TOUR, chain = [] as TourDef[] }: { showWelcome?: boolean; tour?: TourDef; chain?: TourDef[] }) {
  const controller = useTour([]);
  const [overlay, setOverlay] = useState(false);
  const [opened, setOpened] = useState(false);
  const [answered, setAnswered] = useState(false);
  const [tutorials, setTutorials] = useState(false);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(tour, chain)}>
        start
      </button>
      <button data-testid="open-overlay" onClick={() => setOverlay(true)}>
        open overlay
      </button>
      {overlay && <FakeOverlay onClose={() => setOverlay(false)} />}
      <div id="target">
        <button data-testid="do-it" onClick={() => setOpened(true)}>
          do it
        </button>
        {/* Takes `#opened` away again — a step's target can stop resolving
            without the user having done anything wrong (#824). */}
        <button data-testid="undo-it" onClick={() => setOpened(false)}>
          undo it
        </button>
      </div>
      {opened && <div id="opened" />}
      {answered && <div data-testid="answered" />}
      {tutorials && <div data-testid="tutorials-open" />}
      <TourHost
        controller={controller}
        showWelcome={showWelcome && !answered}
        onWelcomeAnswered={() => setAnswered(true)}
        onOpenTutorials={() => setTutorials(true)}
      />
    </>
  );
}

/** jsdom lays nothing out, so every box is zero and a tour would see no target. */
function stubLayout() {
  const rect = { width: 10, height: 10, top: 0, left: 0, bottom: 10, right: 10, x: 0, y: 0 };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({
    ...rect,
    toJSON: () => rect,
  } as DOMRect);
}

/** Let the machine's interval fire; it only ever reads, so one tick is enough. */
function tick(ms = 200) {
  act(() => {
    vi.advanceTimersByTime(ms);
  });
}

beforeEach(() => {
  localStorage.clear();
  stubLayout();
  vi.useFakeTimers({ shouldAdvanceTime: true });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

describe("running a tour", () => {
  it("lights the target and tracks the step", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(screen.getByTestId("projecteur")).toBeInTheDocument();
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("First pipeline");
    expect(screen.getByTestId("tour-progress")).toHaveTextContent("1/2");
  });

  it("advances on the real gesture, with no extra click", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "two");
  });

  /**
   * FP of CORE-227: the first click on Next after pasting was lost two times
   * out of three. Pressing it blurred the field just pasted into; the field
   * re-rendered under the press (several commit on blur) and the card moved
   * with its hole before the release, so the click landed nowhere. The card's
   * buttons act on the click and leave the focus where it is.
   */
  it("keeps the focus in the field on a press of the card's buttons", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    const next = screen.getByTestId("tour-next");
    // `dispatchEvent` answers false when the default — moving the focus — is prevented.
    expect(fireEvent.mouseDown(next)).toBe(false);
  });

  it("quits on Escape, and says where to find the tour again", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().keyboard("{Escape}");
    expect(screen.queryByTestId("projecteur")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-quit-notice")).toHaveTextContent("Tour closed · Settings › General › Tutorials");
    // Quitting mid-tour marks nothing.
    expect(loadToursDone()).toEqual({});
  });

  it("lets an open menu keep Escape for itself", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    const menu = document.createElement("div");
    menu.setAttribute("role", "menu");
    document.body.appendChild(menu);
    await user().keyboard("{Escape}");
    expect(screen.getByTestId("projecteur")).toBeInTheDocument();
    menu.remove();
  });

  /**
   * #825 — the tour asks the reader to type into the agent's own tmux session.
   * Escape in there is the agent's key (vim, the harness's own menus), so the
   * step the tour just asked for must not be the step that throws it away.
   * Checked on the keystroke's TARGET, not on the terminal's presence: it is on
   * screen for four steps, and Escape anywhere else still quits.
   */
  it("lets the node's terminal keep Escape while it has the keystroke", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();

    const terminal = document.createElement("div");
    terminal.setAttribute("data-testid", "tmux-terminal");
    const input = document.createElement("input");
    terminal.appendChild(input);
    document.body.appendChild(terminal);

    input.focus();
    await user().keyboard("{Escape}");
    expect(screen.getByTestId("projecteur")).toBeInTheDocument();

    // …and the same key, aimed anywhere else, still quits.
    input.blur();
    await user().keyboard("{Escape}");
    expect(screen.queryByTestId("projecteur")).not.toBeInTheDocument();
    terminal.remove();
  });

  it("quits from the popover's own button", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("tour-quit"));
    expect(screen.queryByTestId("projecteur")).not.toBeInTheDocument();
  });
});

/**
 * #911 FP: a straight vertical edge is an SVG path whose box is zero wide —
 * a box ignores the stroke — yet it is on screen and clickable. The tour must
 * see it; a zero-wide HTML element still reads as not laid out.
 */
describe("a zero-wide target", () => {
  const LINE_TOUR: TourDef = {
    ...TOUR,
    steps: [{ ...TOUR.steps[0], target: () => ["#line"], waitingFor: "the edge", targetTimeoutMs: 1_000 }],
  };

  function stubZeroWide() {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      const line = this.id === "line";
      const rect = line
        ? { width: 0, height: 73, top: 10, left: 700, bottom: 83, right: 700, x: 700, y: 10 }
        : { width: 10, height: 10, top: 0, left: 0, bottom: 10, right: 10, x: 0, y: 0 };
      return { ...rect, toJSON: () => rect } as DOMRect;
    });
  }

  it("counts a vertical SVG edge as present", async () => {
    stubZeroWide();
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.id = "line";
    svg.appendChild(path);
    document.body.appendChild(svg);
    render(<Harness tour={LINE_TOUR} />);
    await user().click(screen.getByTestId("start"));
    tick(2_000);
    expect(screen.queryByTestId("tour-failed-card")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "one");
    svg.remove();
  });

  it("still counts a zero-wide HTML element as missing", async () => {
    stubZeroWide();
    const div = document.createElement("div");
    div.id = "line";
    document.body.appendChild(div);
    render(<Harness tour={LINE_TOUR} />);
    await user().click(screen.getByTestId("start"));
    tick(1_200);
    tick(200);
    expect(screen.getByTestId("tour-failed-card")).toBeInTheDocument();
    div.remove();
  });
});

/**
 * *First run* step 4 (#824): the explorer opens on `/tmp`, and the step rings the
 * dialog while its listing loads, then the `pdo-tutorial` row once that row is
 * there. Keyed on the step alone, the one scroll of the step was spent on the
 * dialog — and on a host with a busy `/tmp`, the row sat eleven thousand pixels
 * below the fold with nothing on screen for the user to click.
 */
describe("scrolling the target into view", () => {
  const REAIMING_TOUR: TourDef = {
    ...TOUR,
    id: "first-run",
    steps: [
      {
        id: "one",
        title: "Pick the row",
        body: "The row only appears once the listing has loaded.",
        // The two-beat target of `pick-repo`, in miniature.
        target: (o) => (o.present("#opened") ? ["#opened"] : ["#target"]),
        waitingFor: "the row",
      },
    ],
  };

  /** `#opened` lands far below the fold; everything else is comfortably in view. */
  function stubFarRow() {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
      this: Element,
    ) {
      const far = this instanceof HTMLElement && this.id === "opened";
      const rect = far
        ? { width: 200, height: 20, top: 11_000, left: 0, bottom: 11_020, right: 200, x: 0, y: 11_000 }
        : { width: 10, height: 10, top: 0, left: 0, bottom: 10, right: 10, x: 0, y: 0 };
      return { ...rect, toJSON: () => rect } as DOMRect;
    });
  }

  it("scrolls again when the step re-aims at a target that only just appeared", async () => {
    const scrollIntoView = vi.fn();
    const original = Element.prototype.scrollIntoView;
    Element.prototype.scrollIntoView = scrollIntoView;
    stubFarRow();
    try {
      render(<Harness tour={REAIMING_TOUR} />);
      await user().click(screen.getByTestId("start"));
      tick();
      // The first aim (`#target`) is already in view: nothing to scroll.
      expect(scrollIntoView).not.toHaveBeenCalled();

      await user().click(screen.getByTestId("do-it"));
      tick();

      expect(scrollIntoView).toHaveBeenCalledTimes(1);
      expect((scrollIntoView.mock.instances[0] as HTMLElement).id).toBe("opened");

      // …and it does not keep scrolling: the aim has not changed, so the user's
      // own scrolling is theirs from here on.
      tick(1_000);
      expect(scrollIntoView).toHaveBeenCalledTimes(1);

      // Leaving the row and coming back — climbing a folder out of `/tmp` and
      // returning — puts it in front of the user again rather than leaving them
      // with a dimmed dialog and nothing to click.
      await user().click(screen.getByTestId("undo-it"));
      tick();
      await user().click(screen.getByTestId("do-it"));
      tick();
      expect(scrollIntoView).toHaveBeenCalledTimes(2);
    } finally {
      // jsdom ships no `scrollIntoView`: putting `undefined` back would leave an
      // own property that throws for every later test in this file.
      if (original) Element.prototype.scrollIntoView = original;
      else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    }
  });

  /**
   * A canvas card cannot be scrolled to (#825, FP iteration 2). It is absolutely
   * positioned inside a transformed viewport, so `scrollIntoView` moves nothing —
   * and the *First pipeline* tour dead-ended on « click the new card » with the
   * card drawn past the right edge of the canvas and the overlay owning the
   * wheel. The canvas is asked instead.
   */
  const CANVAS_TOUR: TourDef = {
    ...TOUR,
    id: "first-run",
    steps: [
      {
        id: "one",
        title: "Click the new card",
        body: "The inspector follows it.",
        target: () => ['.react-flow__node[data-id="n1"]'],
        waitingFor: "the new node on the canvas",
      },
    ],
  };

  it("asks the canvas for a node target instead of scrolling the page", async () => {
    const reveal = vi.fn();
    const off = registerCanvasReveal(reveal);
    const card = document.createElement("div");
    card.className = "react-flow__node";
    card.setAttribute("data-id", "n1");
    document.body.appendChild(card);
    try {
      render(<Harness tour={CANVAS_TOUR} />);
      await user().click(screen.getByTestId("start"));
      tick();

      expect(reveal).toHaveBeenCalledWith(["n1"]);
      // Once per aim, like the scroll: a canvas re-centring itself ten times a
      // second would be yanking the graph around under the reader's mouse.
      tick(1_000);
      expect(reveal).toHaveBeenCalledTimes(1);
    } finally {
      off();
      card.remove();
    }
  });

  /** CORE-609: « Connect tester to End » lights two cards; asking for the first
   *  one only left End under the inspector. Both are asked for, together. */
  it("asks the canvas for every card a step lights, together and once", async () => {
    const reveal = vi.fn();
    const off = registerCanvasReveal(reveal);
    const cards = ["n1", "n2"].map((id) => {
      const card = document.createElement("div");
      card.className = "react-flow__node";
      card.setAttribute("data-id", id);
      document.body.appendChild(card);
      return card;
    });
    const tour: TourDef = {
      ...CANVAS_TOUR,
      steps: [
        {
          ...CANVAS_TOUR.steps[0],
          target: () => ['.react-flow__node[data-id="n1"]', '.react-flow__node[data-id="n2"]'],
        },
      ],
    };
    try {
      render(<Harness tour={tour} />);
      await user().click(screen.getByTestId("start"));
      tick();

      expect(reveal).toHaveBeenCalledWith(["n1", "n2"]);
      tick(1_000);
      expect(reveal).toHaveBeenCalledTimes(1);
    } finally {
      off();
      cards.forEach((card) => card.remove());
    }
  });

  it("leaves an ordinary target to the page's own scrolling", async () => {
    const reveal = vi.fn();
    const off = registerCanvasReveal(reveal);
    try {
      render(<Harness />);
      await user().click(screen.getByTestId("start"));
      tick();
      expect(reveal).not.toHaveBeenCalled();
    } finally {
      off();
    }
  });
});

describe("the two ways a tour ends", () => {
  it("recaps at the end, and only Finish marks it done", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    // Step two is an acknowledge step: its `Next` finishes the tour.
    await user().click(screen.getByTestId("tour-next"));

    expect(screen.getByTestId("tour-end-card")).toHaveTextContent("First pipeline · done");
    expect(screen.getByRole("heading", { name: "First pipeline · done" })).toHaveAttribute(
      "title",
      "You built tutorial-implement-test.",
    );
    expect(loadToursDone()).toEqual({});

    await user().click(screen.getByTestId("tour-finish"));
    expect(Object.keys(loadToursDone())).toEqual(["first-pipeline"]);
    expect(screen.queryByTestId("tour-end-card")).not.toBeInTheDocument();
  });

  it("stops cleanly when a target never appears, and offers the way back", async () => {
    // Step two points at `#gone`, which the harness never renders.
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    tick(6_000);

    const card = screen.getByTestId("tour-failed-card");
    expect(card).toHaveTextContent("This step could not be completed");
    expect(card).toHaveTextContent("the Prompt field of the selected node");
    expect(card).toHaveTextContent("The pane was closed.");
    expect(card).toHaveTextContent("Step 2 of 2");

    await user().click(screen.getByTestId("tour-failed-back"));
    expect(screen.getByTestId("tutorials-open")).toBeInTheDocument();
    expect(loadToursDone()).toEqual({});
  });
});

/**
 * #825 — the FP of the Full tour found the handover frozen: *First run* ends on
 * « open `out` », and the artifact modal that opens was still mounted when
 * *First pipeline* started pointing at the Pipelines tab. Its backdrop ate every
 * click, on the first screen a newcomer sees after their first Run.
 */
describe("a tour starts on a clear stage", () => {
  it("closes a modal left floating over the app", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("open-overlay"));
    expect(screen.getByTestId("fake-overlay")).toBeInTheDocument();

    await user().click(screen.getByTestId("start"));
    tick();

    expect(screen.queryByTestId("fake-overlay")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-popover")).toBeInTheDocument();
  });

  it("clears it on the handover to the next leg of a Full tour", async () => {
    render(<Harness chain={[NEXT_TOUR]} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("tour-next"));

    // The last step of a tour is exactly where a modal gets opened and left.
    await user().click(screen.getByTestId("open-overlay"));
    expect(screen.getByTestId("fake-overlay")).toBeInTheDocument();

    await user().click(screen.getByTestId("tour-finish"));
    tick();

    expect(screen.queryByTestId("fake-overlay")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("First run");
    expect(screen.getByTestId("tour-progress")).toHaveTextContent("1/1");
  });
});

/**
 * A picker the step before opened must not stay over the next step's target —
 * the folder explorer over the Pipeline field, its Cancel under the dim; the
 * skills picker over the Prompt (FP of CORE-227). Entering a step folds the
 * pickers its target is not in; the one it points into stays open.
 */
describe("a step change folds the pickers left open", () => {
  const PICKER_TOUR: TourDef = {
    ...TOUR,
    steps: [
      {
        id: "pick",
        title: "Pick in the picker",
        body: "Inside the picker.",
        target: () => ["#picker"],
        waitingFor: "the picker",
        done: (o) => o.present("#picked"),
      },
      {
        id: "inside",
        title: "Still in the picker",
        body: "Its row.",
        target: () => ["#picker-row"],
        waitingFor: "the picker's row",
        done: (o) => o.present("#elsewhere-done"),
      },
      {
        id: "elsewhere",
        title: "Fill the next field",
        body: "Outside the picker.",
        target: () => ["#target"],
        waitingFor: "the field",
      },
    ],
  };

  function Picker({ onPick, onClose }: { onPick: () => void; onClose: () => void }) {
    const ref = useRef<HTMLDivElement>(null);
    useEffect(() => registerTransientOverlay(onClose, () => ref.current), [onClose]);
    return (
      <div id="picker" ref={ref} data-testid="picker">
        <button id="picker-row" data-testid="picker-row" onClick={onPick}>
          row
        </button>
      </div>
    );
  }

  function PickerHarness() {
    const controller = useTour([]);
    const [open, setOpen] = useState(false);
    const [picked, setPicked] = useState(false);
    const [next, setNext] = useState(false);
    return (
      <>
        <button data-testid="start" onClick={() => controller.start(PICKER_TOUR)}>
          start
        </button>
        <button data-testid="open-picker" onClick={() => setOpen(true)}>
          open picker
        </button>
        {open && <Picker onPick={() => setPicked(true)} onClose={() => setOpen(false)} />}
        {picked && <div id="picked" />}
        {next && <div id="elsewhere-done" />}
        <button data-testid="go-on" onClick={() => setNext(true)}>
          go on
        </button>
        <div id="target" />
        <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
      </>
    );
  }

  it("keeps the picker the next step points into, and folds it once the step points elsewhere", async () => {
    render(<PickerHarness />);
    await user().click(screen.getByTestId("start"));
    // A tour starts on a clear stage: the picker is opened by its first step.
    await user().click(screen.getByTestId("open-picker"));
    tick();
    await user().click(screen.getByTestId("picker-row"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "inside");
    expect(screen.getByTestId("picker")).toBeInTheDocument();

    act(() => screen.getByTestId("go-on").click());
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "elsewhere");
    expect(screen.queryByTestId("picker")).not.toBeInTheDocument();
  });
});

/**
 * #911 — the teardown: what a tour installed only to be shown (the example
 * Trigger of *Overview*) goes away at ANY exit, exactly once, and a failure is
 * said on the card showing at that moment.
 */
describe("tidying up when a tour ends", () => {
  function tidyTour(run: () => Promise<void>): TourDef {
    return {
      ...TOUR,
      teardown: [{ id: "example", failureTitle: "The example could not be removed", run }],
    };
  }

  async function flush() {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
  }

  it("tidies up when the reader quits with Escape — and not before", async () => {
    const run = vi.fn(async () => {});
    render(<Harness tour={tidyTour(run)} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await flush();
    expect(run, "never while the tour is under way").not.toHaveBeenCalled();

    await user().keyboard("{Escape}");
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("tidies up when the reader quits from the popover's ✕", async () => {
    const run = vi.fn(async () => {});
    render(<Harness tour={tidyTour(run)} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("tour-quit"));
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("tidies up once at the end card, and Finish does not play it again", async () => {
    const run = vi.fn(async () => {});
    render(<Harness tour={tidyTour(run)} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    await flush();
    expect(screen.getByTestId("tour-end-card")).toBeInTheDocument();
    expect(run).toHaveBeenCalledTimes(1);

    await user().click(screen.getByTestId("tour-finish"));
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId("tour-tidyup-failure")).not.toBeInTheDocument();
  });

  it("tidies up once when a Full tour chains on to its next leg", async () => {
    const run = vi.fn(async () => {});
    render(<Harness tour={tidyTour(run)} chain={[NEXT_TOUR]} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    await user().click(screen.getByTestId("tour-finish"));
    tick();
    await flush();
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("First run");
    expect(screen.getByTestId("tour-progress")).toHaveTextContent("1/1");
    // Quitting the next leg does not tidy the previous one a second time.
    await user().keyboard("{Escape}");
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("tidies up on a clean stop, and says a failure on the stop card", async () => {
    const run = vi.fn(async () => {
      throw new Error("DELETE /triggers/t1 failed: 500");
    });
    render(<Harness tour={tidyTour(run)} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    tick(6_000);
    await flush();

    expect(screen.getByTestId("tour-failed-card")).toBeInTheDocument();
    expect(run).toHaveBeenCalledTimes(1);
    const failure = screen.getByTestId("tour-tidyup-failure");
    expect(failure).toHaveTextContent("The example could not be removed");
    expect(failure).toHaveTextContent("DELETE /triggers/t1 failed: 500");

    await user().click(screen.getByTestId("tour-failed-close"));
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
  });

  it("says a failure on the end card", async () => {
    const run = vi.fn(async () => {
      throw new Error("daemon unreachable");
    });
    render(<Harness tour={tidyTour(run)} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    await flush();
    expect(screen.getByTestId("tour-end-card")).toHaveTextContent("daemon unreachable");
  });

  it("does nothing for a tour without a teardown", async () => {
    render(<Harness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().keyboard("{Escape}");
    expect(screen.queryByTestId("projecteur")).not.toBeInTheDocument();
  });
});

describe("the welcome modal", () => {
  /** #911 — the tour préface leads, the way the catalog orders it. */
  it("lists Overview first", () => {
    render(<Harness showWelcome />);
    const rows = screen
      .getAllByTestId(/^tour-welcome-(?!full|later|backdrop)/)
      .map((el) => el.getAttribute("data-testid"));
    expect(rows).toEqual(["tour-welcome-overview", "tour-welcome-first-run", "tour-welcome-first-pipeline"]);
  });

  it("offers the full tour, each tour, and Later", () => {
    render(<Harness showWelcome />);
    expect(screen.getByTestId("tour-welcome-full")).toBeInTheDocument();
    expect(screen.getByTestId("tour-welcome-first-pipeline")).toBeEnabled();
    // #824 built *First run*: no greyed placeholder left in the catalog.
    expect(screen.getByTestId("tour-welcome-first-run")).toBeEnabled();
    // The tours live under Settings › General › Tutorials: the way back says so.
    expect(screen.getByTestId("tour-welcome-later")).toHaveAttribute(
      "title",
      "Tours stay in Settings › General › Tutorials",
    );
  });

  it("« Later » sets the key and never asks again", async () => {
    render(<Harness showWelcome />);
    await user().click(screen.getByTestId("tour-welcome-later"));
    expect(loadTourOffered()).toBe(true);
    expect(screen.queryByTestId("tour-welcome")).not.toBeInTheDocument();
    expect(screen.queryByTestId("projecteur")).not.toBeInTheDocument();
  });

  it("starting a tour from it also sets the key", async () => {
    render(<Harness showWelcome />);
    await user().click(screen.getByTestId("tour-welcome-first-pipeline"));
    expect(loadTourOffered()).toBe(true);
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute(
      "data-step",
      FIRST_PIPELINE_TOUR.steps[0].id,
    );
  });

  /**
   * The full tour now leads with *Overview* (#911), and that tour opens on its
   * intro card rather than on a step — its first target, the Run, does not exist
   * until the card's preparations have answered.
   */
  it("the full tour sets the key too, and opens on Overview", async () => {
    render(<Harness showWelcome />);
    await user().click(screen.getByTestId("tour-welcome-full"));
    expect(loadTourOffered()).toBe(true);
    tick();
    expect(screen.getByTestId("tour-intro-card")).toHaveTextContent(OVERVIEW_TOUR.title);
  });
});

// ---- #911 — the panel a gesture opens: lit, explorable, read-only -----------

const PANEL_TOUR: TourDef = {
  id: "panel",
  title: "Panel",
  blurb: "",
  minutes: 1,
  recapIntro: "",
  recap: [],
  steps: [
    {
      id: "open-panel",
      title: "Open the panel",
      body: "Click Open.",
      target: () => ["#open"],
      waitingFor: "the Open button",
      confirm: (o) => o.present("#panel"),
      done: (o) => o.present("#panel"),
      readOnly: (o) => (o.present("#panel") ? ["#panel"] : []),
      asides: () => [
        { target: "#prompt", text: "The input this Run was started with." },
        // Not on screen: skipped, never waited for.
        { target: "#nowhere", text: "Never shown." },
      ],
    },
    { id: "after", title: "Read on", body: "Next.", target: () => ["#open"], waitingFor: "the Open button" },
  ],
};

function PanelHarness() {
  const controller = useTour([]);
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState("run");
  const [saved, setSaved] = useState(false);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(PANEL_TOUR)}>
        start
      </button>
      <button id="open" data-testid="open" onClick={() => setOpen(true)}>
        open
      </button>
      {open && (
        <aside id="panel" data-testid="panel">
          <button role="tab" data-testid="tab-edit" onClick={() => setTab("edit")}>
            Edit
          </button>
          <span data-testid="tab-shown">{tab}</span>
          <textarea id="prompt" data-testid="prompt" defaultValue="original" />
          <button data-testid="save" onClick={() => setSaved(true)}>
            Save
          </button>
          {saved && <span data-testid="saved" />}
        </aside>
      )}
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
    </>
  );
}

describe("a panel the gesture opened", () => {
  it("is lit, explorable and read-only while the step is current", async () => {
    render(<PanelHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(screen.queryByTestId("projecteur-lit"), "nothing lit before the gesture").not.toBeInTheDocument();

    await user().click(screen.getByTestId("open"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "open-panel");
    expect(screen.getByTestId("projecteur-lit")).toBeInTheDocument();

    // Typing changes nothing…
    const prompt = screen.getByTestId<HTMLTextAreaElement>("prompt");
    await user().type(prompt, "edited");
    expect(prompt.value).toBe("original");
    // …a tab still switches…
    await user().click(screen.getByTestId("tab-edit"));
    expect(screen.getByTestId("tab-shown")).toHaveTextContent("edit");
    // …and a button that could save does nothing.
    await user().click(screen.getByTestId("save"));
    expect(screen.queryByTestId("saved")).not.toBeInTheDocument();
  });

  it("gives the panel back once the tour has moved on", async () => {
    render(<PanelHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("open"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "after");
    expect(screen.queryByTestId("projecteur-lit")).not.toBeInTheDocument();
    const prompt = screen.getByTestId<HTMLTextAreaElement>("prompt");
    await user().type(prompt, "!");
    expect(prompt.value).toBe("original!");
  });

  it("shows side bubbles only once the step holds, skipping a target not on screen", async () => {
    render(<PanelHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(screen.queryByTestId("tour-aside"), "not before the gesture").not.toBeInTheDocument();

    await user().click(screen.getByTestId("open"));
    tick();
    const asides = screen.getAllByTestId("tour-aside");
    expect(asides).toHaveLength(1);
    expect(asides[0]).toHaveTextContent("The input this Run was started with.");
    expect(screen.queryByText("Never shown.")).not.toBeInTheDocument();
  });
});

// ---- a shared instance: the Identité de tour ------------------------------

/**
 * Two steps of *First run*'s shape: paste a name that carries this browser's
 * Identité de tour, then Launch. The Launch step reads the id THIS browser's
 * New Run form received, the way the real one does.
 */
const SHARED_TOUR: TourDef = {
  id: "first-run",
  title: "First run",
  blurb: "",
  minutes: 1,
  recapIntro: (app) => `You ran ${app.myRun?.name ?? "a Run"}.`,
  recap: (app) => [{ label: app.myRun?.name ?? "your Run", text: "yours" }],
  steps: [
    {
      id: "name",
      title: "Name the Run",
      body: "Paste the name.",
      target: () => ["#target"],
      waitingFor: "the thing",
      copyBlock: firstRunName,
    },
    {
      id: "launch",
      title: "Launch the Run",
      body: "Click Run.",
      target: () => ["#target"],
      waitingFor: "the thing",
      done: (o) => o.app.launchedRunId != null && o.app.launchedRunId !== o.baseline.launchedRunId,
    },
  ],
};

/** The app on a shared instance: the Run list everybody fills, and the id this
 *  browser's own Launch received. */
function SharedHarness() {
  const [runs, setRuns] = useState<TourRunEntry[]>([{ run_id: "r-old", name: "older" }]);
  const [launched, setLaunched] = useState<string | null>(null);
  const controller = useTour(runs, null, launched);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(SHARED_TOUR)}>
        start
      </button>
      <div id="target" />
      <button
        data-testid="neighbour-launches"
        onClick={() => setRuns((r) => [{ run_id: "r-theirs", name: "my-first-run-zzzz" }, ...r])}
      >
        neighbour
      </button>
      <button
        data-testid="i-launch"
        onClick={() => {
          setRuns((r) => [{ run_id: "r-mine", name: firstRunName() }, ...r]);
          setLaunched("r-mine");
        }}
      >
        me
      </button>
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
    </>
  );
}

describe("a tour on a shared instance", () => {
  it("hands over the name suffixed with this browser's Identité de tour", async () => {
    localStorage.setItem("pdo.tour.identity", "k3x9");
    render(<SharedHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(screen.getByTestId("tour-copy-block")).toHaveTextContent("my-first-run-k3x9");
  });

  it("does not advance on a neighbour's Launch, only on this browser's", async () => {
    localStorage.setItem("pdo.tour.identity", "k3x9");
    render(<SharedHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "launch");

    await user().click(screen.getByTestId("neighbour-launches"));
    tick();
    expect(screen.getByTestId("tour-popover"), "a foreign Run on top is not yours").toHaveAttribute(
      "data-step",
      "launch",
    );

    await user().click(screen.getByTestId("i-launch"));
    tick();
    expect(screen.queryByTestId("tour-popover")).not.toBeInTheDocument();
    // The end card names this browser's Run, not the newest one of the list.
    expect(screen.getByTestId("tour-end-card")).toHaveTextContent("my-first-run-k3x9");
    expect(screen.getByTestId("tour-end-card")).not.toHaveTextContent("zzzz");
  });
});

describe("the step body", () => {
  it("sets a name between backticks in code, the way the card names it, without the backticks", async () => {
    const tour: TourDef = {
      ...TOUR,
      steps: [{ ...TOUR.steps[0], body: "Your Run, `my-first-run-k3x9`, is lit in the list." }],
    };
    render(<Harness tour={tour} />);
    await user().click(screen.getByTestId("start"));
    tick();
    const body = screen.getByTestId("tour-body");
    expect(body).toHaveTextContent("Your Run, my-first-run-k3x9, is lit in the list.");
    expect(body.querySelector("code")).toHaveTextContent(/^my-first-run-k3x9$/);
  });
});

// ---- Rejeu d'étape: Previous replays the step before -----------------------

/** Step one points into a pane the test can take away, as a dialog that closes. */
const PREV_TOUR: TourDef = {
  id: "prev",
  title: "Prev",
  blurb: "",
  minutes: 1,
  recapIntro: "",
  recap: [],
  steps: [
    {
      id: "one",
      title: "Click the thing",
      body: "The first step.",
      target: () => ["#pane"],
      waitingFor: "the pane",
      done: (o) => o.present("#opened"),
    },
    { id: "two", title: "Read this", body: "The second step.", target: () => ["#always"], waitingFor: "always" },
    { id: "three", title: "And this", body: "The third step.", target: () => ["#always"], waitingFor: "always" },
  ],
};

function PrevHarness() {
  const controller = useTour([]);
  const [pane, setPane] = useState(true);
  const [opened, setOpened] = useState(false);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(PREV_TOUR)}>
        start
      </button>
      <div id="always">
        <button data-testid="undo-it" onClick={() => setOpened(false)}>
          undo it
        </button>
        <button data-testid="close-pane" onClick={() => setPane(false)}>
          close pane
        </button>
      </div>
      {pane && (
        <div id="pane">
          <button data-testid="do-it" onClick={() => setOpened(true)}>
            do it
          </button>
        </div>
      )}
      {opened && <div id="opened" />}
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
    </>
  );
}

const progress = () => screen.getByTestId("tour-progress");

/** Walk PREV_TOUR to step 2, then take step 1's screen away and undo its gesture. */
async function withStepOneGone() {
  render(<PrevHarness />);
  await user().click(screen.getByTestId("start"));
  tick();
  await user().click(screen.getByTestId("do-it"));
  tick();
  await user().click(screen.getByTestId("undo-it"));
  await user().click(screen.getByTestId("close-pane"));
  tick();
}

describe("Previous replays the step before", () => {
  it("is absent on step 1, and replays a satisfied step that waits for Next", async () => {
    render(<PrevHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(progress()).toHaveTextContent("1/3");
    expect(screen.queryByTestId("tour-back")).not.toBeInTheDocument();

    await user().click(screen.getByTestId("do-it"));
    tick();
    expect(progress()).toHaveTextContent("2/3");
    const back = screen.getByTestId("tour-back");
    expect(back).toHaveTextContent("Previous");
    expect(back).not.toHaveAttribute("aria-disabled");
    // On the left of the footer, before Skip or nothing: the first control of the row.
    expect(screen.getByTestId("tour-popover").querySelector(".tr-cfoot button")).toBe(back);
    await user().hover(back);
    tick(400);
    expect(await screen.findByTestId("tooltip-content")).toHaveTextContent("Previous step (←)");

    await user().click(back);
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "one");
    expect(progress()).toHaveTextContent("1/3");
    expect(screen.getByTestId("tour-body")).toHaveTextContent("The first step.");
    // It holds: shown again, waiting for Next, not sliding past on its own.
    tick(6_000);
    expect(progress()).toHaveTextContent("1/3");
    expect(screen.queryByTestId("tour-failed-card")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-next")).toBeEnabled();
    expect(screen.getByTestId("tour-next")).toHaveAttribute("title", "Next (→)");

    await user().click(screen.getByTestId("tour-next"));
    tick();
    expect(progress()).toHaveTextContent("2/3");
  });

  it("replays an unsatisfied step whose screen is there: the reader makes the gesture again", async () => {
    render(<PrevHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("undo-it"));
    tick();

    await user().click(screen.getByTestId("tour-back"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "one");
    expect(screen.queryByTestId("tour-next")).not.toBeInTheDocument();
    await user().click(screen.getByTestId("do-it"));
    tick();
    expect(progress()).toHaveTextContent("2/3");
  });

  it("is greyed out with a reason when the step before can't be replayed, and does nothing", async () => {
    await withStepOneGone();

    const back = screen.getByTestId("tour-back");
    expect(back).toHaveAttribute("aria-disabled", "true");
    // aria-disabled, not disabled: the tooltip saying why must still open.
    expect(back).not.toBeDisabled();
    await user().hover(back);
    tick(400);
    expect(await screen.findByTestId("tooltip-content")).toHaveTextContent(
      "This step's screen is gone: it can't be replayed",
    );

    await user().click(back);
    tick();
    expect(progress()).toHaveTextContent("2/3");
    expect(screen.queryByTestId("tour-failed-card")).not.toBeInTheDocument();
  });

  it("keeps the keyboard focus when it turns greyed", async () => {
    render(<PrevHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    const back = screen.getByTestId("tour-back");
    act(() => back.focus());

    // Step 1's screen goes away: the same button greys, focus still on it.
    await user().click(screen.getByTestId("undo-it"));
    await user().click(screen.getByTestId("close-pane"));
    act(() => back.focus());
    tick();
    expect(screen.getByTestId("tour-back")).toBe(back);
    expect(back).toHaveAttribute("aria-disabled", "true");
    expect(document.activeElement).toBe(back);
  });

  it("is absent on the end card", async () => {
    render(<PrevHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    tick();
    await user().click(screen.getByTestId("tour-next"));
    tick();
    expect(screen.getByTestId("tour-end-card")).toBeInTheDocument();
    expect(screen.queryByTestId("tour-back")).not.toBeInTheDocument();
  });

  it("is absent on step 1 of the next leg of a Full tour: no going back into the previous tour", async () => {
    render(<Harness chain={[NEXT_TOUR]} />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().click(screen.getByTestId("do-it"));
    tick();
    expect(screen.getByTestId("tour-back")).toBeInTheDocument();
    await user().click(screen.getByTestId("tour-next"));
    await user().click(screen.getByTestId("tour-finish"));
    tick();
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("First run");
    expect(progress()).toHaveTextContent("1/1");
    expect(screen.queryByTestId("tour-back")).not.toBeInTheDocument();
  });
});

// ---- ← / → drive the tour --------------------------------------------------

/**
 * Four steps, one per shape of footer: an acknowledge step (`Next` live), a free
 * input (`Next` shown, disabled until its condition holds), a live gesture (no
 * `Next` at all), and a last acknowledge step.
 */
const KEY_TOUR: TourDef = {
  id: "keys",
  title: "Keys",
  blurb: "",
  minutes: 1,
  recapIntro: "",
  recap: [],
  steps: [
    { id: "read", title: "Read this", body: "Acknowledge.", target: () => ["#stage"], waitingFor: "the stage" },
    {
      id: "type",
      title: "Type something",
      body: "Free input.",
      target: () => ["#stage"],
      waitingFor: "the stage",
      confirm: true,
      done: (o) => o.present("#typed"),
    },
    {
      id: "click",
      title: "Click the thing",
      body: "A gesture.",
      target: () => ["#stage"],
      waitingFor: "the stage",
      done: (o) => o.present("#clicked"),
    },
    { id: "last", title: "And this", body: "The end.", target: () => ["#stage"], waitingFor: "the stage" },
  ],
};

function KeyHarness() {
  const controller = useTour([]);
  const [typed, setTyped] = useState(false);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(KEY_TOUR)}>
        start
      </button>
      <div id="stage">
        <button data-testid="type-it" onClick={() => setTyped(true)}>
          type it
        </button>
        <input data-testid="field" defaultValue="some text" />
        <div data-testid="tmux-terminal">
          <textarea data-testid="xterm" />
        </div>
        <div className="react-flow">
          <div className="react-flow__node" data-id="n1" tabIndex={0} data-testid="canvas-node">
            node
          </div>
          <button data-testid="canvas-zoom">zoom</button>
        </div>
        <button data-run-row="r1" data-testid="run-row">
          a Run
        </button>
        <div role="listbox" aria-label="list">
          <div role="option" aria-selected="false" tabIndex={0} data-testid="list-option">
            an option
          </div>
        </div>
      </div>
      {typed && <div id="typed" />}
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
    </>
  );
}

/** Start the key tour and move it to step 2 (`type`), whose Next is disabled. */
async function onStepTwo() {
  render(<KeyHarness />);
  await user().click(screen.getByTestId("start"));
  tick();
  await user().keyboard("{ArrowRight}");
  tick();
  expect(progress()).toHaveTextContent("2/4");
}

describe("← and → drive the tour", () => {
  it("→ presses Next and ← replays the step before, with the focus outside any field", async () => {
    render(<KeyHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    expect(progress()).toHaveTextContent("1/4");

    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("2/4");

    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("1/4");
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "read");
  });

  it("→ does nothing while Next is disabled, and presses it once it is live", async () => {
    await onStepTwo();
    expect(screen.getByTestId("tour-next")).toBeDisabled();
    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("2/4");

    await user().click(screen.getByTestId("type-it"));
    tick();
    expect(screen.getByTestId("tour-next")).toBeEnabled();
    (document.activeElement as HTMLElement | null)?.blur();
    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("3/4");
  });

  it("→ does nothing on a step that shows no Next: it advances on its gesture", async () => {
    await onStepTwo();
    await user().click(screen.getByTestId("type-it"));
    tick();
    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("3/4");
    expect(screen.queryByTestId("tour-next")).not.toBeInTheDocument();

    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("3/4");
  });

  it("← does nothing on step 1", async () => {
    render(<KeyHarness />);
    await user().click(screen.getByTestId("start"));
    tick();
    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("1/4");
  });

  it("← does nothing when Previous is greyed out", async () => {
    await withStepOneGone();
    expect(screen.getByTestId("tour-back")).toHaveAttribute("aria-disabled", "true");
    (document.activeElement as HTMLElement | null)?.blur();

    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("2/3");
    expect(screen.queryByTestId("tour-failed-card")).not.toBeInTheDocument();
  });

  it.each([
    ["a field", "field"],
    ["the terminal", "xterm"],
    ["a node of the canvas", "canvas-node"],
    ["a control of the canvas", "canvas-zoom"],
    ["a Run row of the left panel", "run-row"],
    ["an option of a list", "list-option"],
  ])("leaves both keys to %s that has the focus", async (_where, testId) => {
    await onStepTwo();
    await user().click(screen.getByTestId("type-it"));
    tick();
    // Step 2 now offers both Previous and a live Next.
    expect(screen.getByTestId("tour-back")).not.toHaveAttribute("aria-disabled");
    expect(screen.getByTestId("tour-next")).toBeEnabled();

    act(() => screen.getByTestId(testId).focus());
    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("2/4");
    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("2/4");

    // …and the same keys, with the focus back outside, drive the tour again.
    act(() => (document.activeElement as HTMLElement).blur());
    await user().keyboard("{ArrowRight}");
    tick();
    expect(progress()).toHaveTextContent("3/4");
  });

  it("ignores a keystroke a surface already handled", async () => {
    await onStepTwo();
    const claim = (event: KeyboardEvent) => event.preventDefault();
    // Capture phase: it runs before the tour's bubble-phase listener.
    window.addEventListener("keydown", claim, true);
    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("2/4");
    window.removeEventListener("keydown", claim, true);
  });

  it.each([
    ["an open menu", (el: HTMLElement) => el.setAttribute("role", "menu")],
    ["an open dropdown", (el: HTMLElement) => el.classList.add("d-pop")],
    ["the artifact viewer", (el: HTMLElement) => el.classList.add("art-scrim")],
    ["the Visionneuse", (el: HTMLElement) => el.setAttribute("data-testid", "viewer")],
  ])("leaves the arrows to %s", async (_what, mark) => {
    await onStepTwo();
    const surface = document.createElement("div");
    mark(surface);
    document.body.appendChild(surface);
    await user().keyboard("{ArrowLeft}");
    tick();
    expect(progress()).toHaveTextContent("2/4");
    surface.remove();
  });

  it("ignores a held key and a modified one", async () => {
    await onStepTwo();
    await user().keyboard("{Alt>}{ArrowLeft}{/Alt}");
    tick();
    expect(progress()).toHaveTextContent("2/4");
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", repeat: true, bubbles: true }));
    });
    tick();
    expect(progress()).toHaveTextContent("2/4");
  });
});

// ---- A double-click moves one step (the card stays put for a beat) ----------

/** PREV_TOUR with skippable steps: four steps that each wait for Next or Skip. */
const BURST_TOUR: TourDef = {
  ...PREV_TOUR,
  id: "burst",
  steps: [
    ...PREV_TOUR.steps,
    { id: "four", title: "Last", body: "The fourth step.", target: () => ["#always"], waitingFor: "always" },
  ].map((step) => (step.id === "one" ? step : { ...step, skippable: true })),
};

function BurstHarness() {
  const controller = useTour([]);
  const [opened, setOpened] = useState(false);
  return (
    <>
      <button data-testid="start" onClick={() => controller.start(BURST_TOUR)}>
        start
      </button>
      <div id="always" />
      <div id="pane">
        <button data-testid="do-it" onClick={() => setOpened(true)}>
          do it
        </button>
      </div>
      {opened && <div id="opened" />}
      <TourHost controller={controller} showWelcome={false} onWelcomeAnswered={() => {}} onOpenTutorials={() => {}} />
    </>
  );
}

async function burstAtStepTwo() {
  render(<BurstHarness />);
  await user().click(screen.getByTestId("start"));
  tick();
  await user().click(screen.getByTestId("do-it"));
  tick();
  expect(progress()).toHaveTextContent("2/4");
}

describe("a double-click on a footer button moves one step only", () => {
  it("Next", async () => {
    await burstAtStepTwo();
    await user().dblClick(screen.getByTestId("tour-next"));
    tick();
    expect(progress()).toHaveTextContent("3/4");
    expect(screen.getByTestId("tour-popover")).toHaveAttribute("data-step", "three");
  });

  it("Previous", async () => {
    await burstAtStepTwo();
    await user().click(screen.getByTestId("tour-next"));
    tick();
    expect(progress()).toHaveTextContent("3/4");
    await user().dblClick(screen.getByTestId("tour-back"));
    tick();
    expect(progress()).toHaveTextContent("2/4");
  });

  it("Skip", async () => {
    await burstAtStepTwo();
    await user().dblClick(screen.getByTestId("tour-skip"));
    tick();
    expect(progress()).toHaveTextContent("3/4");
  });

  it("still lets the keyboard press Next (a click with no count)", async () => {
    await burstAtStepTwo();
    const next = screen.getByTestId("tour-next");
    act(() => next.focus());
    await user().keyboard("{Enter}");
    tick();
    expect(progress()).toHaveTextContent("3/4");
    fireEvent.click(screen.getByTestId("tour-next"), { detail: 0 });
    tick();
    expect(progress()).toHaveTextContent("4/4");
  });
});
