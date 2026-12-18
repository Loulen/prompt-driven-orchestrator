/**
 * General › Public URL › Pages domain (CORE-595): the domain each mount de port is served
 * under, `<name>.<Pages domain>`. Empty, the field shows in its placeholder the domain used
 * instead: `PDO_PAGES_DOMAIN`, else the default derived from the Public URL. The name's
 * tooltip says the wildcard DNS record and certificate it needs, which PDO never checks;
 * the note under the field, the address a mount gets.
 */

import { useTranslation } from "react-i18next";
import { TextInput } from "../../../shared/ui/kit";
import { brandName } from "../../../shared/ui/brand/brand";
import { exampleMountOrigin, isPagesDomain } from "../../model/pagesDomain";
import type { PublicUrlField } from "../../model/settings";
import { RowError, SettingRow } from "./fields";
import type { FormSectionProps } from "./GeneralSections";

export default function PagesDomainRow({
  field,
  values,
  settings,
  dirty,
  setField,
}: Omit<FormSectionProps, "section"> & { field: PublicUrlField }) {
  const { t } = useTranslation("settings");
  const typed = values.pagesDomain.trim();
  const invalid = typed !== "" && !isPagesDomain(typed);
  // What an empty field leads to: the env tier, else the default derived from the Public URL.
  const fallback = field.env ?? field.default;
  const domain = invalid ? field.effective : typed.replace(/\.+$/, "").toLowerCase() || fallback;
  const example = exampleMountOrigin(settings.public_url.effective, domain);
  const source =
    field.source === "stored"
      ? field.env
        ? t("pagesDomain.source.storedOverEnv", { env: field.env })
        : t("pagesDomain.source.stored")
      : field.source === "env"
        ? t("pagesDomain.source.env")
        : t("pagesDomain.source.default");
  return (
    <SettingRow
      label={t("pagesDomain.label")}
      help={t("pagesDomain.help", { example, domain, product: brandName() })}
      source={source}
      keywords="PDO_PAGES_DOMAIN wildcard port mount"
      kind="wide"
      dirty={dirty.has("pages-domain")}
      htmlFor="setting-pages-domain"
      testId="setting-row-pages-domain"
      note={example}
      noteTestId="setting-pages-domain-example"
    >
      {invalid && (
        <RowError title={t("pagesDomain.invalidTitle")} testId="setting-pages-domain-invalid">
          {t("pagesDomain.invalid")}
        </RowError>
      )}
      <TextInput
        id="setting-pages-domain"
        data-testid="setting-pages-domain"
        mono
        inputMode="url"
        spellCheck={false}
        placeholder={fallback}
        value={values.pagesDomain}
        onChange={(e) => setField("pagesDomain", e.target.value)}
        invalid={invalid}
      />
    </SettingRow>
  );
}
