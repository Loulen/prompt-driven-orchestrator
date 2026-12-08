import type { ReactNode } from "react";

/**
 * An image that opens the Visionneuse: a button, so it takes the focus and
 * gets it back when the Visionneuse closes.
 */
export default function ZoomButton({
  name,
  className,
  onClick,
  children,
}: {
  /** What the image shows, for the accessible label « Open <name> ». */
  name?: string;
  className: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      className={`${className} cursor-zoom-in border-0 bg-transparent p-0`}
      aria-label={name ? `Open ${name}` : "Open image"}
      onClick={onClick}
    >
      {children}
    </button>
  );
}
