import { useCallback, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { fetchSettings } from "../../settings/api/settings";
import { copyToClipboard } from "../../shared/lib/clipboard";
import { toast } from "../../shared/ui/toast";

/**
 * Copy a link under the instance's Public URL (the machine's address by default), never this
 * browser's address: `copy(linkOf)` builds the link from the Public URL and copies it, `true`
 * once copied. The Public URL is asked when the tool shows, so the copy stays inside the
 * user's gesture; a click that comes first waits for it. A failure says why in a toast.
 */
export function usePublicUrlCopy(): (linkOf: (publicUrl: string) => string) => Promise<boolean> {
  const { t } = useTranslation("platform");
  // `null`: the settings could not be read.
  const publicUrl = useRef<Promise<string | null> | null>(null);
  useEffect(() => {
    publicUrl.current = fetchSettings()
      .then((settings) => settings.public_url.effective)
      .catch(() => null);
  }, []);
  return useCallback(
    async (linkOf) => {
      const base = await publicUrl.current;
      if (!base) {
        toast(t("copy.noPublicUrl"), "error");
        return false;
      }
      if (await copyToClipboard(linkOf(base))) return true;
      toast(t("copy.refused"), "error");
      return false;
    },
    [t],
  );
}
