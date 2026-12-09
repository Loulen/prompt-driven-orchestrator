import { useEffect, useRef } from "react";
import { useContributions, useLocationContext } from "../../shared/extensions/catalogue";
import { openPage } from "../../shared/extensions/deepLink";

/**
 * « Open » on a toast: the extension's own screen, looked up when clicked (a
 * freshly installed extension adds its entry after the toast is shown). The
 * host leaves its surface first (`beforeOpen`).
 */
export function useOpenExtensionScreen(beforeOpen: () => void) {
  const screens = useContributions("topbar/start", useLocationContext("topbar/start"));
  const ref = useRef(screens);
  useEffect(() => {
    ref.current = screens;
  }, [screens]);
  return {
    hasScreen: (id: string) => ref.current.some((item) => item.extension.id === id),
    open: (id: string) => {
      const screen = ref.current.find((item) => item.extension.id === id);
      if (!screen) return;
      beforeOpen();
      openPage({ key: screen.key, extension: id, location: "topbar/start", path: "" });
    },
  };
}
