import { useState, type ReactNode } from "react";

/**
 * The section column of Settings, and what stands on its right: `children`
 * gets the column's element, where the page on screen draws its list.
 *
 * A component of its own, unmounted when Settings closes, holds that element.
 * The surface itself stays mounted while closed (its state is the position to
 * come back to), and holding it there kept the whole closed page in memory.
 */
export default function SectionColumn({
  hidden,
  children,
}: {
  hidden: boolean;
  children: (slot: HTMLDivElement | null) => ReactNode;
}) {
  const [slot, setSlot] = useState<HTMLDivElement | null>(null);
  return (
    <>
      <div ref={setSlot} className="set-nav set-nav--sec" hidden={hidden} />
      {children(slot)}
    </>
  );
}
