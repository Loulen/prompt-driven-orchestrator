import { useContext, type ComponentProps } from "react";
import { createPortal } from "react-dom";
import NodeVerdicts from "../nodeDetail/NodeVerdicts";
import { ApproveSlotsContext } from "./approveSlots";

/** Why an Approve of the page did not go through: the node panel's banners, in their place (`approveSlots.ts`). */
export default function ChatVerdicts(props: ComponentProps<typeof NodeVerdicts>) {
  const place = useContext(ApproveSlotsContext)?.verdict;
  return place ? createPortal(<NodeVerdicts {...props} />, place) : null;
}
