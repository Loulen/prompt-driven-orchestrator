/**
 * The Projecteur and its popover in jsdom (#823 acceptance criterion:
 * « grise, absorbe hors trou, Quit cliquable »).
 *
 * jsdom has no layout, so the geometry is asserted from the inline styles the
 * component computes — which is exactly what the browser would lay out.
 */
import { describe, it, expect, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import Projecteur from "./Projecteur";
import TourPopover, { TourAside } from "./TourPopover";
import InspectorPortRow from "../../pipeline/components/InspectorPortRow";
import type { TourDef, TourStep } from "../../lib/tourDef";

const HOLE = { top: 100, left: 200, width: 80, height: 40 };

const TOUR: TourDef = {
  id: "t",
  title: "First pipeline",
  blurb: "",
  minutes: 1,
  steps: [],
  recapIntro: "",
  recap: [],
};

function step(extra: Partial<TourStep> = {}): TourStep {
  return {
    id: "s1",
    title: "Create a new pipeline",
    body: "Click the + at the top of the Pipelines list.",
    target: () => ["#x"],
    waitingFor: "the + button",
    ...extra,
  };
}

function px(el: HTMLElement, prop: "top" | "left" | "width" | "height" | "right" | "bottom") {
  const raw = el.style[prop];
  return raw === "" ? null : Number.parseFloat(raw);
}

describe("the Projecteur dims and absorbs", () => {
  it("greys the window with four blockers and leaves the target uncovered", () => {
    render(<Projecteur hole={HOLE} />);
    const top = screen.getByTestId("projecteur-blocker-top");
    const bottom = screen.getByTestId("projecteur-blocker-bottom");
    const left = screen.getByTestId("projecteur-blocker-left");
    const right = screen.getByTestId("projecteur-blocker-right");

    for (const el of [top, bottom, left, right]) {
      expect(el).toHaveClass("bg-dim");
      // Outside the hole, the layer takes the click instead of the app.
      expect(el).toHaveClass("pointer-events-auto");
    }

    // The four of them meet exactly on the hole's edges: nothing covers it, so
    // the click the instruction asks for reaches the real button underneath.
    expect(px(top, "height")).toBe(HOLE.top);
    expect(px(bottom, "top")).toBe(HOLE.top + HOLE.height);
    expect(px(left, "width")).toBe(HOLE.left);
    expect(px(right, "left")).toBe(HOLE.left + HOLE.width);
    expect(px(left, "top")).toBe(HOLE.top);
    expect(px(left, "height")).toBe(HOLE.height);
  });

  it("dims everything when there is no target left to light", () => {
    render(<Projecteur hole={null} />);
    expect(screen.getByTestId("projecteur-blocker-all")).toHaveClass("bg-dim");
    expect(screen.queryByTestId("projecteur-blocker-top")).not.toBeInTheDocument();
    expect(screen.queryByTestId("projecteur-hole")).not.toBeInTheDocument();
  });

  it("never puts the ring between the pointer and the target", () => {
    render(<Projecteur hole={HOLE} />);
    expect(screen.getByTestId("projecteur-hole")).toHaveClass("pointer-events-none");
  });

  it("opens the whole menu on a portal step, and only rings the expected option", () => {
    const zone = { top: 80, left: 180, width: 200, height: 120 };
    render(<Projecteur hole={HOLE} zone={zone} />);
    // The blockers are cut around the MENU, so its other options stay clickable.
    expect(px(screen.getByTestId("projecteur-blocker-top"), "height")).toBe(zone.top);
    expect(px(screen.getByTestId("projecteur-blocker-left"), "width")).toBe(zone.left);
    expect(screen.getByTestId("projecteur-zone")).toHaveClass("border-dashed");
    // …and the ring still points at the one the tour means.
    expect(px(screen.getByTestId("projecteur-hole"), "left")).toBe(HOLE.left);
  });

  // #825 — the wait step lights a whole panel to roam in, not a control to hit.
  it("lightens the dim and drops the ring when the zone IS the target", () => {
    render(<Projecteur hole={HOLE} zone={HOLE} wide />);
    expect(screen.getByTestId("projecteur-blocker-top")).toHaveClass("bg-dim-soft");
    expect(screen.getByTestId("projecteur-zone")).toHaveClass("border-dashed");
    // A ring around six hundred pixels would read as « click this », and this is
    // the one step with nothing to click.
    expect(screen.queryByTestId("projecteur-hole")).not.toBeInTheDocument();
    // The panel itself stays uncovered, so the terminal in it is still usable.
    expect(px(screen.getByTestId("projecteur-blocker-left"), "width")).toBe(HOLE.left);
  });
  // #911 — the panel a gesture opened stays bright beside the target.
  it("leaves a read-only panel lit beside the hole, without lighting what lies between", () => {
    vi.spyOn(window, "innerWidth", "get").mockReturnValue(1000);
    vi.spyOn(window, "innerHeight", "get").mockReturnValue(600);
    const panel = { top: 0, left: 700, width: 300, height: 600 };
    render(<Projecteur hole={HOLE} lit={[panel]} />);
    const blockers = screen.getAllByTestId("projecteur-blocker").map((el) => ({
      top: px(el, "top")!,
      left: px(el, "left")!,
      width: px(el, "width")!,
      height: px(el, "height")!,
    }));
    const dimmed = (x: number, y: number) =>
      blockers.some((r) => x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height);
    expect(dimmed(HOLE.left + 5, HOLE.top + 5), "the target").toBe(false);
    expect(dimmed(800, 300), "the panel").toBe(false);
    expect(dimmed(500, 120), "between them").toBe(true);
    expect(dimmed(5, 5), "a corner").toBe(true);
    for (const el of screen.getAllByTestId("projecteur-blocker")) expect(el).toHaveClass("pointer-events-auto");
    // Outlined, never a wall: the outline takes no click.
    expect(screen.getByTestId("projecteur-lit")).toHaveClass("pointer-events-none");
    // The ring still marks the one thing to click.
    expect(px(screen.getByTestId("projecteur-hole"), "left")).toBe(HOLE.left);
    vi.restoreAllMocks();
  });
});

// A click on the dim is absorbed, but it releases the focus like a click
// anywhere else in the app: a name typed in a draft field applies on that blur.
describe("the Projecteur releases the focus on a press of the dim", () => {
  function focusedField(onBlur = vi.fn()) {
    render(<input data-testid="field" onBlur={onBlur} />);
    const field = screen.getByTestId("field");
    field.focus();
    expect(field).toHaveFocus();
    return field;
  }

  it("blurs the focused field and still cancels the press", () => {
    render(<Projecteur hole={HOLE} />);
    const field = focusedField();
    expect(fireEvent.mouseDown(screen.getByTestId("projecteur-blocker-top"))).toBe(false);
    expect(field).not.toHaveFocus();
  });

  it("does so on every blocker, in every layout of the dim", () => {
    vi.spyOn(window, "innerWidth", "get").mockReturnValue(1000);
    vi.spyOn(window, "innerHeight", "get").mockReturnValue(600);
    const layouts = [
      { props: { hole: HOLE }, ids: ["top", "bottom", "left", "right"].map((s) => `projecteur-blocker-${s}`) },
      { props: { hole: HOLE, lit: [{ top: 0, left: 700, width: 300, height: 600 }] }, ids: ["projecteur-blocker"] },
      { props: { hole: null }, ids: ["projecteur-blocker-all"] },
    ];
    for (const { props, ids } of layouts) {
      render(<Projecteur {...props} />);
      const field = focusedField();
      const blockers = ids.flatMap((id) => screen.getAllByTestId(id));
      expect(blockers.length).toBeGreaterThan(0);
      for (const blocker of blockers) {
        field.focus();
        expect(fireEvent.mouseDown(blocker)).toBe(false);
        expect(field, blocker.dataset.testid).not.toHaveFocus();
      }
      cleanup();
    }
    vi.restoreAllMocks();
  });

  it("fires the field's blur once and cancels the click's default", async () => {
    const onBlur = vi.fn();
    const onAppClick = vi.fn();
    render(
      <div onClick={onAppClick}>
        <Projecteur hole={HOLE} />
      </div>,
    );
    focusedField(onBlur);
    await userEvent.click(screen.getByTestId("projecteur-blocker-left"));
    expect(onBlur).toHaveBeenCalledTimes(1);
    expect(onAppClick).toHaveBeenCalledTimes(1);
    expect(onAppClick.mock.calls[0][0].defaultPrevented).toBe(true);
  });

  it("leaves the body alone when nothing has the focus", () => {
    render(<Projecteur hole={HOLE} />);
    expect(document.activeElement).toBe(document.body);
    expect(() => fireEvent.mouseDown(screen.getByTestId("projecteur-blocker-top"))).not.toThrow();
    expect(document.activeElement).toBe(document.body);
  });

  it("applies a port name typed without Enter, and refuses a taken one", () => {
    const onUpdate = vi.fn();
    render(<InspectorPortRow port={{ name: "out-2" }} onUpdate={onUpdate} onRemove={vi.fn()} takenNames={["verdict"]} />);
    render(<Projecteur hole={HOLE} />);
    const input = screen.getByDisplayValue("out-2");
    input.focus();
    fireEvent.change(input, { target: { value: " image_list " } });
    fireEvent.mouseDown(screen.getByTestId("projecteur-blocker-top"));
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith({ name: "image_list" });

    onUpdate.mockClear();
    input.focus();
    fireEvent.change(input, { target: { value: "verdict" } });
    fireEvent.mouseDown(screen.getByTestId("projecteur-blocker-bottom"));
    expect(onUpdate).not.toHaveBeenCalled();
    expect(screen.getByTestId("port-rename-refusal").textContent).toContain('"verdict" is taken on this node');
    expect(screen.getByDisplayValue("out-2")).toBeTruthy();
  });
});

// #837 — the blockers swallow the click and only the click. A wheel over the dim
// scrolls the modal beneath, wherever the cursor is; the blockers have no
// scrollable ancestor, so without the relay Firefox left the modal frozen
// outside the lit rectangle.
describe("the Projecteur lets the wheel through", () => {
  function scrollableModal() {
    const modal = document.createElement("div");
    modal.setAttribute("data-testid", "modal");
    modal.style.overflowY = "auto";
    Object.defineProperty(modal, "clientHeight", { value: 100 });
    Object.defineProperty(modal, "scrollHeight", { value: 400 });
    Object.defineProperty(modal, "clientWidth", { value: 300 });
    Object.defineProperty(modal, "scrollWidth", { value: 300 });
    document.body.appendChild(modal);
    return modal;
  }

  it("scrolls the element under a blocker and cancels the browser's own scroll", () => {
    const modal = scrollableModal();
    render(<Projecteur hole={HOLE} />);
    const blocker = screen.getByTestId("projecteur-blocker-bottom");
    document.elementsFromPoint = vi.fn(() => [blocker, screen.getByTestId("projecteur"), modal, document.body]);

    const wheel = new WheelEvent("wheel", { deltaY: 300, clientX: 50, clientY: 500, bubbles: true, cancelable: true });
    blocker.dispatchEvent(wheel);

    expect(modal.scrollTop).toBe(300);
    // Chromium already scrolls the modal on its own; relaying without cancelling
    // would move it twice.
    expect(wheel.defaultPrevented).toBe(true);
    modal.remove();
  });

  it("also relays when the whole window is dimmed", () => {
    const modal = scrollableModal();
    render(<Projecteur hole={null} />);
    const blocker = screen.getByTestId("projecteur-blocker-all");
    document.elementsFromPoint = vi.fn(() => [blocker, modal]);
    blocker.dispatchEvent(new WheelEvent("wheel", { deltaY: 40, bubbles: true, cancelable: true }));
    expect(modal.scrollTop).toBe(40);
    modal.remove();
  });

  it("leaves a wheel over the popover alone", () => {
    const modal = scrollableModal();
    render(
      <Projecteur hole={HOLE}>
        <div data-testid="card" className="pointer-events-auto" />
      </Projecteur>,
    );
    document.elementsFromPoint = vi.fn(() => [screen.getByTestId("card"), modal]);
    const wheel = new WheelEvent("wheel", { deltaY: 300, bubbles: true, cancelable: true });
    screen.getByTestId("card").dispatchEvent(wheel);
    expect(modal.scrollTop).toBe(0);
    expect(wheel.defaultPrevented).toBe(false);
    modal.remove();
  });
});

describe("the popover", () => {
  function renderPopover(s: TourStep, overrides: Partial<Parameters<typeof TourPopover>[0]> = {}) {
    const onQuit = vi.fn();
    const onNext = vi.fn();
    const onSkip = vi.fn();
    render(
      <Projecteur hole={HOLE}>
        <TourPopover
          tour={TOUR}
          step={s}
          stepNumber={3}
          total={12}
          hole={HOLE}
          // The hook resolves these against the observation before handing them
          // over (#825); every step in this file declares a plain string.
          body={typeof s.body === "string" ? s.body : ""}
          note={null}
          ready
          awaitingConfirm={false}
          checklist={[]}
          onNext={onNext}
          onSkip={onSkip}
          onQuit={onQuit}
          {...overrides}
        />
      </Projecteur>,
    );
    return { onQuit, onNext, onSkip };
  }

  it("shows the instruction and the progress", () => {
    renderPopover(step());
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("Create a new pipeline");
    expect(screen.getByTestId("tour-popover")).toHaveTextContent("First pipeline");
    expect(screen.getByTestId("tour-progress")).toHaveTextContent("3/12");
  });

  it("keeps Quit clickable over the dim", async () => {
    const { onQuit } = renderPopover(step());
    expect(screen.getByTestId("tour-popover")).toHaveClass("pointer-events-auto");
    await userEvent.click(screen.getByTestId("tour-quit"));
    expect(onQuit).toHaveBeenCalledTimes(1);
  });

  it("offers Next only on a step that waits for it, and only once it can", async () => {
    const { onNext } = renderPopover(step({ confirm: true }), {
      awaitingConfirm: true,
      ready: false,
    });
    expect(screen.getByTestId("tour-next")).toBeDisabled();
    await userEvent.click(screen.getByTestId("tour-next"));
    expect(onNext).not.toHaveBeenCalled();
  });

  it("offers Skip only on an optional step", async () => {
    const { onSkip } = renderPopover(step({ skippable: true }));
    await userEvent.click(screen.getByTestId("tour-skip"));
    expect(onSkip).toHaveBeenCalledTimes(1);
  });

  it("drops Skip once the step's action is done, keeping it on a reading step", () => {
    const done = () => true;
    renderPopover(step({ skippable: true, confirm: true, done }), { awaitingConfirm: true, ready: true });
    expect(screen.getByTestId("tour-next")).toBeEnabled();
    expect(screen.queryByTestId("tour-skip")).not.toBeInTheDocument();
    cleanup();
    renderPopover(step({ skippable: true, confirm: true, done }), { awaitingConfirm: true, ready: false });
    expect(screen.getByTestId("tour-skip")).toBeInTheDocument();
    cleanup();
    // A reading step has nothing to do: Skip stays beside Next.
    renderPopover(step({ skippable: true, confirm: true }), { awaitingConfirm: true, ready: true });
    expect(screen.getByTestId("tour-skip")).toBeInTheDocument();
  });

  it("hides Skip on a step the rest of the tour depends on", () => {
    renderPopover(step());
    expect(screen.queryByTestId("tour-skip")).not.toBeInTheDocument();
    expect(screen.queryByTestId("tour-next")).not.toBeInTheDocument();
  });

  it("resolves a block that carries the Identité de tour when the card shows it", () => {
    let identity = "k3x9";
    renderPopover(step({ confirm: true, copyBlock: () => `my-first-run-${identity}` }), {
      awaitingConfirm: true,
    });
    expect(screen.getByTestId("tour-copy-block")).toHaveTextContent("my-first-run-k3x9");
    identity = "p7qa";
    cleanup();
    renderPopover(step({ confirm: true, copyBlock: () => `my-first-run-${identity}` }), {
      awaitingConfirm: true,
    });
    expect(screen.getByTestId("tour-copy-block")).toHaveTextContent("my-first-run-p7qa");
  });

  it("hands over the exact block a free input needs", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    renderPopover(step({ confirm: true, copyBlock: "tutorial-implement-test" }), {
      awaitingConfirm: true,
    });
    expect(screen.getByTestId("tour-copy-block")).toHaveTextContent("tutorial-implement-test");
    await userEvent.click(screen.getByTestId("tour-copy"));
    expect(writeText).toHaveBeenCalledWith("tutorial-implement-test");
    expect(screen.getByTestId("tour-copy")).toHaveAccessibleName("Copied");
    vi.unstubAllGlobals();
  });

  /**
   * FP of CORE-227 (F3-10a): pressing Copy blurred the field the step before had
   * left open; it folded under the press, the card moved up with it, and the
   * release missed the button — the old clipboard got pasted. The press leaves
   * the focus where it is, as the footer's buttons already do.
   */
  it("keeps the focus where it is on a press of the copy button", () => {
    renderPopover(step({ confirm: true, copyBlock: "tutorial-implement-test" }), {
      awaitingConfirm: true,
    });
    // `dispatchEvent` answers false when the default — moving the focus — is prevented.
    expect(fireEvent.mouseDown(screen.getByTestId("tour-copy"))).toBe(false);
    // The block itself stays selectable.
    expect(fireEvent.mouseDown(screen.getByTestId("tour-copy-block"))).toBe(true);
  });

  // ---- #825 --------------------------------------------------------------

  it("says what it is waiting for when there is no button to press", () => {
    renderPopover(step({ skippable: true, advanceHint: "advances once released" }));
    expect(screen.getByTestId("tour-advance-hint")).toHaveTextContent("advances once released");
    // The hint replaces the button; showing both would be the card asking for a
    // click it is not waiting for.
    expect(screen.queryByTestId("tour-next")).not.toBeInTheDocument();
  });

  it("drops the hint once the step asks for a click", () => {
    renderPopover(step({ confirm: true, advanceHint: "advances on its own" }), {
      awaitingConfirm: true,
    });
    expect(screen.queryByTestId("tour-advance-hint")).not.toBeInTheDocument();
    expect(screen.getByTestId("tour-next")).toBeEnabled();
  });

  it("turns a spinner while an unbounded wait is unsatisfied", () => {
    renderPopover(step({ waitingNote: "Waiting for the node to finish · no time limit" }), {
      ready: false,
    });
    expect(screen.getByTestId("tour-waiting")).toHaveTextContent("no time limit");
  });

  it("stops waiting once the condition is met", () => {
    // A spinner still turning under a satisfied checklist would be the card
    // contradicting itself.
    renderPopover(step({ waitingNote: "Waiting for the node to finish · no time limit" }), {
      ready: true,
    });
    expect(screen.queryByTestId("tour-waiting")).not.toBeInTheDocument();
  });

  it("shows a checklist item's blocker in place, and badges an ending that is not a success", () => {
    renderPopover(step(), {
      checklist: [
        { label: "completion released", done: false, note: "the node waits for it" },
        { label: "node finished", done: true, badge: "failed" },
      ],
    });
    expect(screen.getByTestId("tour-checklist-note")).toHaveTextContent("the node waits for it");
    expect(screen.getByTestId("tour-checklist-badge")).toHaveTextContent("failed");
    expect(screen.getByTestId("tour-checklist-node finished")).toHaveAttribute("data-done", "true");
  });

  it("renders the resolved body and note the hook hands over", () => {
    renderPopover(step(), {
      body: "Nothing to do: the agent writes its output.",
      note: "The node ended without completing.",
    });
    expect(screen.getByTestId("tour-body")).toHaveTextContent("the agent writes its output");
    expect(screen.getByTestId("tour-note")).toHaveTextContent("ended without completing");
  });

  it("renders no body paragraph at all when the step has nothing left to instruct", () => {
    renderPopover(step(), { body: "" });
    expect(screen.queryByTestId("tour-body")).not.toBeInTheDocument();
  });

  // ---- #911 --------------------------------------------------------------

  it("draws a step's illustration: one row per status, led by the list's own Status icon", () => {
    renderPopover(
      step({
        illustration: {
          kind: "rows",
          rows: [
            { status: "completed", label: "a check: finished" },
            { status: "running", label: "a turning circle: running" },
            { status: "awaiting_user", label: "a question mark: waits for you" },
          ],
        },
      }),
    );
    const rows = screen.getAllByTestId("tour-illustration-row");
    expect(rows.map((r) => r.getAttribute("data-status"))).toEqual(["completed", "running", "awaiting_user"]);
    // The shape is named by the icon itself (its accessible name), and by the row's text.
    expect(rows.map((r) => r.querySelector('[role="img"]')?.getAttribute("aria-label"))).toEqual([
      "Completed",
      "Running",
      "Awaiting you",
    ]);
    expect(rows.map((r) => r.textContent?.replace(/^(Completed|Running|Awaiting you)/, ""))).toEqual([
      "a check: finished",
      "a turning circle: running",
      "a question mark: waits for you",
    ]);
    // No colour dot any more: the shape carries the status.
    expect(screen.queryByTestId("tour-illustration-dot")).not.toBeInTheDocument();
  });

  it("draws no illustration on a step without one", () => {
    renderPopover(step());
    expect(screen.queryByTestId("tour-illustration")).not.toBeInTheDocument();
  });
});

describe("a side bubble", () => {
  it("sits beside its target, says its sentence, and never takes the pointer", () => {
    render(<TourAside rect={HOLE} text="The input this Run was started with." />);
    const aside = screen.getByTestId("tour-aside");
    expect(aside).toHaveTextContent("The input this Run was started with.");
    expect(aside).toHaveClass("pointer-events-none");
    // No Next, no Quit: not part of the flow.
    expect(aside.querySelector("button")).toBeNull();
    expect(aside).toHaveAttribute("data-side", "right");
    expect(px(aside, "left")).toBeGreaterThan(HOLE.left + HOLE.width);
  });
});
