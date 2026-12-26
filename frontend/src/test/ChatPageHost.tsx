import type { ComponentProps } from "react";
import ChatModePage from "../run/components/chat/ChatModePage";
import { useSelectedRunGestures } from "../run/store/gestureRightsStore";
import { useDaemonSocket } from "../run/store/useDaemonSocket";
import Toaster from "../shared/ui/Toaster";

/** The app around the Mode Chat: it holds the event stream and asks the rights of the Run on screen. */
export default function ChatPageHost(props: ComponentProps<typeof ChatModePage>) {
  useDaemonSocket();
  useSelectedRunGestures(props.run);
  return (
    <>
      <ChatModePage {...props} />
      <Toaster />
    </>
  );
}
