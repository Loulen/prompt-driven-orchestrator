import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { useComponentFrame } from "./frame";

/** The component's tools: in the frame's header when inside one, else where they are written. */
export function FrameTools({ children }: { children: ReactNode }) {
  const frame = useComponentFrame();
  if (!frame) return <>{children}</>;
  return frame.tools ? createPortal(children, frame.tools) : null;
}
