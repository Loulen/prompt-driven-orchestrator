import { useContext } from "react";
import { createPortal } from "react-dom";
import ApproveButton, { type ApproveButtonProps } from "../nodeDetail/ApproveButton";
import { ApproveSlotsContext } from "./approveSlots";

/** Approve in both places of the page (`approveSlots.ts`), one action behind them. */
export default function ChatApprove(props: Omit<ApproveButtonProps, "size" | "iconOnly" | "testIdBase">) {
  const slots = useContext(ApproveSlotsContext);
  if (!slots) return null;
  return (
    <>
      {slots.head &&
        createPortal(<ApproveButton {...props} iconOnly size="md" testIdBase="chat-approve-head" />, slots.head)}
      {slots.path && createPortal(<ApproveButton {...props} size="md" testIdBase="chat-approve" />, slots.path)}
    </>
  );
}
