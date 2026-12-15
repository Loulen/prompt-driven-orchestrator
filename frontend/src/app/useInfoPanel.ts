import { useCallback, useEffect, useState } from "react";
import { toggleInfoTab, type TabId } from "../lib/infoPanelReconcile";
import { useEditStore } from "../pipeline/store/editStore";
import type { OpenPipeline } from "../pipeline/store/editState";
import { useInfoRequest } from "../pipeline/store/infoRequest";

/**
 * The pipeline info panel: open or not, the tab it shows (and the YAML line).
 * #938: the tab is App-owned (the panel is controlled).
 */
export function useInfoPanel(saveErrorTab: OpenPipeline | undefined) {
  const clearSaveError = useEditStore((s) => s.clearSaveError);
  const [infoPanelOpen, setInfoPanelOpen] = useState(false);
  const [infoPanelTab, setInfoPanelTab] = useState<TabId>("info");
  const [infoPanelScrollToLine, setInfoPanelScrollToLine] = useState<number | undefined>(undefined);

  const handleToggleInfo = useCallback(() => {
    const next = toggleInfoTab({ open: infoPanelOpen, tab: infoPanelTab });
    setInfoPanelTab(next.tab);
    setInfoPanelScrollToLine(undefined);
    setInfoPanelOpen(next.open);
  }, [infoPanelOpen, infoPanelTab]);

  // A request from another surface (the line under the tab bar opens Versions).
  useEffect(
    () =>
      useInfoRequest.subscribe(({ request }) => {
        if (!request) return;
        setInfoPanelTab(request.tab);
        setInfoPanelScrollToLine(undefined);
        setInfoPanelOpen(true);
        useInfoRequest.getState().clear();
      }),
    [],
  );

  const handleCloseInfo = useCallback(() => {
    setInfoPanelOpen(false);
  }, []);

  const handleViewYaml = useCallback(() => {
    if (!saveErrorTab) return;
    setInfoPanelTab("yaml");
    setInfoPanelScrollToLine(saveErrorTab.saveError?.line);
    setInfoPanelOpen(true);
    clearSaveError(saveErrorTab.id);
  }, [saveErrorTab, clearSaveError]);

  return {
    infoPanelOpen,
    setInfoPanelOpen,
    infoPanelTab,
    setInfoPanelTab,
    infoPanelScrollToLine,
    handleToggleInfo,
    handleCloseInfo,
    handleViewYaml,
  };
}
