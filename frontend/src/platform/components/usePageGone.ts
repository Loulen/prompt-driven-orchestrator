import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { useMountedPages } from "../store/mountedPages";
import { toast } from "../../shared/ui/toast";

/**
 * Say a page whose tab is open is no longer mounted (CORE-595): its tab stays, in its
 * « no longer mounted » state, and an error toast says it once.
 */
export function usePageGone(): (name: string) => void {
  const { t } = useTranslation("platform");
  return useCallback(
    (name: string) => {
      if (useMountedPages.getState().markGone(name)) toast(t("page.goneToast", { name }), "error");
    },
    [t],
  );
}
